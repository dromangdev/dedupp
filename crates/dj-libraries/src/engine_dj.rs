use crate::types::{
    default_cue_color_hex, parse_hex_rgb, rgb_to_hex, BeatGridMarker, StudioCuePoint,
};
use chrono::Local;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum EngineDjError {
    #[error("Error al abrir o modificar la base de datos SQLite de Engine DJ: {0}")]
    SqliteError(#[from] rusqlite::Error),
    #[error("Base de datos no encontrada: {0}")]
    NotFound(String),
    #[error("Error de entrada/salida al acceder a archivos: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Engine DJ está abierto en este momento. Ciérralo para poder sincronizar la base de datos.")]
    AppRunning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineTrackEntry {
    pub id: i64,
    pub path: String,
    pub cue_count: usize,
    pub playlists: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingEngineTrack {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub filename: String,
    pub db_path: String,
    pub last_resolved_path: String,
    pub in_playlists: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EngineCleanupResult {
    pub purged_count: usize,
    pub relinked_playlists_count: usize,
    pub backup_path: Option<String>,
}

/// Comprueba si el proceso de Engine DJ está ejecutándose actualmente en el sistema
pub fn is_engine_dj_running() -> bool {
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("pgrep")
            .args(["-f", "Engine DJ.app/Contents/MacOS/Engine DJ"])
            .output()
        {
            if output.status.success() && !output.stdout.is_empty() {
                return true;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("tasklist");
        cmd.args(["/NH", "/FO", "CSV"]);
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        if let Ok(output) = cmd.output() {
            let out_str = String::from_utf8_lossy(&output.stdout).to_lowercase();
            if out_str.contains("engine dj.exe") || out_str.contains("enginedj.exe") || out_str.contains("engine.exe") {
                return true;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(output) = std::process::Command::new("pgrep")
            .args(["-i", "-f", "engine[-_ ]?dj"])
            .output()
        {
            if output.status.success() && !output.stdout.is_empty() {
                return true;
            }
        }
    }
    false
}

/// Normaliza una ruta resolviendo '..' y '.' sin requerir que exista en disco
pub fn normalize_path<P: AsRef<Path>>(path: P) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.as_ref().components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            _ => {
                out.push(comp);
            }
        }
    }
    out
}

/// Lector y gestor de la base de datos Engine DJ (m.db)
pub struct EngineDjDatabase {
    pub db_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct EnginePreflightTrack {
    pub usb_path: String,
    pub raw_path: String,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub missing_on_disk: bool,
}

#[derive(Debug, Clone)]
pub struct EnginePreflightPlaylist {
    pub id: i64,
    pub title: String,
    pub track_usb_paths: Vec<String>,
}

impl EngineDjDatabase {
    pub fn new<P: AsRef<Path>>(path: P) -> Self {
        Self {
            db_path: path.as_ref().to_path_buf(),
        }
    }

    /// Busca la base de datos de Engine DJ en una unidad USB o carpeta, ascendiendo por los directorios padres si se seleccionó una subcarpeta
    pub fn find_in_root<P: AsRef<Path>>(root: P) -> Option<Self> {
        let start = root.as_ref();
        let mut curr = Some(start);

        while let Some(dir) = curr {
            let db1 = dir.join("Engine Library").join("Database2").join("m.db");
            if db1.is_file() {
                return Some(Self::new(db1));
            }
            let db2 = dir.join("Database2").join("m.db");
            if db2.is_file() {
                return Some(Self::new(db2));
            }
            let db3 = dir.join("Engine Library").join("m.db");
            if db3.is_file() {
                return Some(Self::new(db3));
            }

            // Búsqueda case-insensitive para compatibilidad con distintos formatos de disco
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if name == "engine library" && entry.path().is_dir() {
                        let c1 = entry.path().join("Database2").join("m.db");
                        if c1.is_file() {
                            return Some(Self::new(c1));
                        }
                        let c2 = entry.path().join("m.db");
                        if c2.is_file() {
                            return Some(Self::new(c2));
                        }
                    }
                }
            }

            if crate::is_mount_boundary(dir) {
                break;
            }
            curr = dir.parent();
        }

        None
    }

    /// Genera una copia de seguridad automática de m.db antes de cualquier modificación
    pub fn create_backup(&self) -> Result<PathBuf, EngineDjError> {
        if !self.db_path.exists() {
            return Err(EngineDjError::NotFound(self.db_path.display().to_string()));
        }
        let now = Local::now();
        let backup_filename = format!("m.db.backup_{}", now.format("%Y-%m-%d_%H%M%S"));
        let backup_path = self.db_path.with_file_name(backup_filename);
        std::fs::copy(&self.db_path, &backup_path)?;
        Ok(backup_path)
    }

    /// Directorio base a partir del cual Engine DJ resuelve las rutas relativas
    fn base_dir(&self) -> PathBuf {
        let db_str = self.db_path.to_string_lossy();
        if db_str.contains("Database2") {
            // "Engine Library/Database2/m.db" -> base es "Engine Library" (abuelo de m.db)
            self.db_path
                .parent()
                .and_then(|p| p.parent())
                .unwrap_or_else(|| self.db_path.parent().unwrap())
                .to_path_buf()
        } else {
            self.db_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        }
    }

    /// Resuelve la ruta física absoluta de un archivo registrado en m.db
    pub fn resolve_disk_path(&self, db_track_path: &str) -> Option<PathBuf> {
        let path_obj = Path::new(db_track_path);
        if path_obj.is_absolute() && path_obj.exists() {
            return Some(path_obj.to_path_buf());
        }

        let base = self.base_dir();

        // 1. Probar ruta normalizada directa
        let direct = normalize_path(base.join(db_track_path));
        if direct.exists() {
            return Some(direct);
        }

        // 2. Probar reemplazando U+F022 (carácter privado que exFAT/Windows usa para sustituir dos puntos o comillas)
        if db_track_path.contains('\u{f022}') {
            let colon_str = db_track_path.replace('\u{f022}', ":");
            let colon_resolved = normalize_path(base.join(colon_str));
            if colon_resolved.exists() {
                return Some(colon_resolved);
            }
        }

        None
    }

    /// Lee la base de datos y mapea cada pista por su ruta o nombre de archivo
    pub fn scan_tracks(&self) -> Result<HashMap<String, EngineTrackEntry>, EngineDjError> {
        if !self.db_path.exists() {
            return Err(EngineDjError::NotFound(self.db_path.display().to_string()));
        }

        // Abrimos en solo lectura para máxima seguridad durante escaneos
        let conn = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

        let mut track_map: HashMap<String, EngineTrackEntry> = HashMap::new();

        let mut stmt = conn.prepare("SELECT id, path FROM Track")?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let path: String = row.get(1)?;
            Ok((id, path))
        })?;

        for r in rows.flatten() {
            let (id, path) = r;
            let norm_path = path.replace('\\', "/");
            let filename = Path::new(&norm_path)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();

            let entry = EngineTrackEntry {
                id,
                path: norm_path.clone(),
                cue_count: 0,
                playlists: Vec::new(),
            };

            track_map.insert(norm_path, entry.clone());
            if !filename.is_empty() {
                track_map.insert(filename, entry);
            }
        }

        // Intentar contar cues desde PerformanceData si la tabla existe
        if let Ok(mut perf_stmt) = conn.prepare("SELECT trackId, count(*) FROM PerformanceData GROUP BY trackId") {
            if let Ok(rows) = perf_stmt.query_map([], |row| {
                let track_id: i64 = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((track_id, count as usize))
            }) {
                for r in rows.flatten() {
                    let (track_id, count) = r;
                    for entry in track_map.values_mut() {
                        if entry.id == track_id {
                            entry.cue_count = count;
                        }
                    }
                }
            }
        }

        // Obtener nombres de playlists asociadas si existen las tablas Playlist y PlaylistEntity
        let pl_query = "
            SELECT pe.trackId, p.title
            FROM PlaylistEntity pe
            JOIN Playlist p ON pe.listId = p.id
        ";
        if let Ok(mut pl_stmt) = conn.prepare(pl_query) {
            if let Ok(rows) = pl_stmt.query_map([], |row| {
                let track_id: i64 = row.get(0)?;
                let pl_title: String = row.get(1)?;
                Ok((track_id, pl_title))
            }) {
                for r in rows.flatten() {
                    let (track_id, pl_title) = r;
                    for entry in track_map.values_mut() {
                        if entry.id == track_id && !entry.playlists.contains(&pl_title) {
                            entry.playlists.push(pl_title.clone());
                        }
                    }
                }
            }
        }

        Ok(track_map)
    }

    /// Identifica todas las pistas registradas en m.db cuyo archivo físico no existe en disco (pistas rojas)
    pub fn scan_missing_tracks(&self) -> Result<Vec<MissingEngineTrack>, EngineDjError> {
        if !self.db_path.exists() {
            return Err(EngineDjError::NotFound(self.db_path.display().to_string()));
        }

        let conn = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut missing = Vec::new();

        // Mapa de playlists por trackId
        let mut track_playlists: HashMap<i64, Vec<String>> = HashMap::new();
        if let Ok(mut pl_stmt) = conn.prepare("SELECT pe.trackId, p.title FROM PlaylistEntity pe JOIN Playlist p ON pe.listId = p.id") {
            if let Ok(rows) = pl_stmt.query_map([], |row| {
                let tid: i64 = row.get(0)?;
                let title: String = row.get(1)?;
                Ok((tid, title))
            }) {
                for (tid, title) in rows.flatten() {
                    track_playlists.entry(tid).or_default().push(title);
                }
            }
        }

        let base = self.base_dir();
        let mut stmt = conn.prepare("SELECT id, path, filename, title, artist FROM Track")?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let path: String = row.get(1)?;
            let filename: String = row.get(2).unwrap_or_default();
            let title: String = row.get(3).unwrap_or_default();
            let artist: String = row.get(4).unwrap_or_default();
            Ok((id, path, filename, title, artist))
        })?;

        for r in rows.flatten() {
            let (id, path, filename, title, artist) = r;
            if self.resolve_disk_path(&path).is_none() {
                let expected = normalize_path(base.join(&path)).to_string_lossy().to_string();
                let playlists = track_playlists.get(&id).cloned().unwrap_or_default();

                missing.push(MissingEngineTrack {
                    id,
                    title,
                    artist,
                    filename,
                    db_path: path,
                    last_resolved_path: expected,
                    in_playlists: playlists,
                });
            }
        }

        Ok(missing)
    }

    /// Lightweight metadata + orphan-track scan for Pre-Flight Cabina (avoids decoding large blob columns).
    pub fn scan_preflight_summary(&self, db_dir_on_usb: &str) -> Result<Vec<EnginePreflightTrack>, EngineDjError> {
        if !self.db_path.exists() {
            return Err(EngineDjError::NotFound(self.db_path.display().to_string()));
        }
        let conn = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let cols = table_columns(&conn, "Track");
        let has_bpm_analyzed = cols.contains("bpmAnalyzed");
        let sql = format!(
            "SELECT path, filename, title, artist, bpm, key, {} FROM Track",
            if has_bpm_analyzed { "bpmAnalyzed" } else { "NULL" }
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();

        while let Some(row) = rows.next()? {
            let raw_path: String = row.get::<_, Option<String>>(0)?.unwrap_or_default();
            let filename: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let title: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            let artist: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
            let bpm_int: Option<f64> = row.get::<_, Option<i64>>(4)?.map(|v| v as f64);
            let key_idx: Option<i64> = row.get(5)?;
            let bpm_real: Option<f64> = row.get::<_, Option<f64>>(6)?;

            let bpm = bpm_real
                .filter(|b| *b > 0.0)
                .or_else(|| bpm_int.filter(|b| *b > 0.0))
                .map(|b| (b * 100.0).round() / 100.0);
            let musical_key = key_idx
                .map(|k| crate::harmonic::engine_key_to_camelot(Some(k), Some(true)))
                .filter(|s| !s.is_empty());

            let path_input = if raw_path.trim().is_empty() {
                filename.as_str()
            } else {
                raw_path.as_str()
            };
            let usb_path = resolve_engine_track_usb_path(path_input, db_dir_on_usb, None);
            let missing_on_disk = self.resolve_disk_path(&raw_path).is_none();

            out.push(EnginePreflightTrack {
                usb_path,
                raw_path,
                title,
                artist,
                bpm,
                musical_key,
                missing_on_disk,
            });
        }
        Ok(out)
    }

    /// Lightweight playlist listing with resolved USB-relative track paths (no blob decoding).
    pub fn scan_preflight_playlists(
        &self,
        db_dir_on_usb: &str,
    ) -> Result<Vec<EnginePreflightPlaylist>, EngineDjError> {
        if !self.db_path.exists() {
            return Err(EngineDjError::NotFound(self.db_path.display().to_string()));
        }
        let conn = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut id_to_usb_path: HashMap<i64, String> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, path, filename FROM Track") {
            if let Ok(rows) = stmt.query_map([], |row| {
                let id: i64 = row.get(0)?;
                let raw_path: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
                let filename: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
                Ok((id, raw_path, filename))
            }) {
                for (id, raw_path, filename) in rows.flatten() {
                    let input = if raw_path.trim().is_empty() {
                        filename.as_str()
                    } else {
                        raw_path.as_str()
                    };
                    let usb_path = resolve_engine_track_usb_path(input, db_dir_on_usb, None);
                    id_to_usb_path.insert(id, usb_path);
                }
            }
        }

        let mut pl_map: HashMap<i64, (String, Vec<String>)> = HashMap::new();
        let mut pl_order: Vec<i64> = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, title FROM Playlist ORDER BY title COLLATE NOCASE") {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?.unwrap_or_default()))
            }) {
                for (id, title) in rows.flatten() {
                    if !title.trim().is_empty() {
                        pl_order.push(id);
                        pl_map.insert(id, (title, Vec::new()));
                    }
                }
            }
        }

        if let Ok(mut stmt) = conn.prepare("SELECT listId, trackId FROM PlaylistEntity ORDER BY id ASC") {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            }) {
                for (list_id, track_id) in rows.flatten() {
                    if let (Some((_, vec)), Some(usb_path)) =
                        (pl_map.get_mut(&list_id), id_to_usb_path.get(&track_id))
                    {
                        vec.push(usb_path.clone());
                    }
                }
            }
        }

        Ok(pl_order
            .into_iter()
            .filter_map(|id| {
                pl_map.remove(&id).and_then(|(title, track_usb_paths)| {
                    (!track_usb_paths.is_empty()).then_some(EnginePreflightPlaylist {
                        id,
                        title,
                        track_usb_paths,
                    })
                })
            })
            .collect())
    }

    /// Elimina de forma atómica y segura las pistas huérfanas/rojas especificadas por ID
    pub fn purge_missing_tracks(&self, track_ids: &[i64]) -> Result<EngineCleanupResult, EngineDjError> {
        if track_ids.is_empty() {
            return Ok(EngineCleanupResult::default());
        }

        #[cfg(not(test))]
        if !self.db_path.starts_with(std::env::temp_dir()) && is_engine_dj_running() {
            return Err(EngineDjError::AppRunning);
        }

        let backup = self.create_backup()?;
        with_staged_sqlite_write(&self.db_path, false, |conn| {
            conn.execute("PRAGMA foreign_keys = ON;", [])?;
            let tx = conn.transaction()?;

            for &id in track_ids {
                // En Engine DJ, eliminar de PlaylistEntity dispara trigger_before_delete_PlaylistEntity
                // que actualiza nextEntityId para no dejar huecos rotos en la lista enlazada
                tx.execute("DELETE FROM PlaylistEntity WHERE trackId = ?1", [id])?;
                let _ = tx.execute("DELETE FROM PreparelistEntity WHERE trackId = ?1", [id]);
                let _ = tx.execute("DELETE FROM PerformanceData WHERE trackId = ?1", [id]);
                let _ = tx.execute("DELETE FROM OfflineStreamingMetadata WHERE trackId = ?1", [id]);
                tx.execute("DELETE FROM Track WHERE id = ?1", [id])?;
            }

            tx.commit()?;
            Ok(EngineCleanupResult {
                purged_count: track_ids.len(),
                relinked_playlists_count: 0,
                backup_path: Some(backup.display().to_string()),
            })
        })
    }

    /// Re-vincula playlists de Engine DJ reemplazando duplicados descartados por los ganadores,
    /// y purga los descartados de la base de datos m.db
    pub fn relink_and_purge_duplicates(
        &self,
        pairs: &[(PathBuf, PathBuf)], // (winner_path, discarded_path)
    ) -> Result<EngineCleanupResult, EngineDjError> {
        if pairs.is_empty() {
            return Ok(EngineCleanupResult::default());
        }

        #[cfg(not(test))]
        if !self.db_path.starts_with(std::env::temp_dir()) && is_engine_dj_running() {
            return Err(EngineDjError::AppRunning);
        }

        let backup = self.create_backup()?;
        let base_dir = normalize_path(self.base_dir());
        with_staged_sqlite_write(&self.db_path, false, |conn| {
            conn.execute("PRAGMA foreign_keys = ON;", [])?;

            let track_cols = table_columns(conn, "Track");
            let has_origin_cols =
                track_cols.contains("originDatabaseUuid") && track_cols.contains("originTrackId");
            let has_file_type = track_cols.contains("fileType");
            let has_file_bytes = track_cols.contains("fileBytes");
            let has_is_available = track_cols.contains("isAvailable");
            let has_pe_db_uuid = table_columns(conn, "PlaylistEntity").contains("databaseUuid");

            let db_uuid: String = conn
                .query_row("SELECT uuid FROM Information LIMIT 1", [], |r| r.get(0))
                .unwrap_or_default();

            // 1. Indexar todas las pistas de m.db por ruta absoluta normalizada, ruta relativa en DB y filename
            let mut abs_path_to_id: HashMap<String, i64> = HashMap::new();
            let mut rel_path_to_id: HashMap<String, i64> = HashMap::new();
            let mut fname_to_ids: HashMap<String, Vec<i64>> = HashMap::new();
            let mut id_origin: HashMap<i64, (String, i64)> = HashMap::new();

            let track_sql = if has_origin_cols {
                "SELECT id, path, filename, originDatabaseUuid, originTrackId FROM Track"
            } else {
                "SELECT id, path, filename, NULL, NULL FROM Track"
            };

            {
                let mut stmt = conn.prepare(track_sql)?;
                let rows = stmt.query_map([], |row| {
                    let id: i64 = row.get(0)?;
                    let path: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
                    let filename: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
                    let origin_uuid: Option<String> = row.get(3)?;
                    let origin_tid: Option<i64> = row.get(4)?;
                    Ok((id, path, filename, origin_uuid, origin_tid))
                })?;

                for (id, raw_path, filename, origin_uuid, origin_tid) in rows.flatten() {
                    let norm_rel = normalize_db_rel_key(&raw_path);
                    if !norm_rel.is_empty() {
                        rel_path_to_id.insert(norm_rel.clone(), id);
                        let clean_for_join = raw_path.replace('\u{f022}', ":").replace('\\', "/");
                        let joined = normalize_path(base_dir.join(clean_for_join.trim_start_matches('/')));
                        abs_path_to_id.insert(normalized_disk_path_key(&joined), id);
                        if Path::new(&clean_for_join).is_absolute() {
                            abs_path_to_id.insert(
                                normalized_disk_path_key(&normalize_path(clean_for_join)),
                                id,
                            );
                        }
                    }

                    let fname_key = if !filename.trim().is_empty() {
                        filename.trim().to_lowercase()
                    } else {
                        raw_path
                            .replace('\\', "/")
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_lowercase()
                    };
                    if !fname_key.is_empty() {
                        fname_to_ids.entry(fname_key).or_default().push(id);
                    }
                    if let (Some(ou), Some(ot)) = (origin_uuid, origin_tid) {
                        if !ou.is_empty() && ot > 0 {
                            id_origin.insert(id, (ou, ot));
                        }
                    }
                }
            }

            let mut relinked_playlists: usize = 0;
            let mut handled_ids: HashSet<i64> = HashSet::new();

            let tx = conn.transaction()?;

            for (winner_path, discarded_path) in pairs {
                let disc_id_opt = resolve_track_id_for_disk_path(
                    discarded_path,
                    &base_dir,
                    &abs_path_to_id,
                    &rel_path_to_id,
                    &fname_to_ids,
                    None,
                );
                let Some(disc_id) = disc_id_opt else {
                    continue;
                };

                let win_id_opt = resolve_track_id_for_disk_path(
                    winner_path,
                    &base_dir,
                    &abs_path_to_id,
                    &rel_path_to_id,
                    &fname_to_ids,
                    Some(disc_id),
                );

                match win_id_opt {
                    Some(win_id) if win_id == disc_id => {
                        continue;
                    }
                    Some(win_id) => {
                        // Ambas existen en m.db: re-vincular playlists de disc_id -> win_id y purgar disc_id
                        let pl_rows: Vec<(i64, i64, Option<String>)> = if has_pe_db_uuid {
                            let mut pl_stmt = tx.prepare(
                                "SELECT id, listId, databaseUuid FROM PlaylistEntity WHERE trackId = ?1",
                            )?;
                            let mut collected: Vec<(i64, i64, Option<String>)> = pl_stmt
                                .query_map([disc_id], |row| {
                                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                                })?
                                .flatten()
                                .collect();
                            if let Some((orig_uuid, orig_tid)) = id_origin.get(&disc_id) {
                                let mut orig_stmt = tx.prepare(
                                    "SELECT id, listId, databaseUuid FROM PlaylistEntity WHERE trackId = ?1 AND databaseUuid = ?2",
                                )?;
                                for row in orig_stmt
                                    .query_map(rusqlite::params![orig_tid, orig_uuid], |r| {
                                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                                    })?
                                    .flatten()
                                {
                                    if !collected.iter().any(|x| x.0 == row.0) {
                                        collected.push(row);
                                    }
                                }
                            }
                            collected
                        } else {
                            let mut pl_stmt = tx.prepare(
                                "SELECT id, listId FROM PlaylistEntity WHERE trackId = ?1",
                            )?;
                            let rows: Vec<(i64, i64, Option<String>)> = pl_stmt
                                .query_map([disc_id], |row| Ok((row.get(0)?, row.get(1)?, None)))?
                                .flatten()
                                .collect();
                            rows
                        };

                        for (entity_id, list_id, ent_db_uuid) in pl_rows {
                            let already_in_pl: bool = tx
                                .query_row(
                                    "SELECT EXISTS(SELECT 1 FROM PlaylistEntity WHERE listId = ?1 AND trackId = ?2)",
                                    [list_id, win_id],
                                    |row| row.get(0),
                                )
                                .unwrap_or(false);

                            if already_in_pl {
                                // Eliminar entrada duplicada (trigger_before_delete_PlaylistEntity reencadena nextEntityId)
                                tx.execute("DELETE FROM PlaylistEntity WHERE id = ?1", [entity_id])?;
                                relinked_playlists += 1;
                            } else {
                                if has_pe_db_uuid && !db_uuid.is_empty() && ent_db_uuid.is_some() {
                                    tx.execute(
                                        "UPDATE PlaylistEntity SET trackId = ?1, databaseUuid = ?2 WHERE id = ?3",
                                        rusqlite::params![win_id, db_uuid, entity_id],
                                    )?;
                                } else {
                                    tx.execute(
                                        "UPDATE PlaylistEntity SET trackId = ?1 WHERE id = ?2",
                                        [win_id, entity_id],
                                    )?;
                                }
                                relinked_playlists += 1;
                            }
                        }

                        // Purgar referencias y fila descartada
                        let _ = tx.execute("DELETE FROM PreparelistEntity WHERE trackId = ?1", [disc_id]);
                        let _ = tx.execute("DELETE FROM PerformanceData WHERE trackId = ?1", [disc_id]);
                        let _ = tx.execute("DELETE FROM OfflineStreamingMetadata WHERE trackId = ?1", [disc_id]);
                        let _ = tx.execute("DELETE FROM PlaylistEntity WHERE trackId = ?1", [disc_id]);
                        tx.execute("DELETE FROM Track WHERE id = ?1", [disc_id])?;

                        remove_track_id_from_indexes(
                            disc_id,
                            &mut abs_path_to_id,
                            &mut rel_path_to_id,
                            &mut fname_to_ids,
                        );
                        handled_ids.insert(disc_id);
                    }
                    None => {
                        // La pista ganadora no estaba aún en m.db: re-apuntar disc_id directamente a winner_path
                        // conservando sus PlaylistEntity (y orden linked-list) y PerformanceData.
                        let new_rel_path = compute_engine_db_rel_path(&base_dir, winner_path);
                        let new_fname = winner_path
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let new_ext = winner_path
                            .extension()
                            .map(|e| e.to_string_lossy().to_ascii_lowercase());
                        let new_bytes = std::fs::metadata(winner_path)
                            .ok()
                            .map(|m| m.len() as i64);

                        let mut set_clauses =
                            vec!["path = ?1".to_string(), "filename = ?2".to_string()];
                        let mut params: Vec<rusqlite::types::Value> =
                            vec![new_rel_path.clone().into(), new_fname.clone().into()];
                        let mut next_idx = 3usize;
                        if has_file_type {
                            if let Some(ext) = new_ext {
                                set_clauses.push(format!("fileType = ?{next_idx}"));
                                params.push(ext.into());
                                next_idx += 1;
                            }
                        }
                        if has_file_bytes {
                            if let Some(sz) = new_bytes {
                                set_clauses.push(format!("fileBytes = ?{next_idx}"));
                                params.push(sz.into());
                                next_idx += 1;
                            }
                        }
                        if has_is_available {
                            set_clauses.push(format!("isAvailable = ?{next_idx}"));
                            params.push(1i64.into());
                            next_idx += 1;
                        }
                        params.push(disc_id.into());
                        let sql = format!(
                            "UPDATE Track SET {} WHERE id = ?{next_idx}",
                            set_clauses.join(", ")
                        );
                        tx.execute(&sql, rusqlite::params_from_iter(params))?;

                        let touched_pls: i64 = tx
                            .query_row(
                                "SELECT COUNT(DISTINCT listId) FROM PlaylistEntity WHERE trackId = ?1",
                                [disc_id],
                                |r| r.get(0),
                            )
                            .unwrap_or(0);
                        relinked_playlists += touched_pls.max(0) as usize;

                        remove_track_id_from_indexes(
                            disc_id,
                            &mut abs_path_to_id,
                            &mut rel_path_to_id,
                            &mut fname_to_ids,
                        );
                        abs_path_to_id.insert(
                            normalized_disk_path_key(&normalize_path(winner_path)),
                            disc_id,
                        );
                        rel_path_to_id.insert(normalize_db_rel_key(&new_rel_path), disc_id);
                        if !new_fname.is_empty() {
                            fname_to_ids
                                .entry(new_fname.to_lowercase())
                                .or_default()
                                .push(disc_id);
                        }
                        handled_ids.insert(disc_id);
                    }
                }
            }

            tx.commit()?;

            Ok(EngineCleanupResult {
                purged_count: handled_ids.len(),
                relinked_playlists_count: relinked_playlists,
                backup_path: Some(backup.display().to_string()),
            })
        })
    }
}

fn normalized_disk_path_key(path: &Path) -> String {
    normalize_path(path)
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\u{f022}', ":")
        .to_lowercase()
}

fn normalize_db_rel_key(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .replace('\u{f022}', ":")
        .trim_start_matches("./")
        .to_lowercase()
}

fn compute_engine_db_rel_path(base_dir: &Path, target_file: &Path) -> String {
    let base_norm = normalize_path(base_dir);
    let target_norm = normalize_path(target_file);
    let base_comps: Vec<Component<'_>> = base_norm.components().collect();
    let target_comps: Vec<Component<'_>> = target_norm.components().collect();

    let mut common = 0usize;
    while common < base_comps.len() && common < target_comps.len() {
        let a = base_comps[common].as_os_str().to_string_lossy();
        let b = target_comps[common].as_os_str().to_string_lossy();
        if a.eq_ignore_ascii_case(&b) {
            common += 1;
        } else {
            break;
        }
    }

    if common == 0 {
        return target_norm.to_string_lossy().replace('\\', "/");
    }

    let ups = base_comps.len().saturating_sub(common);
    let mut parts: Vec<String> = vec!["..".to_string(); ups];
    for comp in &target_comps[common..] {
        let seg = comp.as_os_str().to_string_lossy();
        if !seg.is_empty() && seg != "/" && seg != "\\" {
            parts.push(seg.into_owned());
        }
    }
    if parts.is_empty() {
        target_norm.to_string_lossy().replace('\\', "/")
    } else {
        parts.join("/")
    }
}

fn resolve_track_id_for_disk_path(
    disk_path: &Path,
    base_dir: &Path,
    abs_path_to_id: &HashMap<String, i64>,
    rel_path_to_id: &HashMap<String, i64>,
    fname_to_ids: &HashMap<String, Vec<i64>>,
    exclude_id: Option<i64>,
) -> Option<i64> {
    let abs_key = normalized_disk_path_key(disk_path);
    if let Some(&id) = abs_path_to_id.get(&abs_key) {
        return Some(id);
    }

    let rel_key = normalize_db_rel_key(&compute_engine_db_rel_path(base_dir, disk_path));
    if let Some(&id) = rel_path_to_id.get(&rel_key) {
        return Some(id);
    }

    let fname_key = disk_path
        .file_name()
        .map(|f| f.to_string_lossy().trim().to_lowercase())
        .unwrap_or_default();
    if let Some(ids) = fname_to_ids.get(&fname_key) {
        let filtered: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|id| Some(*id) != exclude_id)
            .collect();
        if filtered.len() == 1 {
            return Some(filtered[0]);
        }
    }

    None
}

fn remove_track_id_from_indexes(
    track_id: i64,
    abs_path_to_id: &mut HashMap<String, i64>,
    rel_path_to_id: &mut HashMap<String, i64>,
    fname_to_ids: &mut HashMap<String, Vec<i64>>,
) {
    abs_path_to_id.retain(|_, v| *v != track_id);
    rel_path_to_id.retain(|_, v| *v != track_id);
    for ids in fname_to_ids.values_mut() {
        ids.retain(|id| *id != track_id);
    }
}

// ============================================================================
// Playlist Studio: Engine DJ SQLite (2.21.2 / 3.x) Full Parser & Upsert Writer
// ============================================================================

#[derive(Debug, Clone)]
pub struct EngineTrackRecord {
    pub id: i64,
    pub usb_path: String,
    pub raw_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub file_size: Option<u64>,
    pub year: Option<u16>,
    pub comment: Option<String>,
    pub origin_track_id: Option<i64>,
    pub origin_db_uuid: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
    pub beat_grid: Vec<BeatGridMarker>,
}

#[derive(Debug, Clone)]
pub struct EnginePlaylistRecord {
    pub id: i64,
    pub title: String,
    pub parent_list_id: i64,
    pub folder_path: String,
    pub track_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct ParsedEngineDb {
    pub db_uuid: String,
    pub schema_major: i64,
    pub tracks: Vec<EngineTrackRecord>,
    pub playlists: Vec<EnginePlaylistRecord>,
}

#[derive(Debug, Clone, Default)]
pub struct EngineTrackInsertInput {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub file_size: Option<u64>,
    pub year: Option<u16>,
    pub comment: Option<String>,
    pub sample_rate: Option<u32>,
    pub cue_points: Vec<StudioCuePoint>,
    pub beat_grid: Vec<BeatGridMarker>,
    pub clear_cues_when_empty: bool,
}

const ENGINE_3_0_2_USER_VERSION: i64 = 4_194_305;

const ENGINE_3_0_2_DDL: &str = r#"
PRAGMA user_version = 4194305;
CREATE TABLE IF NOT EXISTS Information (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT,
    schemaVersionMajor INTEGER,
    schemaVersionMinor INTEGER,
    schemaVersionPatch INTEGER,
    currentPlayedIndiciator INTEGER,
    lastRekordBoxLibraryImportReadCounter INTEGER
);
CREATE TABLE IF NOT EXISTS AlbumArt (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    hash TEXT,
    albumArt BLOB
);
CREATE INDEX IF NOT EXISTS index_AlbumArt_hash ON AlbumArt (hash);
CREATE TABLE IF NOT EXISTS Pack (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    packId TEXT,
    changeLogDatabaseUuid TEXT,
    changeLogId INTEGER,
    lastPackTime DATETIME
);
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_Pack_timestamp
AFTER INSERT ON Pack
FOR EACH ROW WHEN NEW.lastPackTime IS NULL
BEGIN
    UPDATE Pack SET lastPackTime = strftime('%s') WHERE ROWID = NEW.ROWID;
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_Pack_changeLogId
AFTER INSERT ON Pack
FOR EACH ROW WHEN NEW.changeLogId = 0
BEGIN
    UPDATE Pack SET changeLogId = 1 WHERE ROWID = NEW.ROWID;
END;
CREATE VIEW IF NOT EXISTS ChangeLog (id, trackId) AS SELECT 0, 0 WHERE FALSE;
CREATE TABLE IF NOT EXISTS Track (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    playOrder INTEGER,
    length INTEGER,
    bpm INTEGER,
    year INTEGER,
    path TEXT,
    filename TEXT,
    bitrate INTEGER,
    bpmAnalyzed REAL,
    albumArtId INTEGER,
    fileBytes INTEGER,
    title TEXT,
    artist TEXT,
    album TEXT,
    genre TEXT,
    comment TEXT,
    label TEXT,
    composer TEXT,
    remixer TEXT,
    key INTEGER,
    rating INTEGER,
    albumArt TEXT,
    timeLastPlayed DATETIME,
    isPlayed BOOLEAN,
    fileType TEXT,
    isAnalyzed BOOLEAN,
    dateCreated DATETIME,
    dateAdded DATETIME,
    isAvailable BOOLEAN,
    isMetadataOfPackedTrackChanged BOOLEAN,
    isPerfomanceDataOfPackedTrackChanged BOOLEAN,
    playedIndicator INTEGER,
    isMetadataImported BOOLEAN,
    pdbImportKey INTEGER,
    streamingSource TEXT,
    uri TEXT,
    isBeatGridLocked BOOLEAN,
    originDatabaseUuid TEXT,
    originTrackId INTEGER,
    streamingFlags INTEGER,
    explicitLyrics BOOLEAN,
    lastEditTime DATETIME,
    albumArtSourceHash CHAR(40),
    CONSTRAINT C_originDatabaseUuid_originTrackId UNIQUE (originDatabaseUuid, originTrackId),
    CONSTRAINT C_path UNIQUE (path),
    FOREIGN KEY (albumArtId) REFERENCES AlbumArt (id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS index_Track_filename ON Track (filename);
CREATE INDEX IF NOT EXISTS index_Track_albumArtId ON Track (albumArtId);
CREATE INDEX IF NOT EXISTS index_Track_uri ON Track (uri);
CREATE INDEX IF NOT EXISTS index_Track_title ON Track(title);
CREATE INDEX IF NOT EXISTS index_Track_length ON Track(length);
CREATE INDEX IF NOT EXISTS index_Track_rating ON Track(rating);
CREATE INDEX IF NOT EXISTS index_Track_year ON Track(year);
CREATE INDEX IF NOT EXISTS index_Track_dateAdded ON Track(dateAdded);
CREATE INDEX IF NOT EXISTS index_Track_genre ON Track(genre);
CREATE INDEX IF NOT EXISTS index_Track_artist ON Track(artist);
CREATE INDEX IF NOT EXISTS index_Track_album ON Track(album);
CREATE INDEX IF NOT EXISTS index_Track_key ON Track(key);
CREATE INDEX IF NOT EXISTS index_Track_bpmAnalyzed ON Track(CAST(bpmAnalyzed + 0.5 AS int));
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_Track_check_id
AFTER INSERT ON Track
    WHEN NEW.id <= (SELECT seq FROM sqlite_sequence WHERE name = 'Track')
BEGIN
    SELECT RAISE(ABORT, 'Recycling deleted track id''s are not allowed');
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_update_Track_check_Id
BEFORE UPDATE ON Track
    WHEN NEW.id <> OLD.id
BEGIN
    SELECT RAISE(ABORT, 'Changing track id''s are not allowed');
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_Track_fix_origin
AFTER INSERT ON Track
    WHEN IFNULL(NEW.originTrackId, 0) = 0
    OR IFNULL(NEW.originDatabaseUuid, '') = ''
BEGIN
    UPDATE Track SET
        originTrackId = NEW.id,
        originDatabaseUuid = (SELECT uuid FROM Information)
    WHERE track.id = NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_update_Track_fix_origin
AFTER UPDATE ON Track
    WHEN IFNULL(NEW.originTrackId, 0) = 0
    OR IFNULL(NEW.originDatabaseUuid, '') = ''
BEGIN
    UPDATE Track SET
        originTrackId = NEW.id,
        originDatabaseUuid = (SELECT uuid FROM Information)
    WHERE track.id = NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_update_only_Track_timestamp
    AFTER UPDATE OF length, bpm, year, filename, bitrate, bpmAnalyzed, albumArtId,
    title, artist, album, genre, comment, label, composer, remixer, key, rating, albumArt,
    fileType, isAnalyzed, isBeatgridLocked, explicitLyrics
    ON Track
    FOR EACH ROW
BEGIN
    UPDATE Track SET lastEditTime = strftime('%s') WHERE ROWID=NEW.ROWID;
END;
CREATE TABLE IF NOT EXISTS PerformanceData (
    trackId INTEGER PRIMARY KEY,
    trackData BLOB,
    overviewWaveFormData BLOB,
    beatData BLOB,
    quickCues BLOB,
    loops BLOB,
    thirdPartySourceId INTEGER,
    activeOnLoadLoops INTEGER,
    FOREIGN KEY(trackId) REFERENCES Track(id) ON DELETE CASCADE ON UPDATE CASCADE
);
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_Track_insert_performance_data
AFTER INSERT ON Track
BEGIN
    INSERT INTO PerformanceData(trackId) VALUES(NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS trigger_PerformanceData_after_update_Track_timestamp
    AFTER UPDATE OF trackData, isAnalyzed, overviewWaveFormData, beatData, quickCues, loops, activeOnLoadLoops
    ON PerformanceData
    FOR EACH ROW
BEGIN
    UPDATE Track
    SET lastEditTime = strftime('%s')
    WHERE id = NEW.trackId;
END;
CREATE TABLE IF NOT EXISTS Playlist (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT,
    parentListId INTEGER,
    isPersisted BOOLEAN,
    nextListId INTEGER,
    lastEditTime DATETIME,
    isExplicitlyExported BOOLEAN,
    CONSTRAINT C_NAME_UNIQUE_FOR_PARENT UNIQUE (title, parentListId),
    CONSTRAINT C_NEXT_LIST_ID_UNIQUE_FOR_PARENT UNIQUE (parentListId, nextListId)
);
CREATE TRIGGER IF NOT EXISTS trigger_before_insert_List
BEFORE INSERT ON Playlist
FOR EACH ROW BEGIN
    UPDATE Playlist SET
        nextListId = -(1 + nextListId)
    WHERE nextListId = NEW.nextListId
    AND parentListId = NEW.parentListId;
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_List
AFTER INSERT ON Playlist
FOR EACH ROW BEGIN
    UPDATE Playlist SET
        nextListId = NEW.id
    WHERE nextListId = -(1 + NEW.nextListId)
    AND parentListId = NEW.parentListId;
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_delete_List
AFTER DELETE ON Playlist
FOR EACH ROW BEGIN
    UPDATE Playlist SET
        nextListId = OLD.nextListId
    WHERE nextListId = OLD.id;
    DELETE FROM Playlist
    WHERE parentListId = OLD.id;
END;
CREATE VIEW IF NOT EXISTS PlaylistAllParent AS
WITH FindAllParent AS (
    SELECT id, parentListId FROM Playlist
    UNION ALL
    SELECT recursiveCTE.id, Plist.parentListId FROM Playlist Plist
    INNER JOIN FindAllParent recursiveCTE
    ON recursiveCTE.parentListId = Plist.id
)
SELECT * FROM FindAllParent;
CREATE VIEW IF NOT EXISTS PlaylistAllChildren AS
WITH FindAllChild AS (
SELECT id, id as childListId FROM Playlist
UNION ALL
SELECT recursiveCTE.id, Plist.id FROM Playlist Plist
INNER JOIN FindAllChild recursiveCTE
ON recursiveCTE.childListId = Plist.parentListId
)
SELECT * FROM FindAllChild WHERE id <> childListId;
CREATE TRIGGER IF NOT EXISTS trigger_after_update_isPersistParent
AFTER UPDATE ON Playlist
    WHEN (old.isPersisted = 0
    AND new.isPersisted = 1)
    OR (old.parentListId != new.parentListId
    AND new.isPersisted = 1)
BEGIN
    UPDATE Playlist SET
        isPersisted = 1
    WHERE id IN (SELECT parentListId FROM PlaylistAllParent WHERE id=new.id);
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_update_isPersistChild
AFTER UPDATE ON Playlist
    WHEN old.isPersisted = 1
    AND new.isPersisted = 0
BEGIN
    UPDATE Playlist SET
        isPersisted = 0
    WHERE id IN (SELECT childListId FROM PlaylistAllChildren WHERE id=new.id);
END;
CREATE TRIGGER IF NOT EXISTS trigger_after_insert_isPersist
AFTER INSERT ON Playlist
    WHEN new.isPersisted = 1
BEGIN
    UPDATE Playlist SET
        isPersisted = 1
    WHERE id IN (SELECT parentListId FROM PlaylistAllParent WHERE id=new.id);
END;
CREATE VIEW IF NOT EXISTS PlaylistPath AS
WITH RECURSIVE Heirarchy AS
(
    SELECT id AS child, parentListId AS parent, title AS name, 1 AS depth FROM Playlist
    UNION ALL
    SELECT child, parentListId AS parent, title AS name, h.depth + 1 AS depth FROM Playlist c
    JOIN Heirarchy h ON h.parent = c.id
    ORDER BY depth DESC
),
OrderedList AS
(
    SELECT id , nextListId, 1 AS position
    FROM Playlist
    WHERE nextListId = 0
    UNION ALL
    SELECT c.id , c.nextListId , l.position + 1
    FROM Playlist c
    INNER JOIN OrderedList l
    ON c.nextListId = l.id
),
NameConcat AS
(
    SELECT
        child AS id,
        GROUP_CONCAT(name ,';') || ';' AS path
    FROM
    (
        SELECT child, name
        FROM Heirarchy
        ORDER BY depth DESC
    )
    GROUP BY child
)
SELECT
    id,
    path,
    ROW_NUMBER() OVER
    (
        ORDER BY
        (SELECT COUNT(*) FROM (SELECT * FROM Heirarchy WHERE child = id) ) DESC,
        (SELECT position FROM OrderedList ol WHERE ol.id = c.id) ASC
    ) AS position
FROM Playlist c
LEFT JOIN NameConcat g USING (id);
CREATE TABLE IF NOT EXISTS PlaylistEntity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    listId INTEGER,
    trackId INTEGER,
    databaseUuid TEXT,
    nextEntityId INTEGER,
    membershipReference INTEGER,
    CONSTRAINT C_NAME_UNIQUE_FOR_LIST UNIQUE (listId, databaseUuid, trackId),
    FOREIGN KEY (listId) REFERENCES Playlist (id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS index_PlaylistEntity_nextEntityId_listId ON PlaylistEntity(nextEntityId, listId);
CREATE TRIGGER IF NOT EXISTS trigger_before_delete_PlaylistEntity
BEFORE DELETE ON PlaylistEntity
WHEN OLD.trackId > 0
BEGIN
    UPDATE PlaylistEntity SET
        nextEntityId = OLD.nextEntityId
    WHERE nextEntityId = OLD.id
    AND listId = OLD.listId;
END;
CREATE TABLE IF NOT EXISTS PreparelistEntity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    trackId INTEGER,
    trackNumber INTEGER,
    FOREIGN KEY (trackId) REFERENCES Track (id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS index_PreparelistEntity_trackId ON PreparelistEntity (trackId);
CREATE TABLE IF NOT EXISTS Smartlist (
    listUuid TEXT NOT NULL PRIMARY KEY,
    title TEXT,
    parentPlaylistPath TEXT,
    nextPlaylistPath TEXT,
    nextListUuid TEXT,
    rules TEXT,
    lastEditTime DATETIME,
    CONSTRAINT C_NAME_UNIQUE_FOR_PARENT UNIQUE (title, parentPlaylistPath),
    CONSTRAINT C_NEXT_LIST_UNIQUE_FOR_PARENT UNIQUE (parentPlaylistPath, nextPlaylistPath, nextListUuid)
);
"#;

/// Engine OS 2.x/3.x splits databases under `Engine Library/Database2`, yet stores `Track.path`
/// relative to `Engine Library` (e.g. `Music/...` or `../deemix Music/...`).
fn effective_engine_path_base(db_dir_on_usb: &str) -> String {
    let base = crate::utils::ensure_usb_relative_path(db_dir_on_usb);
    let parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    if let Some(last) = parts.last() {
        if last.eq_ignore_ascii_case("Database2") {
            return parts[..parts.len() - 1].join("/");
        }
    }
    base
}

fn resolve_relative_to_dir(cleaned: &str, dir_on_usb: &str) -> String {
    let base_norm = crate::utils::normalize_path_separators(dir_on_usb);
    let mut stack: Vec<String> = base_norm
        .split('/')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    let mut path_str = cleaned;
    if path_str.starts_with('/') {
        path_str = path_str.trim_start_matches('/');
        stack.clear();
    }
    for seg in path_str.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop();
        } else {
            stack.push(seg.to_string());
        }
    }
    crate::utils::ensure_usb_relative_path(&stack.join("/"))
}

/// Resuelve una ruta almacenada en `Track.path` (p. ej. `Music/Track.mp3` o `../deemix Music/Track.mp3`
/// en `Engine Library/Database2`) a una ruta relativa normalizada desde la raíz del USB.
pub fn resolve_engine_track_usb_path(
    raw_path: &str,
    db_dir_on_usb: &str,
    known_paths_lower: Option<&HashSet<String>>,
) -> String {
    let cleaned = crate::utils::normalize_path_separators(raw_path);
    if cleaned.is_empty() {
        return String::new();
    }

    let eff_base = effective_engine_path_base(db_dir_on_usb);
    let candidate = resolve_relative_to_dir(&cleaned, &eff_base);
    if let Some(known) = known_paths_lower {
        if known.contains(&candidate.to_ascii_lowercase()) {
            return candidate;
        }
        // Fallback for legacy databases written relative to `Database2` directly (e.g. `../../Music`)
        let raw_candidate = resolve_relative_to_dir(&cleaned, db_dir_on_usb);
        if known.contains(&raw_candidate.to_ascii_lowercase()) {
            return raw_candidate;
        }
        let stripped = crate::utils::ensure_usb_relative_path(
            raw_path.replace('\\', "/").trim_start_matches("../"),
        );
        if known.contains(&stripped.to_ascii_lowercase()) {
            return stripped;
        }
        let el_candidate =
            crate::utils::ensure_usb_relative_path(&format!("Engine Library/{stripped}"));
        if known.contains(&el_candidate.to_ascii_lowercase()) {
            return el_candidate;
        }
    }
    candidate
}

/// Convierte una ruta relativa del USB (p. ej. `Engine Library/Music/Tune.mp3` o `deemix Music/Tune.mp3`)
/// al path relativo que Engine OS espera en `Track.path` (`Music/Tune.mp3` o `../deemix Music/Tune.mp3`).
pub fn usb_path_to_engine_db_path(usb_path: &str, db_dir_on_usb: &str) -> String {
    let target = crate::utils::ensure_usb_relative_path(usb_path);
    let target_parts: Vec<&str> = target.split('/').filter(|p| !p.is_empty()).collect();
    let base_norm = effective_engine_path_base(db_dir_on_usb);
    let base_parts: Vec<&str> = base_norm.split('/').filter(|p| !p.is_empty()).collect();

    let mut common = 0usize;
    while common < target_parts.len()
        && common < base_parts.len()
        && target_parts[common].eq_ignore_ascii_case(base_parts[common])
    {
        common += 1;
    }

    let ups = base_parts.len().saturating_sub(common);
    let mut parts: Vec<String> = vec!["..".to_string(); ups];
    for p in &target_parts[common..] {
        parts.push((*p).to_string());
    }
    if parts.is_empty() {
        target
    } else {
        parts.join("/")
    }
}

fn table_columns(conn: &Connection, table: &str) -> HashSet<String> {
    let mut cols = HashSet::new();
    let sql = format!("PRAGMA table_info({table})");
    if let Ok(mut stmt) = conn.prepare(&sql) {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) {
            for col in rows.flatten() {
                cols.insert(col);
            }
        }
    }
    cols
}

fn sort_linked_playlist_entities(
    rows: &[(i64, i64, Option<String>, i64)],
) -> Vec<(i64, Option<String>)> {
    if rows.is_empty() {
        return Vec::new();
    }
    let by_id: HashMap<i64, &(i64, i64, Option<String>, i64)> =
        rows.iter().map(|r| (r.0, r)).collect();
    let referenced_next: HashSet<i64> = rows.iter().map(|r| r.3).filter(|n| *n > 0).collect();

    let mut ordered = Vec::with_capacity(rows.len());
    let mut visited = HashSet::new();

    for r in rows {
        if !referenced_next.contains(&r.0) {
            let mut cur = Some(r.0);
            while let Some(cid) = cur {
                if !visited.insert(cid) {
                    break;
                }
                if let Some(node) = by_id.get(&cid) {
                    ordered.push((node.1, node.2.clone()));
                    cur = if node.3 > 0 { Some(node.3) } else { None };
                } else {
                    break;
                }
            }
        }
    }
    for r in rows {
        if visited.insert(r.0) {
            ordered.push((r.1, r.2.clone()));
        }
    }
    ordered
}

fn q_decompress(blob: &[u8]) -> Option<Vec<u8>> {
    if blob.len() < 4 {
        return None;
    }
    let expected = u32::from_be_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
    if expected == 0 || expected > 8 * 1024 * 1024 {
        return None;
    }
    let mut decoder = ZlibDecoder::new(&blob[4..]);
    let mut out = Vec::with_capacity(expected);
    decoder.read_to_end(&mut out).ok()?;
    Some(out)
}

fn q_compress(raw: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = encoder.write_all(raw);
    let compressed = encoder.finish().unwrap_or_default();
    let mut out = Vec::with_capacity(4 + compressed.len());
    out.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    out.extend_from_slice(&compressed);
    out
}

/// Encodes `BeatGridMarker` anchors into Engine DJ `PerformanceData.beatData` (`qCompress` + Engine OS layout).
pub fn encode_engine_beat_data(
    markers: &[BeatGridMarker],
    sample_rate: u32,
    bpm: Option<f64>,
    duration_sec: Option<f64>,
) -> Option<Vec<u8>> {
    let mut clean: Vec<BeatGridMarker> = markers
        .iter()
        .filter(|m| m.position_sec.is_finite() && m.position_sec >= 0.0)
        .cloned()
        .collect();
    clean.sort_by(|a, b| a.position_sec.partial_cmp(&b.position_sec).unwrap_or(std::cmp::Ordering::Equal));
    let safe_bpm = clean
        .iter()
        .map(|m| m.bpm)
        .find(|b| (20.0..=300.0).contains(b))
        .or_else(|| bpm.filter(|b| (20.0..=300.0).contains(b)))?;

    let sr = if sample_rate > 0 { sample_rate as f64 } else { 44_100.0 };
    let start_sec = clean.first().map(|m| m.position_sec).unwrap_or(0.0);
    let end_sec = duration_sec
        .filter(|&d| d > start_sec + 1.0)
        .or_else(|| clean.last().map(|m| m.position_sec + 8.0))
        .unwrap_or(start_sec + 180.0);
    let total_samples = (end_sec * sr).round();
    let spb = 60.0 / safe_bpm;

    // Preserve bar phase when marker 0 already carries beat_number (e.g. shifted bar 1.1)
    let first_beat_idx = clean
        .first()
        .and_then(|m| (1..=4).contains(&m.beat_number).then_some((m.beat_number - 1) as i64))
        .unwrap_or(0);
    let end_beats = ((end_sec - start_sec) / spb).ceil().max(4.0) as i64;
    let end_pos_samples = (start_sec + end_beats as f64 * spb) * sr;

    let mut raw = Vec::with_capacity(138);
    raw.extend_from_slice(&sr.to_be_bytes());
    raw.extend_from_slice(&total_samples.to_be_bytes());
    raw.push(1u8); // isBeatGridSet

    let write_markers = |buf: &mut Vec<u8>| {
        buf.extend_from_slice(&2u64.to_be_bytes());
        // Anchor 0
        buf.extend_from_slice(&(start_sec * sr).to_le_bytes());
        buf.extend_from_slice(&first_beat_idx.to_le_bytes());
        buf.extend_from_slice(&(end_beats as i32).to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        // Terminal anchor
        buf.extend_from_slice(&end_pos_samples.to_le_bytes());
        buf.extend_from_slice(&(first_beat_idx + end_beats).to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&1i32.to_le_bytes());
    };
    write_markers(&mut raw);
    write_markers(&mut raw);
    // Preserve trailing Engine OS footer bytes observed in hardware DBs
    raw.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    Some(q_compress(&raw))
}

#[derive(Debug, Clone, Copy)]
struct RawEngineBeatMarker {
    sample_offset: f64,
    beat_index: i64,
}

fn read_engine_beat_markers(raw: &[u8], off: usize, count: usize) -> Option<Vec<RawEngineBeatMarker>> {
    if count > 10_000 {
        return None;
    }
    let needed = off.checked_add(count.checked_mul(24)?)?;
    if needed > raw.len() {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let m = &raw[off + i * 24..off + (i + 1) * 24];
        let sample_offset = f64::from_le_bytes(m[0..8].try_into().ok()?);
        let beat_index = i64::from_le_bytes(m[8..16].try_into().ok()?);
        if !sample_offset.is_finite() {
            return None;
        }
        out.push(RawEngineBeatMarker {
            sample_offset,
            beat_index,
        });
    }
    Some(out)
}

/// Decodes Engine DJ `PerformanceData.beatData` BLOB (`qCompress` + Engine OS beat grid).
/// Prefers user-adjusted beat grid markers over default auto-analyzed markers when present.
pub fn decode_engine_beat_data(
    blob: &[u8],
    fallback_sr: u32,
    fallback_bpm: Option<f64>,
) -> Vec<BeatGridMarker> {
    let Some(raw) = q_decompress(blob) else {
        return Vec::new();
    };
    if raw.len() < 25 {
        return Vec::new();
    }
    let header_sr = f64::from_be_bytes([
        raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
    ]);
    let sr = if header_sr.is_finite() && (8_000.0..=384_000.0).contains(&header_sr) {
        header_sr
    } else if fallback_sr > 0 {
        fallback_sr as f64
    } else {
        44_100.0
    };

    let n_default = u64::from_be_bytes([
        raw[17], raw[18], raw[19], raw[20], raw[21], raw[22], raw[23], raw[24],
    ]) as usize;
    let Some(default_markers) = read_engine_beat_markers(&raw, 25, n_default) else {
        return Vec::new();
    };

    let off2 = 25 + n_default * 24;
    let adjusted_markers = if off2 + 8 <= raw.len() {
        let n_adjusted = u64::from_be_bytes([
            raw[off2],
            raw[off2 + 1],
            raw[off2 + 2],
            raw[off2 + 3],
            raw[off2 + 4],
            raw[off2 + 5],
            raw[off2 + 6],
            raw[off2 + 7],
        ]) as usize;
        if n_adjusted > 0 {
            read_engine_beat_markers(&raw, off2 + 8, n_adjusted).unwrap_or_default()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let selected = if !adjusted_markers.is_empty() {
        adjusted_markers
    } else {
        default_markers
    };
    if selected.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(selected.len());
    for i in 0..selected.len() {
        let cur = selected[i];
        let mut pos_sec = cur.sample_offset / sr;
        let mut beat_idx = cur.beat_index;
        let bpm = if i + 1 < selected.len() {
            let nxt = selected[i + 1];
            let dt = (nxt.sample_offset - cur.sample_offset) / sr;
            let db = (nxt.beat_index - cur.beat_index) as f64;
            if dt > 0.001 && db > 0.0 {
                let b = 60.0 * db / dt;
                if (20.0..=300.0).contains(&b) {
                    (b * 100.0).round() / 100.0
                } else {
                    fallback_bpm.filter(|&v| v > 0.0).unwrap_or(0.0)
                }
            } else {
                fallback_bpm.filter(|&v| v > 0.0).unwrap_or(0.0)
            }
        } else {
            out.last()
                .map(|prev: &BeatGridMarker| prev.bpm)
                .filter(|&b| b > 0.0)
                .or_else(|| fallback_bpm.filter(|&v| v > 0.0))
                .unwrap_or(0.0)
        };

        // Engine DJ frequently places anchor[0] at a negative pre-roll count-in beat (e.g. -4).
        // Advance forward to the first beat >= 0.0 s while keeping phase & bar alignment exact.
        if pos_sec < 0.0 && bpm > 0.0 {
            let spb = 60.0 / bpm;
            let k = (-pos_sec / spb).ceil() as i64;
            let shifted = pos_sec + k as f64 * spb;
            let next_limit = selected
                .get(i + 1)
                .map(|n| n.sample_offset / sr)
                .unwrap_or(f64::INFINITY);
            if shifted < next_limit {
                pos_sec = shifted.max(0.0);
                beat_idx += k;
            } else {
                continue;
            }
        }
        if !pos_sec.is_finite() || pos_sec < 0.0 {
            continue;
        }
        let beat_number = (beat_idx.rem_euclid(4) + 1) as u8;
        out.push(BeatGridMarker {
            position_sec: pos_sec,
            bpm,
            beat_number,
        });
    }
    out
}

fn parse_track_data_sample_rate(blob: &[u8]) -> Option<u32> {
    let raw = q_decompress(blob)?;
    if raw.len() < 8 {
        return None;
    }
    let sr = f64::from_be_bytes(raw[0..8].try_into().ok()?);
    if sr.is_finite() && (8000.0..=384000.0).contains(&sr) {
        Some(sr.round() as u32)
    } else {
        None
    }
}

/// Encodes up to 8 Hot Cues into Engine DJ `Track.quickCues` (`qCompress` + big-endian frames).
pub fn encode_engine_quick_cues(cues: &[StudioCuePoint], sample_rate: u32) -> Vec<u8> {
    let sr = if sample_rate > 0 { sample_rate as f64 } else { 44100.0 };
    let mut by_slot: HashMap<u8, &StudioCuePoint> = HashMap::new();
    for cue in cues {
        if cue.slot <= 7 && cue.position_sec.is_finite() && cue.position_sec >= 0.0 {
            by_slot.entry(cue.slot).or_insert(cue);
        }
    }

    let mut raw = Vec::with_capacity(8 + 8 * 32);
    raw.extend_from_slice(&8u64.to_be_bytes());
    for slot in 0u8..8 {
        if let Some(cue) = by_slot.get(&slot) {
            let mut label = if cue.name.trim().is_empty() {
                format!("Cue {}", slot + 1)
            } else {
                cue.name.trim().to_string()
            };
            while label.len() > 250 {
                label.pop();
            }
            let label_bytes = label.as_bytes();
            let pos_samples = (cue.position_sec * sr).round().max(0.0);
            let color_hex = if cue.color.trim().is_empty() {
                default_cue_color_hex(slot)
            } else {
                cue.color.as_str()
            };
            let (r, g, b) = parse_hex_rgb(color_hex);
            let argb = (0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            raw.push(label_bytes.len() as u8);
            raw.extend_from_slice(label_bytes);
            raw.extend_from_slice(&pos_samples.to_be_bytes());
            raw.extend_from_slice(&argb.to_be_bytes());
        } else {
            raw.push(0u8);
            raw.extend_from_slice(&(-1.0f64).to_be_bytes());
            raw.extend_from_slice(&0u32.to_be_bytes());
        }
    }
    // Flags/footer byte preserved by libdjinterop / Engine OS
    raw.push(0x01);
    raw.push(0x00);
    q_compress(&raw)
}

/// Decodes Engine DJ `Track.quickCues` BLOB into `StudioCuePoint` entries.
pub fn decode_engine_quick_cues(blob: &[u8], sample_rate: u32) -> Vec<StudioCuePoint> {
    let sr = if sample_rate > 0 { sample_rate as f64 } else { 44100.0 };
    let Some(raw) = q_decompress(blob) else {
        return Vec::new();
    };
    if raw.len() < 8 {
        return Vec::new();
    }
    let count = u64::from_be_bytes(raw[0..8].try_into().unwrap_or([0; 8])).min(16) as usize;
    let mut off = 8usize;
    let mut out = Vec::new();

    for idx in 0..count {
        if off >= raw.len() {
            break;
        }
        let label_len = raw[off] as usize;
        off += 1;
        if off + label_len + 12 > raw.len() {
            break;
        }
        let name = String::from_utf8_lossy(&raw[off..off + label_len])
            .trim()
            .to_string();
        off += label_len;
        let pos_samples = f64::from_be_bytes(raw[off..off + 8].try_into().unwrap_or([0; 8]));
        off += 8;
        let argb = u32::from_be_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
        off += 4;

        if idx < 8 && pos_samples.is_finite() && pos_samples >= 0.0 {
            let slot = idx as u8;
            let r = ((argb >> 16) & 0xFF) as u8;
            let g = ((argb >> 8) & 0xFF) as u8;
            let b = (argb & 0xFF) as u8;
            let color = if (argb >> 24) != 0 && (r != 0 || g != 0 || b != 0) {
                rgb_to_hex(r, g, b)
            } else {
                default_cue_color_hex(slot).to_string()
            };
            out.push(StudioCuePoint {
                slot,
                position_sec: pos_samples / sr,
                name,
                color,
            });
        }
    }
    out
}

/// Parsea `Engine Library/Database2/m.db` (o `Engine Library/m.db`) extrayendo pistas, playlists, cues y claves Camelot.
pub fn parse_engine_mdb(
    db_path: &Path,
    db_dir_on_usb: &str,
    known_paths_lower: Option<&HashSet<String>>,
) -> Result<ParsedEngineDb, EngineDjError> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    let mut db_uuid = String::new();
    let mut schema_major = 2i64;
    if let Ok(mut stmt) = conn.prepare("SELECT uuid, schemaVersionMajor FROM Information LIMIT 1") {
        if let Ok(mut rows) = stmt.query([]) {
            if let Ok(Some(row)) = rows.next() {
                db_uuid = row.get::<_, Option<String>>(0)?.unwrap_or_default();
                schema_major = row.get::<_, Option<i64>>(1)?.unwrap_or(2);
            }
        }
    }

    let track_cols = table_columns(&conn, "Track");
    let perf_cols = table_columns(&conn, "PerformanceData");
    let has_perf_table = !perf_cols.is_empty();
    let has_origin =
        track_cols.contains("originDatabaseUuid") && track_cols.contains("originTrackId");
    let has_bpm_analyzed = track_cols.contains("bpmAnalyzed");
    let has_file_bytes = track_cols.contains("fileBytes");
    let has_comment = track_cols.contains("comment");
    let has_year = track_cols.contains("year");
    let has_is_analyzed = track_cols.contains("isAnalyzed");

    let quick_cues_expr = match (
        has_perf_table && perf_cols.contains("quickCues"),
        track_cols.contains("quickCues"),
    ) {
        (true, true) => "COALESCE(pd.quickCues, Track.quickCues)",
        (true, false) => "pd.quickCues",
        (false, true) => "Track.quickCues",
        (false, false) => "NULL",
    };
    let track_data_expr = match (
        has_perf_table && perf_cols.contains("trackData"),
        track_cols.contains("trackData"),
    ) {
        (true, true) => "COALESCE(pd.trackData, Track.trackData)",
        (true, false) => "pd.trackData",
        (false, true) => "Track.trackData",
        (false, false) => "NULL",
    };
    let beat_data_expr = match (
        has_perf_table && perf_cols.contains("beatData"),
        track_cols.contains("beatData"),
    ) {
        (true, true) => "COALESCE(pd.beatData, Track.beatData)",
        (true, false) => "pd.beatData",
        (false, true) => "Track.beatData",
        (false, false) => "NULL",
    };
    let join_perf = if has_perf_table {
        "LEFT JOIN PerformanceData pd ON pd.trackId = Track.id"
    } else {
        ""
    };

    let sql = format!(
        "SELECT Track.id, Track.path, Track.filename, Track.title, Track.artist, Track.album, Track.genre, Track.bpm, Track.key, Track.length, Track.bitrate, {}, {}, {}, {}, {}, {}, {}, {}, {} FROM Track {}",
        if has_bpm_analyzed { "Track.bpmAnalyzed" } else { "NULL" },
        if has_file_bytes { "Track.fileBytes" } else { "NULL" },
        if has_comment { "Track.comment" } else { "NULL" },
        if has_year { "Track.year" } else { "NULL" },
        if has_is_analyzed { "Track.isAnalyzed" } else { "NULL" },
        if has_origin {
            "Track.originDatabaseUuid, Track.originTrackId"
        } else {
            "NULL, NULL"
        },
        quick_cues_expr,
        track_data_expr,
        beat_data_expr,
        join_perf
    );

    let mut tracks = Vec::new();
    let mut track_by_origin: HashMap<(String, i64), i64> = HashMap::new();
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let raw_path: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
        let filename: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
        let path_input = if raw_path.trim().is_empty() {
            filename.clone()
        } else {
            raw_path.clone()
        };
        let usb_path = resolve_engine_track_usb_path(&path_input, db_dir_on_usb, known_paths_lower);
        let title_raw: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
        let artist_raw: String = row.get::<_, Option<String>>(4)?.unwrap_or_default();
        let album = row
            .get::<_, Option<String>>(5)?
            .filter(|s| !s.trim().is_empty());
        let genre = row
            .get::<_, Option<String>>(6)?
            .filter(|s| !s.trim().is_empty());
        let bpm_int: Option<f64> = row.get::<_, Option<i64>>(7)?.map(|v| v as f64);
        let bpm_real: Option<f64> = row.get::<_, Option<f64>>(11)?;
        let bpm = bpm_real
            .filter(|b| *b > 0.0)
            .or_else(|| bpm_int.filter(|b| *b > 0.0))
            .map(|b| (b * 100.0).round() / 100.0);
        let key_idx: Option<i64> = row.get(8)?;
        let duration_sec = row
            .get::<_, Option<i64>>(9)?
            .filter(|d| *d > 0)
            .map(|d| d as f64);
        let bitrate_kbps = row
            .get::<_, Option<i64>>(10)?
            .filter(|b| *b > 0)
            .map(|b| b as u32);
        let file_size = row
            .get::<_, Option<i64>>(12)?
            .filter(|s| *s > 0)
            .map(|s| s as u64);
        let comment = row
            .get::<_, Option<String>>(13)?
            .filter(|s| !s.trim().is_empty());
        let year = row
            .get::<_, Option<i64>>(14)?
            .filter(|y| *y > 0)
            .map(|y| y as u16);
        let is_analyzed = row
            .get::<_, Option<i64>>(15)?
            .map(|v| v != 0);
        let musical_key = Some(crate::harmonic::engine_key_to_camelot(key_idx, is_analyzed))
            .filter(|s| !s.is_empty());
        let origin_db_uuid: Option<String> = row.get(16)?;
        let origin_track_id: Option<i64> = row.get(17)?;
        let quick_cues_blob: Option<Vec<u8>> = row.get(18)?;
        let track_data_blob: Option<Vec<u8>> = row.get(19)?;
        let beat_data_blob: Option<Vec<u8>> = row.get(20)?;
        let inferred_sr = track_data_blob
            .as_deref()
            .and_then(parse_track_data_sample_rate)
            .unwrap_or(44100);
        let cue_points = quick_cues_blob
            .as_deref()
            .map(|b| decode_engine_quick_cues(b, inferred_sr))
            .unwrap_or_default();
        let beat_grid = beat_data_blob
            .as_deref()
            .map(|b| decode_engine_beat_data(b, inferred_sr, bpm))
            .unwrap_or_default();

        if let (Some(ou), Some(ot)) = (&origin_db_uuid, origin_track_id) {
            track_by_origin.insert((ou.clone(), ot), id);
        }

        let fallback_title = if filename.is_empty() {
            usb_path.rsplit('/').next().unwrap_or("Track").to_string()
        } else {
            filename
        };

        tracks.push(EngineTrackRecord {
            id,
            usb_path,
            raw_path,
            title: if title_raw.trim().is_empty() {
                fallback_title
            } else {
                title_raw
            },
            artist: if artist_raw.trim().is_empty() {
                "Unknown Artist".to_string()
            } else {
                artist_raw
            },
            album,
            genre,
            bpm,
            musical_key,
            duration_sec,
            bitrate_kbps,
            file_size,
            year,
            comment,
            origin_track_id,
            origin_db_uuid,
            cue_points,
            beat_grid,
        });
    }

    let track_id_set: HashSet<i64> = tracks.iter().map(|t| t.id).collect();

    let pl_cols = table_columns(&conn, "Playlist");
    let has_persisted = pl_cols.contains("isPersisted");
    let mut raw_playlists: Vec<(i64, String, i64, bool)> = Vec::new();
    let pl_sql = format!(
        "SELECT id, title, parentListId, {} FROM Playlist ORDER BY id ASC",
        if has_persisted { "isPersisted" } else { "1" }
    );
    if let Ok(mut pl_stmt) = conn.prepare(&pl_sql) {
        if let Ok(mut pl_rows) = pl_stmt.query([]) {
            while let Ok(Some(row)) = pl_rows.next() {
                let id: i64 = row.get(0)?;
                let title: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
                let parent_id: i64 = row.get::<_, Option<i64>>(2)?.unwrap_or(0);
                let persisted: i64 = row.get::<_, Option<i64>>(3)?.unwrap_or(1);
                raw_playlists.push((id, title, parent_id, persisted != 0));
            }
        }
    }

    let pl_lookup: HashMap<i64, (String, i64)> = raw_playlists
        .iter()
        .map(|(id, t, p, _)| (*id, (t.clone(), *p)))
        .collect();

    let pe_cols = table_columns(&conn, "PlaylistEntity");
    let has_db_uuid = pe_cols.contains("databaseUuid");
    let has_next_ent = pe_cols.contains("nextEntityId");
    let pe_sql = format!(
        "SELECT id, listId, trackId, {}, {} FROM PlaylistEntity ORDER BY id ASC",
        if has_db_uuid { "databaseUuid" } else { "NULL" },
        if has_next_ent { "nextEntityId" } else { "0" }
    );

    let mut entities_by_list: HashMap<i64, Vec<(i64, i64, Option<String>, i64)>> = HashMap::new();
    if let Ok(mut pe_stmt) = conn.prepare(&pe_sql) {
        if let Ok(mut pe_rows) = pe_stmt.query([]) {
            while let Ok(Some(row)) = pe_rows.next() {
                let eid: i64 = row.get(0)?;
                let lid: i64 = row.get(1)?;
                let tid: i64 = row.get(2)?;
                let dbuuid: Option<String> = row.get(3)?;
                let next_eid: i64 = row.get::<_, Option<i64>>(4)?.unwrap_or(0);
                entities_by_list
                    .entry(lid)
                    .or_default()
                    .push((eid, tid, dbuuid, next_eid));
            }
        }
    }

    let mut playlists = Vec::new();
    for (pid, title, parent_id, is_persisted) in raw_playlists {
        if !is_persisted || title.trim().is_empty() {
            continue;
        }
        let ents = entities_by_list.remove(&pid).unwrap_or_default();
        let ordered = sort_linked_playlist_entities(&ents);
        let mut resolved_ids = Vec::with_capacity(ordered.len());
        for (tid, ent_uuid) in ordered {
            if track_id_set.contains(&tid) {
                resolved_ids.push(tid);
            } else if let Some(u) = ent_uuid {
                if let Some(&mapped_id) = track_by_origin.get(&(u, tid)) {
                    resolved_ids.push(mapped_id);
                }
            }
        }

        if resolved_ids.is_empty() && pl_lookup.values().any(|(_, p)| *p == pid) {
            continue;
        }

        let mut chain = Vec::new();
        let mut cur = parent_id;
        let mut guard = 0usize;
        while cur > 0 && guard < 16 {
            guard += 1;
            if let Some((pname, gp)) = pl_lookup.get(&cur) {
                chain.push(pname.clone());
                cur = *gp;
            } else {
                break;
            }
        }
        chain.reverse();

        playlists.push(EnginePlaylistRecord {
            id: pid,
            title,
            parent_list_id: parent_id,
            folder_path: chain.join(" / "),
            track_ids: resolved_ids,
        });
    }

    Ok(ParsedEngineDb {
        db_uuid,
        schema_major,
        tracks,
        playlists,
    })
}

/// Inserta o actualiza una playlist y sus pistas en `Engine Library/Database2/m.db`.
/// Si el archivo SQLite no existe, inicializa el esquema Engine DJ `2.21.2`.
static ENGINE_STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

fn sqlite_sidecar_path(base: &Path, suffix: &str) -> PathBuf {
    let mut os = OsString::from(base.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}

struct StageTempDirGuard(PathBuf);

impl Drop for StageTempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn clear_readonly_if_needed(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

/// Stages SQLite writes through a local temporary directory so FAT32/exFAT/macOS FSKit
/// removable volumes never fail with `SQLITE_READONLY` (`attempt to write a readonly database`)
/// or stray `-wal`/`-shm` locking issues, then persists a clean `DELETE`-journal `m.db`.
fn with_staged_sqlite_write<T, F>(
    db_path: &Path,
    ensure_schema: bool,
    f: F,
) -> Result<T, EngineDjError>
where
    F: FnOnce(&mut Connection) -> Result<T, EngineDjError>,
{
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = ENGINE_STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage_dir = std::env::temp_dir().join(format!(
        "dedupp_eng_stage_{}_{}_{}",
        std::process::id(),
        nanos,
        seq
    ));
    std::fs::create_dir_all(&stage_dir)?;
    let _guard = StageTempDirGuard(stage_dir.clone());

    let staged_db = stage_dir.join("m.db");
    let has_nonempty_db = std::fs::metadata(db_path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false);
    if has_nonempty_db {
        std::fs::copy(db_path, &staged_db)?;
        clear_readonly_if_needed(&staged_db);
        for suffix in ["-wal", "-shm", "-journal"] {
            let src_sidecar = sqlite_sidecar_path(db_path, suffix);
            if src_sidecar.is_file() {
                let dst_sidecar = sqlite_sidecar_path(&staged_db, suffix);
                let _ = std::fs::copy(&src_sidecar, &dst_sidecar);
                clear_readonly_if_needed(&dst_sidecar);
            }
        }
    }

    let mut conn = Connection::open(&staged_db)?;
    let _ = conn.execute_batch(
        "PRAGMA busy_timeout = 5000; PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;",
    );

    if ensure_schema {
        let info_cols = table_columns(&conn, "Information");
        let track_cols = table_columns(&conn, "Track");
        let has_playlist_path_view: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'view' AND name = 'PlaylistPath')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        let has_list_trigger: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'trigger' AND name = 'trigger_before_insert_List')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);

        if !info_cols.is_empty() && !info_cols.contains("lastRekordBoxLibraryImportReadCounter") {
            let _ = conn.execute(
                "ALTER TABLE Information ADD COLUMN lastRekordBoxLibraryImportReadCounter INTEGER",
                [],
            );
            let _ = conn.execute(
                "UPDATE Information SET schemaVersionMajor = 3, schemaVersionMinor = 0, schemaVersionPatch = 2 WHERE schemaVersionMajor IS NULL OR schemaVersionMajor < 3",
                [],
            );
        }
        if !track_cols.is_empty() && !track_cols.contains("albumArtSourceHash") {
            let _ = conn.execute(
                "ALTER TABLE Track ADD COLUMN albumArtSourceHash CHAR(40)",
                [],
            );
        }

        if info_cols.is_empty()
            || track_cols.is_empty()
            || table_columns(&conn, "PerformanceData").is_empty()
            || table_columns(&conn, "Playlist").is_empty()
            || table_columns(&conn, "PlaylistEntity").is_empty()
            || !has_playlist_path_view
            || !has_list_trigger
        {
            conn.execute_batch(ENGINE_3_0_2_DDL)?;
            let _ = conn.execute(
                "INSERT OR IGNORE INTO PerformanceData(trackId) SELECT id FROM Track",
                [],
            );
        }

        let user_ver: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap_or(0);
        if user_ver == 0 {
            let _ = conn.execute_batch(&format!("PRAGMA user_version = {ENGINE_3_0_2_USER_VERSION};"));
        }
    }

    let result = f(&mut conn)?;

    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;");
    drop(conn);

    clear_readonly_if_needed(db_path);
    let tmp_dest = sqlite_sidecar_path(db_path, ".dedupp_tmp");
    clear_readonly_if_needed(&tmp_dest);
    std::fs::copy(&staged_db, &tmp_dest)?;
    if std::fs::rename(&tmp_dest, db_path).is_err() {
        std::fs::copy(&staged_db, db_path)?;
        let _ = std::fs::remove_file(&tmp_dest);
    }

    for suffix in ["-wal", "-shm", "-journal"] {
        let stale = sqlite_sidecar_path(db_path, suffix);
        if stale.exists() {
            clear_readonly_if_needed(&stale);
            let _ = std::fs::remove_file(&stale);
        }
    }

    Ok(result)
}

pub fn upsert_engine_playlist_mdb(
    db_path: &Path,
    playlist_title: &str,
    mode: crate::types::ConflictStrategy,
    tracks: &[EngineTrackInsertInput],
    db_dir_on_usb: &str,
) -> Result<String, EngineDjError> {
    with_staged_sqlite_write(db_path, true, |conn| {
        let info_cols = table_columns(conn, "Information");
        let db_uuid: String = conn
            .query_row("SELECT uuid FROM Information LIMIT 1", [], |r| r.get::<_, String>(0))
            .unwrap_or_default();
        let db_uuid = if db_uuid.trim().is_empty() {
            let new_uuid = crate::utils::generate_uuid_v4();
            if info_cols.contains("lastRekordBoxLibraryImportReadCounter") {
                conn.execute(
                    "INSERT INTO Information (uuid, schemaVersionMajor, schemaVersionMinor, schemaVersionPatch, currentPlayedIndiciator, lastRekordBoxLibraryImportReadCounter) VALUES (?1, 3, 0, 2, 0, NULL)",
                    rusqlite::params![&new_uuid],
                )?;
            } else {
                conn.execute(
                    "INSERT INTO Information (uuid, schemaVersionMajor, schemaVersionMinor, schemaVersionPatch, currentPlayedIndiciator, lastEditTimeStamp) VALUES (?1, 3, 0, 2, 0, datetime('now'))",
                    rusqlite::params![&new_uuid],
                )?;
            }
            new_uuid
        } else {
            db_uuid
        };

        let track_cols = table_columns(conn, "Track");
        let perf_cols = table_columns(conn, "PerformanceData");
        let has_perf_table = !perf_cols.is_empty();
        let pl_cols = table_columns(conn, "Playlist");
        let pe_cols = table_columns(conn, "PlaylistEntity");
        let has_list_insert_trigger: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'trigger' AND name = 'trigger_before_insert_List')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        let now_unix_sec = chrono::Utc::now().timestamp();

    let tx = conn.transaction()?;

    let mut existing_tracks: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = tx.prepare("SELECT id, path FROM Track")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let tid: i64 = row.get(0)?;
            let p: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let resolved = resolve_engine_track_usb_path(&p, db_dir_on_usb, None);
            existing_tracks.insert(resolved.to_ascii_lowercase(), tid);
        }
    }

    let mut target_track_ids = Vec::with_capacity(tracks.len());
    for t in tracks {
        let rel = crate::utils::ensure_usb_relative_path(&t.usb_path);
        let key = rel.to_ascii_lowercase();
        let engine_key = crate::harmonic::camelot_to_engine_key(t.musical_key.as_deref());
        if let Some(&tid) = existing_tracks.get(&key) {
            let mut set_clauses: Vec<String> = Vec::new();
            let mut uvals: Vec<rusqlite::types::Value> = Vec::new();
            let mut add_set = |col: &str, val: rusqlite::types::Value| {
                if track_cols.contains(col) {
                    let idx = uvals.len() + 1;
                    set_clauses.push(format!("{col} = ?{idx}"));
                    uvals.push(val);
                }
            };
            if !t.title.trim().is_empty() {
                add_set("title", t.title.clone().into());
            }
            if !t.artist.trim().is_empty() && t.artist != "Unknown Artist" {
                add_set("artist", t.artist.clone().into());
            }
            if let Some(alb) = t.album.as_deref().filter(|s| !s.trim().is_empty()) {
                add_set("album", alb.to_string().into());
            }
            if let Some(gen) = t.genre.as_deref().filter(|s| !s.trim().is_empty()) {
                add_set("genre", gen.to_string().into());
            }
            if let Some(com) = t.comment.as_deref().filter(|s| !s.trim().is_empty()) {
                add_set("comment", com.to_string().into());
            }
            if let Some(b) = t.bpm.filter(|v| *v > 0.0) {
                add_set("bpm", (b.round() as i64).into());
                add_set("bpmAnalyzed", b.into());
            }
            if let Some(ek) = engine_key {
                add_set("key", ek.into());
            }
            if let Some(yr) = t.year.filter(|y| *y > 0) {
                add_set("year", (yr as i64).into());
            }
            if !t.cue_points.is_empty() || t.clear_cues_when_empty {
                let blob = encode_engine_quick_cues(&t.cue_points, t.sample_rate.unwrap_or(44100));
                if has_perf_table && perf_cols.contains("quickCues") {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO PerformanceData (trackId) VALUES (?1)",
                        rusqlite::params![tid],
                    );
                    let _ = tx.execute(
                        "UPDATE PerformanceData SET quickCues = ?1 WHERE trackId = ?2",
                        rusqlite::params![blob, tid],
                    );
                } else {
                    add_set("quickCues", blob.into());
                }
            }
            if !t.beat_grid.is_empty() {
                if let Some(bg_blob) = encode_engine_beat_data(
                    &t.beat_grid,
                    t.sample_rate.unwrap_or(44100),
                    t.bpm,
                    t.duration_sec,
                ) {
                    if has_perf_table && perf_cols.contains("beatData") {
                        let _ = tx.execute(
                            "INSERT OR IGNORE INTO PerformanceData (trackId) VALUES (?1)",
                            rusqlite::params![tid],
                        );
                        let existing_bd_len: usize = tx
                            .query_row(
                                "SELECT COALESCE(length(beatData), 0) FROM PerformanceData WHERE trackId = ?1",
                                rusqlite::params![tid],
                                |r| r.get::<_, usize>(0),
                            )
                            .unwrap_or(0);
                        if existing_bd_len <= 12 {
                            let _ = tx.execute(
                                "UPDATE PerformanceData SET beatData = ?1 WHERE trackId = ?2",
                                rusqlite::params![bg_blob, tid],
                            );
                        }
                    } else if track_cols.contains("beatData") {
                        let existing_bd_len: usize = tx
                            .query_row(
                                "SELECT COALESCE(length(beatData), 0) FROM Track WHERE id = ?1",
                                rusqlite::params![tid],
                                |r| r.get::<_, usize>(0),
                            )
                            .unwrap_or(0);
                        if existing_bd_len <= 12 {
                            add_set("beatData", bg_blob.into());
                        }
                    }
                }
            }
            if !set_clauses.is_empty() {
                let id_param = uvals.len() + 1;
                uvals.push(tid.into());
                let usql = format!(
                    "UPDATE Track SET {} WHERE id = ?{id_param}",
                    set_clauses.join(", ")
                );
                let _ = tx.execute(&usql, rusqlite::params_from_iter(uvals));
            }
            target_track_ids.push(tid);
            continue;
        }

        let engine_rel = usb_path_to_engine_db_path(&rel, db_dir_on_usb);
        let filename = rel.rsplit('/').next().unwrap_or("track.mp3").to_string();
        let file_type = rel
            .rsplit('.')
            .next()
            .unwrap_or("mp3")
            .to_ascii_lowercase();

        let mut col_names: Vec<&str> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();

        macro_rules! push_col {
            ($col:expr, $val:expr) => {
                if track_cols.contains($col) {
                    col_names.push($col);
                    values.push($val.into());
                }
            };
        }

        push_col!("path", engine_rel);
        push_col!("filename", filename);
        push_col!("title", t.title.clone());
        push_col!("artist", t.artist.clone());
        push_col!("album", t.album.clone().unwrap_or_default());
        push_col!("genre", t.genre.clone().unwrap_or_default());
        push_col!("comment", t.comment.clone().unwrap_or_default());
        push_col!("length", t.duration_sec.map(|d| d.round() as i64).unwrap_or(0));
        push_col!("bpm", t.bpm.map(|b| b.round() as i64).unwrap_or(0));
        if let Some(b) = t.bpm.filter(|v| *v > 0.0) {
            push_col!("bpmAnalyzed", b);
        }
        if let Some(ek) = engine_key {
            push_col!("key", ek);
        }
        if let Some(br) = t.bitrate_kbps {
            push_col!("bitrate", br as i64);
        }
        if let Some(sz) = t.file_size {
            push_col!("fileBytes", sz as i64);
        }
        if let Some(yr) = t.year {
            push_col!("year", yr as i64);
        }
        let encoded_cues = if !t.cue_points.is_empty() {
            let blob = encode_engine_quick_cues(&t.cue_points, t.sample_rate.unwrap_or(44100));
            if !has_perf_table {
                push_col!("quickCues", blob.clone());
            }
            Some(blob)
        } else {
            None
        };
        let encoded_beat_grid = if !t.beat_grid.is_empty() {
            if let Some(blob) = encode_engine_beat_data(
                &t.beat_grid,
                t.sample_rate.unwrap_or(44100),
                t.bpm,
                t.duration_sec,
            ) {
                if !has_perf_table {
                    push_col!("beatData", blob.clone());
                }
                Some(blob)
            } else {
                None
            }
        } else {
            None
        };
        push_col!("fileType", file_type);
        push_col!("rating", 0i64);
        push_col!("isAvailable", 1i64);
        push_col!("isPlayed", 0i64);
        push_col!("isAnalyzed", 0i64);
        push_col!("isMetadataImported", 1i64);
        push_col!("isMetadataOfPackedTrackChanged", 0i64);
        push_col!("isPerfomanceDataOfPackedTrackChanged", 0i64);
        push_col!("pdbImportKey", 0i64);
        push_col!("isBeatGridLocked", 0i64);
        push_col!("streamingFlags", 0i64);
        push_col!("explicitLyrics", 0i64);
        push_col!("dateCreated", now_unix_sec);
        push_col!("dateAdded", now_unix_sec);
        push_col!("lastEditTime", now_unix_sec);
        push_col!("originDatabaseUuid", db_uuid.clone());

        let placeholders: Vec<String> = (1..=col_names.len()).map(|i| format!("?{i}")).collect();
        let insert_sql = format!(
            "INSERT INTO Track ({}) VALUES ({})",
            col_names.join(", "),
            placeholders.join(", ")
        );
        tx.execute(&insert_sql, rusqlite::params_from_iter(values))?;
        let new_id = tx.last_insert_rowid();
        if track_cols.contains("originTrackId") {
            let _ = tx.execute(
                "UPDATE Track SET originTrackId = ?1 WHERE id = ?1 AND (originTrackId IS NULL OR originTrackId = 0)",
                rusqlite::params![new_id],
            );
        }
        if has_perf_table {
            let _ = tx.execute(
                "INSERT OR IGNORE INTO PerformanceData (trackId) VALUES (?1)",
                rusqlite::params![new_id],
            );
            if let Some(blob) = encoded_cues {
                if perf_cols.contains("quickCues") {
                    let _ = tx.execute(
                        "UPDATE PerformanceData SET quickCues = ?1 WHERE trackId = ?2",
                        rusqlite::params![blob, new_id],
                    );
                }
            }
            if let Some(bg_blob) = encoded_beat_grid {
                if perf_cols.contains("beatData") {
                    let _ = tx.execute(
                        "UPDATE PerformanceData SET beatData = ?1 WHERE trackId = ?2",
                        rusqlite::params![bg_blob, new_id],
                    );
                }
            }
        }
        existing_tracks.insert(key, new_id);
        target_track_ids.push(new_id);
    }

    let mut final_title = playlist_title.trim().to_string();
    if final_title.is_empty() {
        final_title = "Setlist".to_string();
    }
    if mode == crate::types::ConflictStrategy::Rename {
        let mut names = HashSet::new();
        {
            let mut stmt = tx.prepare("SELECT title FROM Playlist WHERE parentListId = 0")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                if let Ok(Some(t)) = row.get::<_, Option<String>>(0) {
                    names.insert(t.to_ascii_lowercase());
                }
            }
        }
        let base = final_title.clone();
        let mut idx = 2usize;
        while names.contains(&final_title.to_ascii_lowercase()) {
            final_title = format!("{base} ({idx})");
            idx += 1;
        }
    }

    let existing_pl_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM Playlist WHERE lower(title) = lower(?1) AND parentListId = 0 LIMIT 1",
            rusqlite::params![&final_title],
            |r| r.get(0),
        )
        .ok();

    let playlist_id = if let Some(pid) = existing_pl_id {
        if pl_cols.contains("lastEditTime") {
            let _ = tx.execute(
                "UPDATE Playlist SET lastEditTime = datetime('now'), isPersisted = 1, isExplicitlyExported = 1 WHERE id = ?1",
                rusqlite::params![pid],
            );
        }
        pid
    } else {
        let has_next_list = pl_cols.contains("nextListId");
        let insert_next_id = if !has_next_list || has_list_insert_trigger {
            0i64
        } else {
            tx.query_row(
                "SELECT COALESCE(MIN(nextListId), 0) - 1 FROM Playlist WHERE parentListId = 0",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(-1)
            .min(-1)
        };

        let mut pcols = vec!["title", "parentListId"];
        let mut pvals: Vec<rusqlite::types::Value> = vec![final_title.clone().into(), 0i64.into()];
        if pl_cols.contains("isPersisted") {
            pcols.push("isPersisted");
            pvals.push(1i64.into());
        }
        if has_next_list {
            pcols.push("nextListId");
            pvals.push(insert_next_id.into());
        }
        if pl_cols.contains("isExplicitlyExported") {
            pcols.push("isExplicitlyExported");
            pvals.push(1i64.into());
        }
        let has_pl_edit_time = pl_cols.contains("lastEditTime");
        let mut ph: Vec<String> = (1..=pcols.len()).map(|i| format!("?{i}")).collect();
        if has_pl_edit_time {
            pcols.push("lastEditTime");
            ph.push("datetime('now')".to_string());
        }
        let psql = format!(
            "INSERT INTO Playlist ({}) VALUES ({})",
            pcols.join(", "),
            ph.join(", ")
        );
        tx.execute(&psql, rusqlite::params_from_iter(pvals))?;
        let new_pl_id = tx.last_insert_rowid();

        if has_next_list && !has_list_insert_trigger {
            tx.execute(
                "UPDATE Playlist SET nextListId = ?1 WHERE parentListId = 0 AND nextListId = 0 AND id != ?1",
                rusqlite::params![new_pl_id],
            )?;
            tx.execute(
                "UPDATE Playlist SET nextListId = 0 WHERE id = ?1",
                rusqlite::params![new_pl_id],
            )?;
        }
        new_pl_id
    };

    let mut final_track_ids = Vec::new();
    if mode == crate::types::ConflictStrategy::Merge && existing_pl_id.is_some() {
        let mut stmt = tx.prepare("SELECT id, trackId, databaseUuid, nextEntityId FROM PlaylistEntity WHERE listId = ?1 ORDER BY id ASC")?;
        let rows: Vec<(i64, i64, Option<String>, i64)> = stmt
            .query_map(rusqlite::params![playlist_id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                ))
            })?
            .flatten()
            .collect();
        let ordered = sort_linked_playlist_entities(&rows);
        let mut seen = HashSet::new();
        for (tid, _) in ordered {
            if seen.insert(tid) {
                final_track_ids.push(tid);
            }
        }
        for tid in target_track_ids {
            if seen.insert(tid) {
                final_track_ids.push(tid);
            }
        }
    } else {
        let mut seen = HashSet::new();
        for tid in target_track_ids {
            if seen.insert(tid) {
                final_track_ids.push(tid);
            }
        }
    }

    tx.execute(
        "DELETE FROM PlaylistEntity WHERE listId = ?1",
        rusqlite::params![playlist_id],
    )?;

    let mut inserted_eids = Vec::with_capacity(final_track_ids.len());
    for tid in final_track_ids {
        let mut ecols = vec!["listId", "trackId"];
        let mut evals: Vec<rusqlite::types::Value> = vec![playlist_id.into(), tid.into()];
        if pe_cols.contains("databaseUuid") {
            ecols.push("databaseUuid");
            evals.push(db_uuid.clone().into());
        }
        if pe_cols.contains("nextEntityId") {
            ecols.push("nextEntityId");
            evals.push(0i64.into());
        }
        if pe_cols.contains("membershipReference") {
            ecols.push("membershipReference");
            evals.push(0i64.into());
        }
        let ph: Vec<String> = (1..=ecols.len()).map(|i| format!("?{i}")).collect();
        let esql = format!(
            "INSERT INTO PlaylistEntity ({}) VALUES ({})",
            ecols.join(", "),
            ph.join(", ")
        );
        tx.execute(&esql, rusqlite::params_from_iter(evals))?;
        inserted_eids.push(tx.last_insert_rowid());
    }

    if pe_cols.contains("nextEntityId") && inserted_eids.len() > 1 {
        for idx in 0..inserted_eids.len() - 1 {
            tx.execute(
                "UPDATE PlaylistEntity SET nextEntityId = ?1 WHERE id = ?2",
                rusqlite::params![inserted_eids[idx + 1], inserted_eids[idx]],
            )?;
        }
    }

    tx.commit()?;
    Ok(final_title)
    })
}

#[cfg(test)]
mod studio_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_engine_mdb_upsert_and_parse_roundtrip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_eng_studio_{nanos}"));
        let db_path = dir.join("Engine Library/Database2/m.db");

        let written_name = upsert_engine_playlist_mdb(
            &db_path,
            "Warmup",
            crate::types::ConflictStrategy::Update,
            &[
                EngineTrackInsertInput {
                    usb_path: "Engine Library/Music/Deep.mp3".into(),
                    title: "Deep".into(),
                    artist: "Dixon".into(),
                    album: Some("Innervisions".into()),
                    genre: Some("Deep House".into()),
                    bpm: Some(122.0),
                    musical_key: Some("6A".into()),
                    duration_sec: Some(360.0),
                    bitrate_kbps: Some(320),
                    file_size: Some(14_000_000),
                    year: Some(2023),
                    comment: None,
                    sample_rate: Some(44100),
                    cue_points: vec![StudioCuePoint {
                        slot: 0,
                        position_sec: 16.0,
                        name: "Intro".into(),
                        color: "#e8590c".into(),
                    }],
                    beat_grid: vec![BeatGridMarker {
                        position_sec: 0.125,
                        bpm: 122.0,
                        beat_number: 1,
                    }],
                    ..Default::default()
                },
                EngineTrackInsertInput {
                    usb_path: "Engine Library/Music/Peak.flac".into(),
                    title: "Peak".into(),
                    artist: "Âme".into(),
                    album: None,
                    genre: Some("Melodic House".into()),
                    bpm: Some(124.5),
                    musical_key: Some("7A".into()),
                    duration_sec: Some(410.0),
                    bitrate_kbps: Some(1024),
                    file_size: Some(45_000_000),
                    year: None,
                    comment: None,
                    sample_rate: Some(44100),
                    ..Default::default()
                },
            ],
            "Engine Library/Database2",
        )
        .expect("upsert failed");
        assert_eq!(written_name, "Warmup");

        let parsed =
            parse_engine_mdb(&db_path, "Engine Library/Database2", None).expect("parse failed");
        assert_eq!(parsed.tracks.len(), 2);
        assert_eq!(parsed.tracks[0].usb_path, "Engine Library/Music/Deep.mp3");
        assert_eq!(parsed.tracks[0].musical_key.as_deref(), Some("6A"));
        assert_eq!(parsed.tracks[0].cue_points.len(), 1);
        assert_eq!(parsed.tracks[0].cue_points[0].name, "Intro");
        assert!((parsed.tracks[0].cue_points[0].position_sec - 16.0).abs() < 0.01);
        assert_eq!(parsed.tracks[0].cue_points[0].color, "#e8590c");
        assert!(!parsed.tracks[0].beat_grid.is_empty());
        assert!((parsed.tracks[0].beat_grid[0].position_sec - 0.125).abs() < 0.01);
        assert!((parsed.tracks[0].beat_grid[0].bpm - 122.0).abs() < 0.05);
        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.playlists[0].title, "Warmup");
        assert_eq!(parsed.playlists[0].track_ids.len(), 2);

        upsert_engine_playlist_mdb(
            &db_path,
            "Warmup",
            crate::types::ConflictStrategy::Merge,
            &[EngineTrackInsertInput {
                usb_path: "Engine Library/Music/Closing.wav".into(),
                title: "Closing".into(),
                artist: "Solomun".into(),
                album: None,
                genre: None,
                bpm: Some(125.0),
                musical_key: Some("8B".into()),
                duration_sec: Some(390.0),
                bitrate_kbps: Some(1411),
                file_size: Some(65_000_000),
                year: None,
                comment: None,
                sample_rate: Some(44100),
                ..Default::default()
            }],
            "Engine Library/Database2",
        )
        .expect("merge failed");

        let parsed2 = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
        assert_eq!(parsed2.tracks.len(), 3);
        assert_eq!(parsed2.playlists[0].track_ids.len(), 3);

        // Regression: inserting a second playlist must link nextListId without UNIQUE constraint failure
        let second_name = upsert_engine_playlist_mdb(
            &db_path,
            "Peak Time",
            crate::types::ConflictStrategy::Update,
            &[EngineTrackInsertInput {
                usb_path: "Engine Library/Music/Closing.wav".into(),
                title: "Closing Edited".into(),
                artist: "Solomun".into(),
                album: None,
                genre: None,
                bpm: Some(126.0),
                musical_key: Some("9B".into()),
                duration_sec: Some(390.0),
                bitrate_kbps: Some(1411),
                file_size: Some(65_000_000),
                year: None,
                comment: None,
                sample_rate: Some(44100),
                ..Default::default()
            }],
            "Engine Library/Database2",
        )
        .expect("second playlist insert failed");
        assert_eq!(second_name, "Peak Time");

        let parsed3 = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
        assert_eq!(parsed3.playlists.len(), 2);
        assert_eq!(parsed3.tracks.len(), 3);
        let closing = parsed3.tracks.iter().find(|t| t.usb_path.ends_with("Closing.wav")).unwrap();
        assert_eq!(closing.title, "Closing Edited");
        assert_eq!(closing.musical_key.as_deref(), Some("9B"));
        assert_eq!(closing.raw_path, "Music/Closing.wav");
        assert!(closing.origin_track_id.is_some());

        // Verify Engine OS 3.0.2 schema invariants: user_version, PlaylistPath, PerformanceData, and no Track.quickCues mutation
        {
            let check_conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let uv: i64 = check_conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            assert_eq!(uv, ENGINE_3_0_2_USER_VERSION);
            assert!(!table_columns(&check_conn, "Track").contains("quickCues"));
            let perf_cues_count: i64 = check_conn
                .query_row("SELECT COUNT(*) FROM PerformanceData WHERE quickCues IS NOT NULL", [], |r| r.get(0))
                .unwrap();
            assert_eq!(perf_cues_count, 1);
            let mut pl_stmt = check_conn.prepare("SELECT path FROM PlaylistPath ORDER BY position DESC").unwrap();
            let paths: Vec<String> = pl_stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect();
            assert_eq!(paths, vec!["Warmup;", "Peak Time;"]);
            let null_edit_count: i64 = check_conn
                .query_row("SELECT COUNT(*) FROM Playlist WHERE lastEditTime IS NULL", [], |r| r.get(0))
                .unwrap();
            assert_eq!(null_edit_count, 0);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_engine_mdb_recovers_partial_schema_and_readonly_file() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_eng_partial_{nanos}"));
        let db_dir = dir.join("Engine Library/Database2");
        std::fs::create_dir_all(&db_dir).unwrap();
        let db_path = db_dir.join("m.db");

        // Simulate partial m.db interrupted after creating only Information (like failed FAT32 write)
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE Information (id INTEGER PRIMARY KEY AUTOINCREMENT, uuid TEXT, schemaVersionMajor INTEGER, schemaVersionMinor INTEGER, schemaVersionPatch INTEGER, currentPlayedIndiciator INTEGER, lastEditTimeStamp TEXT);",
            )
            .unwrap();
        }
        // Mark read-only permission on the file itself to verify clear_readonly_if_needed
        let mut perms = std::fs::metadata(&db_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&db_path, perms).unwrap();

        let written = upsert_engine_playlist_mdb(
            &db_path,
            "Recovered",
            crate::types::ConflictStrategy::Update,
            &[EngineTrackInsertInput {
                usb_path: "HOUSE/Recovered Track.mp3".into(),
                title: "Recovered Track".into(),
                artist: "Fisher".into(),
                album: None,
                genre: None,
                bpm: Some(126.0),
                musical_key: Some("12A".into()),
                duration_sec: Some(200.0),
                bitrate_kbps: Some(320),
                file_size: Some(4_000_000),
                year: None,
                comment: None,
                sample_rate: Some(44100),
                ..Default::default()
            }],
            "Engine Library/Database2",
        )
        .expect("must recover partial schema & readonly db");
        assert_eq!(written, "Recovered");

        let parsed = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.tracks.len(), 1);
        assert_eq!(parsed.tracks[0].usb_path, "HOUSE/Recovered Track.mp3");
        assert_eq!(parsed.tracks[0].raw_path, "../HOUSE/Recovered Track.mp3");
        assert_eq!(parsed.schema_major, 3);
        assert!(!sqlite_sidecar_path(&db_path, "-wal").exists());
        assert!(!sqlite_sidecar_path(&db_path, "-shm").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_engine_mdb_clear_cues_when_empty_overwrites_quick_cues() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_eng_clear_cues_{nanos}"));
        let db_path = dir.join("Engine Library/Database2/m.db");

        upsert_engine_playlist_mdb(
            &db_path,
            "EnergyTest",
            crate::types::ConflictStrategy::Update,
            &[EngineTrackInsertInput {
                usb_path: "Music/Track.mp3".into(),
                title: "Track".into(),
                artist: "DJ".into(),
                sample_rate: Some(44100),
                cue_points: vec![
                    StudioCuePoint {
                        slot: 0,
                        position_sec: 12.0,
                        name: "Energy 6".into(),
                        color: "#e8590c".into(),
                    },
                    StudioCuePoint {
                        slot: 1,
                        position_sec: 44.0,
                        name: "Drop".into(),
                        color: "#0b7285".into(),
                    },
                ],
                ..Default::default()
            }],
            "Engine Library/Database2",
        )
        .unwrap();

        let initial = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
        assert_eq!(initial.tracks[0].cue_points.len(), 2);

        upsert_engine_playlist_mdb(
            &db_path,
            "EnergyTest",
            crate::types::ConflictStrategy::Update,
            &[EngineTrackInsertInput {
                usb_path: "Music/Track.mp3".into(),
                title: "Track".into(),
                artist: "DJ".into(),
                sample_rate: Some(44100),
                cue_points: Vec::new(),
                clear_cues_when_empty: true,
                ..Default::default()
            }],
            "Engine Library/Database2",
        )
        .unwrap();

        let cleared = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
        assert!(
            cleared.tracks[0].cue_points.is_empty(),
            "Expected empty cues after clear_cues_when_empty=true, found {:?}",
            cleared.tracks[0].cue_points
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_dj_flow() {
        let dir = std::env::temp_dir().join(format!("test_engine_flow_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let db_dir = dir.join("Engine Library").join("Database2");
        std::fs::create_dir_all(&db_dir).unwrap();
        let db_file = db_dir.join("m.db");

        // Crear archivos de audio falsos
        let music_dir = dir.join("Music");
        std::fs::create_dir_all(&music_dir).unwrap();
        let file_winner = music_dir.join("Song_Winner.flac");
        let file_discard = music_dir.join("Song_Discarded.mp3");
        std::fs::write(&file_winner, b"flac data").unwrap();
        // file_discard NO lo escribimos para simular que no existe en disco

        // Crear base de datos y esquema
        let conn = Connection::open(&db_file).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE Track (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL,
                filename TEXT,
                title TEXT,
                artist TEXT
            );
            CREATE TABLE Playlist (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL
            );
            CREATE TABLE PlaylistEntity (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                listId INTEGER NOT NULL,
                trackId INTEGER NOT NULL,
                databaseUuid TEXT,
                nextEntityId INTEGER,
                membershipReference INTEGER
            );
            CREATE TABLE PerformanceData (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trackId INTEGER NOT NULL
            );
            CREATE TABLE PreparelistEntity (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trackId INTEGER NOT NULL
            );
            ",
        )
        .unwrap();

        // Insertar Playlist
        conn.execute("INSERT INTO Playlist (id, title) VALUES (1, 'House')", []).unwrap();

        // Insertar Pista 1 (Ganadora, existe en disco)
        let rel_winner = format!("../Music/Song_Winner.flac");
        conn.execute(
            "INSERT INTO Track (id, path, filename, title, artist) VALUES (1, ?1, 'Song_Winner.flac', 'House Track', 'DJ Test')",
            [&rel_winner],
        ).unwrap();

        // Insertar Pista 2 (Descartada/huérfana, no existe en disco)
        let rel_discard = format!("../Music/Song_Discarded.mp3");
        conn.execute(
            "INSERT INTO Track (id, path, filename, title, artist) VALUES (2, ?1, 'Song_Discarded.mp3', 'House Track', 'DJ Test')",
            [&rel_discard],
        ).unwrap();

        // La pista 2 está en la playlist 'House'
        conn.execute(
            "INSERT INTO PlaylistEntity (id, listId, trackId, nextEntityId) VALUES (10, 1, 2, 0)",
            [],
        ).unwrap();

        // Insertar PerformanceData (Hot cues) para pista 2
        conn.execute("INSERT INTO PerformanceData (trackId) VALUES (2)", []).unwrap();

        let engine_db = EngineDjDatabase::find_in_root(&dir).expect("Debe encontrar la base de datos");

        // Comprobar que también la encuentra desde una subcarpeta
        let subfolder = dir.join("Music").join("Deep_House");
        std::fs::create_dir_all(&subfolder).unwrap();
        let engine_sub = EngineDjDatabase::find_in_root(&subfolder).expect("Debe encontrar la base de datos desde subcarpeta");
        assert_eq!(engine_sub.db_path, engine_db.db_path);

        // 1. Escanear pistas rojas/huérfanas
        let missing = engine_db.scan_missing_tracks().unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, 2);
        assert_eq!(missing[0].in_playlists, vec!["House"]);

        // 2. Re-vincular y purgar duplicados
        drop(conn);
        let pairs = vec![(file_winner.clone(), file_discard.clone())];
        let cleanup_res = engine_db.relink_and_purge_duplicates(&pairs).unwrap();
        assert_eq!(cleanup_res.purged_count, 1);
        assert_eq!(cleanup_res.relinked_playlists_count, 1);
        assert!(cleanup_res.backup_path.is_some());

        // Comprobar que en PlaylistEntity ahora el trackId es 1 (la ganadora)
        let conn = Connection::open(&db_file).unwrap();
        let new_track_id: i64 = conn
            .query_row("SELECT trackId FROM PlaylistEntity WHERE id = 10", [], |row| row.get(0))
            .unwrap();
        assert_eq!(new_track_id, 1);

        // Comprobar que la pista 2 fue eliminada de Track y PerformanceData
        let count_track2: i64 = conn
            .query_row("SELECT count(*) FROM Track WHERE id = 2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count_track2, 0);

        let count_perf2: i64 = conn
            .query_row("SELECT count(*) FROM PerformanceData WHERE trackId = 2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count_perf2, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_relink_handles_same_filename_in_different_folders_and_unimported_winner() {
        let dir = std::env::temp_dir().join("dedupp_test_engine_relink_edge_cases");
        let _ = std::fs::remove_dir_all(&dir);
        let db2 = dir.join("Engine Library").join("Database2");
        let folder_a = dir.join("FolderA");
        let folder_b = dir.join("FolderB");
        let folder_c = dir.join("FolderC");
        std::fs::create_dir_all(&db2).unwrap();
        std::fs::create_dir_all(&folder_a).unwrap();
        std::fs::create_dir_all(&folder_b).unwrap();
        std::fs::create_dir_all(&folder_c).unwrap();

        // Caso 1: mismo filename ("SameName.mp3") en dos carpetas distintas, donde la descartada ya fue movida de disco
        let keep_same = folder_a.join("SameName.mp3");
        let disc_same = folder_b.join("SameName.mp3");
        std::fs::write(&keep_same, b"winner same name bytes").unwrap();

        // Caso 2: la pista descartada estaba en m.db y en una playlist, pero la ganadora (.flac) aún no existía en m.db
        let keep_unimported = folder_c.join("UnimportedWinner.flac");
        let disc_in_db = folder_b.join("OldCopy.mp3");
        let disc_in_db_extra = folder_a.join("ExtraOldCopy.mp3");
        std::fs::write(&keep_unimported, b"unimported flac winner bytes").unwrap();

        let db_file = db2.join("m.db");
        let conn = Connection::open(&db_file).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE Information (uuid TEXT);
            INSERT INTO Information (uuid) VALUES ('db-uuid-1');
            CREATE TABLE Track (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL,
                filename TEXT,
                fileType TEXT,
                fileBytes INTEGER,
                isAvailable BOOLEAN
            );
            CREATE TABLE Playlist (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL
            );
            CREATE TABLE PlaylistEntity (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                listId INTEGER NOT NULL,
                trackId INTEGER NOT NULL,
                databaseUuid TEXT,
                nextEntityId INTEGER,
                membershipReference INTEGER,
                CONSTRAINT C_NAME_UNIQUE_FOR_LIST UNIQUE (listId, databaseUuid, trackId)
            );
            CREATE TABLE PerformanceData (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trackId INTEGER NOT NULL
            );
            CREATE TABLE PreparelistEntity (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trackId INTEGER NOT NULL
            );
            CREATE TABLE OfflineStreamingMetadata (
                trackId INTEGER PRIMARY KEY,
                FOREIGN KEY (trackId) REFERENCES Track (id)
            );
            INSERT INTO Playlist (id, title) VALUES (1, 'Club Set');
            INSERT INTO Track (id, path, filename, fileType, fileBytes, isAvailable) VALUES
                (10, '../FolderA/SameName.mp3', 'SameName.mp3', 'mp3', 100, 1),
                (11, '../FolderB/SameName.mp3', 'SameName.mp3', 'mp3', 90, 1),
                (12, '../FolderB/OldCopy.mp3', 'OldCopy.mp3', 'mp3', 80, 1),
                (13, '../FolderA/ExtraOldCopy.mp3', 'ExtraOldCopy.mp3', 'mp3', 70, 1);
            INSERT INTO PlaylistEntity (id, listId, trackId, databaseUuid, nextEntityId) VALUES
                (100, 1, 11, 'db-uuid-1', 101),
                (101, 1, 12, 'db-uuid-1', 0);
            INSERT INTO PerformanceData (trackId) VALUES (11), (12), (13);
            INSERT INTO OfflineStreamingMetadata (trackId) VALUES (11), (13);
            ",
        )
        .unwrap();
        drop(conn);

        let engine_db = EngineDjDatabase::find_in_root(&dir).unwrap();
        let pairs = vec![
            (keep_same.clone(), disc_same.clone()),
            (keep_unimported.clone(), disc_in_db.clone()),
            (keep_unimported.clone(), disc_in_db_extra.clone()),
        ];

        let res = engine_db.relink_and_purge_duplicates(&pairs).unwrap();
        assert_eq!(res.purged_count, 3);
        assert_eq!(res.relinked_playlists_count, 2);

        let conn = Connection::open(&db_file).unwrap();
        // Caso 1: la entrada 100 ahora apunta al Track 10 (FolderA/SameName.mp3) y Track 11 fue purgado
        let ent100_track: i64 = conn
            .query_row("SELECT trackId FROM PlaylistEntity WHERE id = 100", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ent100_track, 10);
        let t11_count: i64 = conn
            .query_row("SELECT count(*) FROM Track WHERE id = 11", [], |r| r.get(0))
            .unwrap();
        assert_eq!(t11_count, 0);

        // Caso 2: Track 12 se re-apuntó in-place a ../FolderC/UnimportedWinner.flac manteniendo PlaylistEntity 101 y PerformanceData,
        // y Track 13 fue purgado sin fallo de FK en OfflineStreamingMetadata
        let (t12_path, t12_fname, t12_type): (String, String, String) = conn
            .query_row(
                "SELECT path, filename, fileType FROM Track WHERE id = 12",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(t12_path, "../FolderC/UnimportedWinner.flac");
        assert_eq!(t12_fname, "UnimportedWinner.flac");
        assert_eq!(t12_type, "flac");

        let t13_count: i64 = conn
            .query_row("SELECT count(*) FROM Track WHERE id = 13", [], |r| r.get(0))
            .unwrap();
        assert_eq!(t13_count, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_decode_engine_beat_data_prefers_adjusted_and_handles_preroll() {
        let sr = 44_100.0f64;
        let spb = sr * 60.0 / 125.0;
        let mut raw = Vec::new();
        raw.extend_from_slice(&sr.to_be_bytes());
        raw.extend_from_slice(&(sr * 180.0).to_be_bytes());
        raw.push(1u8);
        // default grid: 2 markers starting at 0.0 s (beat 0)
        raw.extend_from_slice(&2u64.to_be_bytes());
        raw.extend_from_slice(&0.0f64.to_le_bytes());
        raw.extend_from_slice(&0i64.to_le_bytes());
        raw.extend_from_slice(&200i32.to_le_bytes());
        raw.extend_from_slice(&0i32.to_le_bytes());
        raw.extend_from_slice(&(200.0 * spb).to_le_bytes());
        raw.extend_from_slice(&200i64.to_le_bytes());
        raw.extend_from_slice(&0i32.to_le_bytes());
        raw.extend_from_slice(&1i32.to_le_bytes());
        // adjusted grid: shifted +0.080s with -4 count-in anchor (should win!)
        let offset = 0.080 * sr;
        raw.extend_from_slice(&2u64.to_be_bytes());
        raw.extend_from_slice(&(offset - 4.0 * spb).to_le_bytes());
        raw.extend_from_slice(&(-4i64).to_le_bytes());
        raw.extend_from_slice(&204i32.to_le_bytes());
        raw.extend_from_slice(&0i32.to_le_bytes());
        raw.extend_from_slice(&(offset + 200.0 * spb).to_le_bytes());
        raw.extend_from_slice(&200i64.to_le_bytes());
        raw.extend_from_slice(&0i32.to_le_bytes());
        raw.extend_from_slice(&1i32.to_le_bytes());

        let blob = q_compress(&raw);
        let grid = decode_engine_beat_data(&blob, 44_100, None);
        assert_eq!(grid.len(), 2);
        assert!((grid[0].position_sec - 0.080).abs() < 0.001);
        assert!((grid[0].bpm - 125.0).abs() < 0.02);
        assert_eq!(grid[0].beat_number, 1);
    }
}
