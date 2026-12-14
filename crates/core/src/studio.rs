//! Unified USB DJ Library Studio:
//! Multi-format USB scanner, playlist importer, conflict analyzer, and single-copy
//! atomic exporter across Rekordbox (PDB + XML + USBANLZ), Engine DJ, Serato,
//! Traktor Pro, M3U8, and VirtualDJ.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const STUDIO_CANCELLED_ERR: &str = "Operación cancelada por el usuario.";

#[inline]
fn check_cancelled(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        Err(STUDIO_CANCELLED_ERR.to_string())
    } else {
        Ok(())
    }
}

use chrono::Local;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::audio::{
    read_extended_audio_tags, write_serato_metadata_to_audio, ExtendedAudioTags,
};
use dj_libraries::engine_dj::{
    is_engine_dj_running, parse_engine_mdb, upsert_engine_playlist_mdb, EngineTrackInsertInput,
};
use dj_libraries::is_rekordbox_running;
use dj_libraries::m3u8::{
    build_m3u8, build_virtualdj_database_xml, parse_m3u8, parse_m3u8_raw_paths,
    parse_virtualdj_database_xml, M3u8Track, VirtualDjTrack,
};
use dj_libraries::rekordbox_anlz::{
    build_rekordbox_anlz_dat_with_cues_and_grid, build_rekordbox_anlz_ext_with_cues,
    compute_rekordbox_anlz_dir, parse_rekordbox_anlz_beatgrid, parse_rekordbox_anlz_cues,
};
use dj_libraries::rekordbox_pdb_codec::{
    build_rekordbox_pdb, parse_rekordbox_pdb, RekordboxBuildTrack,
};
use dj_libraries::rekordbox_xml::{
    build_rekordbox_xml, location_to_fs_path, parse_rekordbox_xml, RekordboxXmlBuildTrack,
};
use dj_libraries::serato::{
    build_serato_crate, build_serato_database_v2, parse_serato_crate, parse_serato_database_v2,
    SeratoBuildTrack,
};
use dj_libraries::traktor::{build_traktor_nml, parse_traktor_nml, TraktorBuildTrack};
use dj_libraries::types::{
    filter_cues_by_mode, AudioSourceKind, BeatGridMarker, CodecStat, ConflictStrategy, DjSoftwareId,
    FormatConflictReport, PlaylistDiffSummary, StudioCuePoint, StudioExportProgress,
    StudioExportResult, StudioPlaylist, StudioTrack, StudioTrackRef, TransferCuesMode,
    UsbFolderStat, UsbStudioSummary, UsbTransferAnalysis, UsbTransferPlaylistInput,
    UsbTransferResult,
};
use dj_libraries::utils::{
    build_track_match_key, ensure_usb_relative_path, generate_uuid_v4, get_basename, get_extension,
    is_audio_filename, normalize_rekordbox_diacritics, parse_artist_title_from_filename,
    sanitize_filename, sanitize_filename_with_options, sanitize_folder_segment_with_options,
    tracks_are_equivalent,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedPlaylistResult {
    pub suggested_title: String,
    pub tracks: Vec<StudioTrack>,
}

const IGNORED_TOP_DIRS: &[&str] = &[
    ".trashes",
    ".spotlight-v100",
    ".fseventsd",
    "__macosx",
    "system volume information",
    "$recycle.bin",
    "_dj_usb_sync_backup",
    "_dedupp_quarantine",
];

fn should_skip_walk_path(rel_lower: &str) -> bool {
    let mut parts = rel_lower.split('/');
    let first = parts.next().unwrap_or("");
    if IGNORED_TOP_DIRS.contains(&first) || first.starts_with('.') {
        return true;
    }
    if rel_lower
        .rsplit('/')
        .next()
        .is_some_and(|base| base.starts_with("._") || base == ".ds_store")
    {
        return true;
    }
    if rel_lower.split('/').any(|seg| IGNORED_TOP_DIRS.contains(&seg)) {
        return true;
    }
    rel_lower.starts_with("pioneer/usbanlz/")
        || rel_lower == "pioneer/usbanlz"
        || rel_lower.starts_with("pioneer/artwork/")
        || rel_lower == "pioneer/artwork"
        || rel_lower.starts_with("pioneer/rekordbox/")
        || rel_lower == "pioneer/rekordbox"
        || rel_lower.starts_with("_serato_/subcrates")
        || rel_lower.starts_with("_serato_/backup")
        || rel_lower.starts_with("engine library/database2")
}

#[derive(Clone)]
struct DiskAudioFile {
    usb_rel_path: String,
    abs_path: PathBuf,
    file_size: u64,
}

fn find_first_existing<'a>(root: &Path, candidates: &[&'a str]) -> Option<(&'a str, PathBuf)> {
    for rel in candidates {
        let p = root.join(rel);
        if p.is_file() {
            return Some((*rel, p));
        }
    }
    None
}

fn format_short_id(f: DjSoftwareId) -> &'static str {
    match f {
        DjSoftwareId::RekordboxPdb => "rekordbox-pdb",
        DjSoftwareId::RekordboxXml => "rekordbox-xml",
        DjSoftwareId::EngineDj => "enginedj",
        DjSoftwareId::Serato => "serato",
        DjSoftwareId::Traktor => "traktor",
        DjSoftwareId::M3u8 => "m3u8",
    }
}

fn add_format_unique(vec: &mut Vec<DjSoftwareId>, fmt: DjSoftwareId) {
    if !vec.contains(&fmt) {
        vec.push(fmt);
    }
}

fn merge_db_metadata(
    target: &mut StudioTrack,
    fmt: DjSoftwareId,
    title: &str,
    artist: &str,
    album: Option<&str>,
    genre: Option<&str>,
    bpm: Option<f64>,
    musical_key: Option<&str>,
    duration_sec: Option<f64>,
    bitrate_kbps: Option<u32>,
    sample_rate: Option<u32>,
    file_size: Option<u64>,
    year: Option<u16>,
    comment: Option<&str>,
) {
    add_format_unique(&mut target.present_in_formats, fmt);
    if !title.trim().is_empty()
        && (target.title.trim().is_empty() || target.title == target.filename)
    {
        target.title = title.trim().to_string();
    }
    if !artist.trim().is_empty()
        && artist.trim() != "Unknown Artist"
        && artist.trim() != "Desconocido"
        && (target.artist.trim().is_empty()
            || target.artist == "Unknown Artist"
            || target.artist == "Desconocido")
    {
        target.artist = artist.trim().to_string();
    }
    if target.album.is_empty() {
        if let Some(a) = album.filter(|s| !s.trim().is_empty()) {
            target.album = a.trim().to_string();
        }
    }
    if target.genre.is_empty() {
        if let Some(g) = genre.filter(|s| !s.trim().is_empty()) {
            target.genre = g.trim().to_string();
        }
    }
    if target.bpm <= 0.0 {
        if let Some(b) = bpm.filter(|v| *v > 0.0) {
            target.bpm = (b * 100.0).round() / 100.0;
        }
    }
    if target.musical_key.trim().is_empty() {
        if let Some(k) = musical_key.filter(|s| !s.trim().is_empty()) {
            target.musical_key = k.trim().to_string();
        }
    }
    if target.duration_sec == 0 {
        if let Some(d) = duration_sec.filter(|v| *v > 0.0) {
            target.duration_sec = d.round() as u32;
        }
    }
    if target.bitrate == 0 {
        if let Some(br) = bitrate_kbps.filter(|v| *v > 0) {
            target.bitrate = br;
        }
    }
    if target.sample_rate == 44100 || target.sample_rate == 0 {
        if let Some(sr) = sample_rate.filter(|v| *v > 0) {
            target.sample_rate = sr;
        }
    }
    if target.file_size == 0 {
        if let Some(sz) = file_size.filter(|v| *v > 0) {
            target.file_size = sz;
        }
    }
    if target.year == 0 {
        if let Some(yr) = year.filter(|v| *v > 0) {
            target.year = yr;
        }
    }
    if target.comment.is_empty() {
        if let Some(c) = comment.filter(|s| !s.trim().is_empty()) {
            target.comment = c.trim().to_string();
        }
    }
}

fn to_track_ref(
    title: &str,
    artist: &str,
    usb_rel_path: &str,
    duration_sec: u32,
    bpm: f64,
    musical_key: &str,
    file_size: Option<u64>,
) -> StudioTrackRef {
    let filename = get_basename(usb_rel_path);
    let clean_title = if title.trim().is_empty() {
        filename.clone()
    } else {
        title.trim().to_string()
    };
    let clean_artist = if artist.trim().is_empty() {
        "Unknown Artist".to_string()
    } else {
        artist.trim().to_string()
    };
    StudioTrackRef {
        match_key: build_track_match_key(
            &filename,
            file_size,
            Some(&clean_artist),
            Some(&clean_title),
        ),
        title: clean_title,
        artist: clean_artist,
        filename,
        usb_relative_path: ensure_usb_relative_path(usb_rel_path),
        duration_sec,
        bpm,
        musical_key: musical_key.trim().to_string(),
        file_size,
        cue_points: Vec::new(),
        beat_grid: Vec::new(),
    }
}

fn merge_cues_into_track(dst: &mut Vec<StudioCuePoint>, incoming: &[StudioCuePoint]) {
    if incoming.is_empty() {
        return;
    }
    let mut existing_slots: HashSet<u8> = dst.iter().map(|c| c.slot).collect();
    for cue in incoming {
        if cue.slot <= 7
            && cue.position_sec.is_finite()
            && cue.position_sec >= 0.0
            && existing_slots.insert(cue.slot)
        {
            dst.push(cue.clone());
        }
    }
    dst.sort_by_key(|c| c.slot);
}

fn attach_usb_track_cues(
    tracks_map: &mut HashMap<String, StudioTrack>,
    usb_rel: &str,
    cues: &[StudioCuePoint],
) {
    if cues.is_empty() {
        return;
    }
    let clean = ensure_usb_relative_path(usb_rel);
    if clean.is_empty() {
        return;
    }
    let k = clean.to_ascii_lowercase();
    if let Some(tr) = tracks_map.get_mut(&k) {
        merge_cues_into_track(&mut tr.cue_points, cues);
    }
}

fn attach_usb_track_beat_grid(
    tracks_map: &mut HashMap<String, StudioTrack>,
    usb_rel: &str,
    grid: &[BeatGridMarker],
) {
    if grid.is_empty() {
        return;
    }
    let clean = ensure_usb_relative_path(usb_rel);
    if clean.is_empty() {
        return;
    }
    let k = clean.to_ascii_lowercase();
    if let Some(tr) = tracks_map.get_mut(&k) {
        if tr.beat_grid.is_empty() {
            tr.beat_grid = grid.to_vec();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ensure_usb_track_entry(
    tracks_map: &mut HashMap<String, StudioTrack>,
    usb_root: &Path,
    usb_rel: &str,
    fmt: DjSoftwareId,
    title: &str,
    artist: &str,
    album: Option<&str>,
    genre: Option<&str>,
    bpm: Option<f64>,
    musical_key: Option<&str>,
    duration_sec: Option<f64>,
    bitrate_kbps: Option<u32>,
    sample_rate: Option<u32>,
    file_size: Option<u64>,
    year: Option<u16>,
    comment: Option<&str>,
) {
    let clean = ensure_usb_relative_path(usb_rel);
    if clean.is_empty() {
        return;
    }
    let k = clean.to_ascii_lowercase();
    if let Some(existing) = tracks_map.get_mut(&k) {
        merge_db_metadata(
            existing,
            fmt,
            title,
            artist,
            album,
            genre,
            bpm,
            musical_key,
            duration_sec,
            bitrate_kbps,
            sample_rate,
            file_size,
            year,
            comment,
        );
    } else {
        let filename = get_basename(&clean);
        let fallback = parse_artist_title_from_filename(&filename);
        let mut st = StudioTrack {
            id: format!("usb:{k}"),
            filename,
            local_path: {
                let abs = usb_root.join(&clean);
                if abs.is_file() {
                    Some(abs.display().to_string())
                } else {
                    None
                }
            },
            usb_relative_path: Some(clean),
            file_size: file_size.unwrap_or(0),
            title: fallback.1,
            artist: fallback.0,
            album: String::new(),
            genre: String::new(),
            bpm: 0.0,
            musical_key: String::new(),
            duration_sec: 0,
            bitrate: 0,
            sample_rate: 44100,
            year: 0,
            comment: String::new(),
            rating: 0,
            artwork_data_url: None,
            cue_points: Vec::new(),
            beat_grid: Vec::new(),
            source_kind: AudioSourceKind::UsbFile,
            present_in_formats: Vec::new(),
        };
        merge_db_metadata(
            &mut st,
            fmt,
            title,
            artist,
            album,
            genre,
            bpm,
            musical_key,
            duration_sec,
            bitrate_kbps,
            sample_rate,
            file_size,
            year,
            comment,
        );
        tracks_map.insert(k, st);
    }
}

/// Scans a USB drive or DJ root directory, reading all 6 DJ library formats + raw audio files.
pub fn scan_usb_studio(usb_root: &Path) -> Result<UsbStudioSummary, String> {
    scan_usb_studio_with_progress(usb_root, None, |_| {})
}

/// Scans a USB drive or DJ root directory with live progress events and cooperative cancellation.
pub fn scan_usb_studio_with_progress<F>(
    usb_root: &Path,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<UsbStudioSummary, String>
where
    F: FnMut(StudioExportProgress),
{
    if !usb_root.exists() || !usb_root.is_dir() {
        return Err(format!("Ruta USB no válida: {}", usb_root.display()));
    }
    check_cancelled(cancel)?;

    let drive_label = usb_root
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| usb_root.display().to_string());

    on_progress(StudioExportProgress {
        phase: "scan".into(),
        current: 0,
        total: 0,
        message: format!("Explorando archivos en '{drive_label}'…"),
    });

    let mut total_files_scanned = 0usize;
    let mut disk_audio: Vec<DiskAudioFile> = Vec::new();
    let mut codec_counts: HashMap<String, usize> = HashMap::new();
    let mut m3u8_files: Vec<(String, PathBuf)> = Vec::new();
    let mut crate_files: Vec<(String, PathBuf)> = Vec::new();

    for entry in WalkDir::new(usb_root).into_iter().flatten() {
        check_cancelled(cancel)?;
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(usb_root) else {
            continue;
        };
        let rel_str = ensure_usb_relative_path(&rel.to_string_lossy());
        if rel_str.is_empty() {
            continue;
        }
        let rel_lower = rel_str.to_ascii_lowercase();

        // Collect standalone playlist files before filtering system dirs
        if rel_lower.ends_with(".m3u8") || rel_lower.ends_with(".m3u") {
            if !rel_lower.starts_with("_dj_usb_sync_backup/")
                && !rel_lower.starts_with(".trashes/")
            {
                m3u8_files.push((rel_str.clone(), entry.path().to_path_buf()));
            }
        }
        if rel_lower.starts_with("_serato_/subcrates/") && rel_lower.ends_with(".crate") {
            crate_files.push((rel_str.clone(), entry.path().to_path_buf()));
        }

        total_files_scanned += 1;
        if total_files_scanned.is_multiple_of(250) {
            on_progress(StudioExportProgress {
                phase: "scan".into(),
                current: 0,
                total: 0,
                message: format!(
                    "Explorando '{drive_label}': {total_files_scanned} archivos ({} audios)…",
                    disk_audio.len()
                ),
            });
        }
        if should_skip_walk_path(&rel_lower) {
            continue;
        }

        if is_audio_filename(&rel_str) {
            let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let ext_upper = get_extension(&rel_str).to_ascii_uppercase();
            *codec_counts.entry(ext_upper).or_insert(0) += 1;
            disk_audio.push(DiskAudioFile {
                usb_rel_path: rel_str,
                abs_path: entry.path().to_path_buf(),
                file_size,
            });
        }
    }

    let known_paths_lower: HashSet<String> = disk_audio
        .iter()
        .map(|a| a.usb_rel_path.to_ascii_lowercase())
        .collect();
    let audio_files_count = disk_audio.len();
    let total_audio_bytes: u64 = disk_audio.iter().map(|a| a.file_size).sum();

    let mut tracks_map: HashMap<String, StudioTrack> = HashMap::with_capacity(disk_audio.len());
    for file in &disk_audio {
        let filename = get_basename(&file.usb_rel_path);
        let (artist, title) = parse_artist_title_from_filename(&filename);
        let k = file.usb_rel_path.to_ascii_lowercase();
        tracks_map.insert(
            k.clone(),
            StudioTrack {
                id: format!("usb:{k}"),
                filename,
                local_path: Some(file.abs_path.display().to_string()),
                usb_relative_path: Some(file.usb_rel_path.clone()),
                file_size: file.file_size,
                title,
                artist,
                album: String::new(),
                genre: String::new(),
                bpm: 0.0,
                musical_key: String::new(),
                duration_sec: 0,
                bitrate: 0,
                sample_rate: 44100,
                year: 0,
                comment: String::new(),
                rating: 0,
                artwork_data_url: None,
                cue_points: Vec::new(),
                beat_grid: Vec::new(),
                source_kind: AudioSourceKind::UsbFile,
                present_in_formats: Vec::new(),
            },
        );
    }

    let mut detected_formats: Vec<DjSoftwareId> = Vec::new();
    let mut existing_playlists: Vec<StudioPlaylist> = Vec::new();

    check_cancelled(cancel)?;

    // 1. Engine DJ (m.db)
    if let Some((rel_db, db_path)) = find_first_existing(
        usb_root,
        &[
            "Engine Library/Database2/m.db",
            "Engine Library/m.db",
            "m.db",
        ],
    ) {
        on_progress(StudioExportProgress {
            phase: "scan".into(),
            current: 0,
            total: 0,
            message: format!("Leyendo Engine DJ ({rel_db}) en '{drive_label}'…"),
        });
        add_format_unique(&mut detected_formats, DjSoftwareId::EngineDj);
        let db_dir = Path::new(rel_db)
            .parent()
            .map(|p| ensure_usb_relative_path(&p.to_string_lossy()))
            .unwrap_or_default();
        if let Ok(parsed) = parse_engine_mdb(&db_path, &db_dir, Some(&known_paths_lower)) {
            let by_id: HashMap<i64, &_> = parsed.tracks.iter().map(|t| (t.id, t)).collect();
            for t in &parsed.tracks {
                ensure_usb_track_entry(&mut tracks_map, usb_root,
                    &t.usb_path,
                    DjSoftwareId::EngineDj,
                    &t.title,
                    &t.artist,
                    t.album.as_deref(),
                    t.genre.as_deref(),
                    t.bpm,
                    t.musical_key.as_deref(),
                    t.duration_sec,
                    t.bitrate_kbps,
                    None,
                    t.file_size,
                    t.year,
                    t.comment.as_deref(),
                );
                if !t.cue_points.is_empty() {
                    attach_usb_track_cues(&mut tracks_map, &t.usb_path, &t.cue_points);
                }
                if !t.beat_grid.is_empty() {
                    attach_usb_track_beat_grid(&mut tracks_map, &t.usb_path, &t.beat_grid);
                }
            }
            for pl in parsed.playlists {
                let mut refs = Vec::with_capacity(pl.track_ids.len());
                for tid in pl.track_ids {
                    if let Some(t) = by_id.get(&tid) {
                        refs.push(to_track_ref(
                            &t.title,
                            &t.artist,
                            &t.usb_path,
                            t.duration_sec.map(|d| d.round() as u32).unwrap_or(0),
                            t.bpm.unwrap_or(0.0),
                            t.musical_key.as_deref().unwrap_or(""),
                            t.file_size,
                        ));
                    }
                }
                existing_playlists.push(StudioPlaylist {
                    id: format!("{}:{}", format_short_id(DjSoftwareId::EngineDj), pl.id),
                    name: pl.title,
                    format: DjSoftwareId::EngineDj,
                    folder_path: if pl.folder_path.is_empty() {
                        None
                    } else {
                        Some(pl.folder_path)
                    },
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some(rel_db.to_string()),
                });
            }
        }
    }

    // 2. Rekordbox USB (export.pdb)
    if let Some((rel_pdb, pdb_path)) =
        find_first_existing(usb_root, &["PIONEER/rekordbox/export.pdb"])
    {
        add_format_unique(&mut detected_formats, DjSoftwareId::RekordboxPdb);
        if let Ok(bytes) = fs::read(&pdb_path) {
            if let Ok(parsed) = parse_rekordbox_pdb(&bytes) {
                let by_id: HashMap<u32, &_> = parsed.tracks.iter().map(|t| (t.id, t)).collect();
                for t in &parsed.tracks {
                    ensure_usb_track_entry(&mut tracks_map, usb_root,
                        &t.usb_path,
                        DjSoftwareId::RekordboxPdb,
                        &t.title,
                        &t.artist,
                        t.album.as_deref(),
                        t.genre.as_deref(),
                        t.bpm,
                        t.musical_key.as_deref(),
                        t.duration_sec,
                        t.bitrate_kbps,
                        t.sample_rate,
                        t.file_size,
                        t.year,
                        t.comment.as_deref(),
                    );
                    let anlz_dir = compute_rekordbox_anlz_dir(&t.usb_path);
                    let mut anlz_cues = Vec::new();
                    let mut anlz_grid = Vec::new();
                    let resolve_anlz_rel = |ap: &str, force_ext: Option<&str>| {
                        let clean = ap
                            .trim()
                            .replace('\\', "/")
                            .trim_start_matches('/')
                            .trim_start_matches(".PIONEER/")
                            .trim_start_matches("PIONEER/")
                            .to_string();
                        let rel = match force_ext {
                            Some(ext) => {
                                let base = clean.strip_suffix(".DAT").unwrap_or(&clean);
                                format!("{base}{ext}")
                            }
                            None => clean,
                        };
                        usb_root.join("PIONEER").join(rel)
                    };
                    let ext_cand = t
                        .analyze_path
                        .as_deref()
                        .map(|ap| resolve_anlz_rel(ap, Some(".EXT")))
                        .unwrap_or_else(|| usb_root.join(format!("{anlz_dir}/ANLZ0000.EXT")));
                    let dat_cand = t
                        .analyze_path
                        .as_deref()
                        .map(|ap| resolve_anlz_rel(ap, None))
                        .unwrap_or_else(|| usb_root.join(format!("{anlz_dir}/ANLZ0000.DAT")));
                    for cand in [&ext_cand, &dat_cand] {
                        if cand.is_file() {
                            if let Ok(raw) = fs::read(cand) {
                                if anlz_cues.is_empty() {
                                    let parsed_cues = parse_rekordbox_anlz_cues(&raw);
                                    if !parsed_cues.is_empty() {
                                        anlz_cues = parsed_cues;
                                    }
                                }
                                if anlz_grid.is_empty() {
                                    let parsed_grid = parse_rekordbox_anlz_beatgrid(&raw);
                                    if !parsed_grid.is_empty() {
                                        anlz_grid = parsed_grid;
                                    }
                                }
                                if !anlz_cues.is_empty() && !anlz_grid.is_empty() {
                                    break;
                                }
                            }
                        }
                    }
                    if !anlz_cues.is_empty() {
                        attach_usb_track_cues(&mut tracks_map, &t.usb_path, &anlz_cues);
                    }
                    if !anlz_grid.is_empty() {
                        attach_usb_track_beat_grid(&mut tracks_map, &t.usb_path, &anlz_grid);
                    }
                }
                for pl in parsed.playlists {
                    let mut refs = Vec::with_capacity(pl.track_ids.len());
                    for tid in pl.track_ids {
                        if let Some(t) = by_id.get(&tid) {
                            refs.push(to_track_ref(
                                &t.title,
                                &t.artist,
                                &t.usb_path,
                                t.duration_sec.map(|d| d.round() as u32).unwrap_or(0),
                                t.bpm.unwrap_or(0.0),
                                t.musical_key.as_deref().unwrap_or(""),
                                t.file_size,
                            ));
                        }
                    }
                    existing_playlists.push(StudioPlaylist {
                        id: format!("{}:{}", format_short_id(DjSoftwareId::RekordboxPdb), pl.id),
                        name: pl.name,
                        format: DjSoftwareId::RekordboxPdb,
                        folder_path: if pl.folder_path.is_empty() {
                            None
                        } else {
                            Some(pl.folder_path)
                        },
                        is_persisted: Some(true),
                        tracks: refs,
                        source_file_path: Some(rel_pdb.to_string()),
                    });
                }
            }
        }
    }

    // 3. Rekordbox XML
    if let Some((rel_xml, xml_path)) =
        find_first_existing(usb_root, &["rekordbox.xml", "PIONEER/rekordbox.xml"])
    {
        add_format_unique(&mut detected_formats, DjSoftwareId::RekordboxXml);
        if let Ok(content) = fs::read_to_string(&xml_path) {
            let parsed = parse_rekordbox_xml(&content);
            let by_id: HashMap<&str, &_> = parsed
                .tracks
                .iter()
                .map(|t| (t.track_id.as_str(), t))
                .collect();
            for t in &parsed.tracks {
                ensure_usb_track_entry(&mut tracks_map, usb_root,
                    &t.usb_path,
                    DjSoftwareId::RekordboxXml,
                    &t.title,
                    &t.artist,
                    t.album.as_deref(),
                    t.genre.as_deref(),
                    t.bpm,
                    t.musical_key.as_deref(),
                    t.duration_sec,
                    t.bitrate_kbps,
                    t.sample_rate,
                    t.file_size,
                    t.year,
                    t.comment.as_deref(),
                );
                if !t.cue_points.is_empty() {
                    attach_usb_track_cues(&mut tracks_map, &t.usb_path, &t.cue_points);
                }
                if !t.beat_grid.is_empty() {
                    attach_usb_track_beat_grid(&mut tracks_map, &t.usb_path, &t.beat_grid);
                }
            }
            for (idx, pl) in parsed.playlists.iter().enumerate() {
                let mut refs = Vec::new();
                for (pos, p) in pl.track_usb_paths.iter().enumerate() {
                    if let Some(tid) = pl.track_ids.get(pos) {
                        if let Some(t) = by_id.get(tid.as_str()) {
                            refs.push(to_track_ref(
                                &t.title,
                                &t.artist,
                                &t.usb_path,
                                t.duration_sec.map(|d| d.round() as u32).unwrap_or(0),
                                t.bpm.unwrap_or(0.0),
                                t.musical_key.as_deref().unwrap_or(""),
                                t.file_size,
                            ));
                            continue;
                        }
                    }
                    let (a, title) = parse_artist_title_from_filename(&get_basename(p));
                    refs.push(to_track_ref(&title, &a, p, 0, 0.0, "", None));
                }
                existing_playlists.push(StudioPlaylist {
                    id: format!("rekordbox-xml:{idx}:{}", pl.name),
                    name: pl.name.clone(),
                    format: DjSoftwareId::RekordboxXml,
                    folder_path: if pl.folder_path.is_empty() {
                        None
                    } else {
                        Some(pl.folder_path.clone())
                    },
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some(rel_xml.to_string()),
                });
            }
        }
    }

    // 4. Serato DJ
    let serato_db_path = usb_root.join("_Serato_/database V2");
    if serato_db_path.is_file() || !crate_files.is_empty() {
        add_format_unique(&mut detected_formats, DjSoftwareId::Serato);
        if let Ok(bytes) = fs::read(&serato_db_path) {
            let parsed_db = parse_serato_database_v2(&bytes);
            for t in &parsed_db.tracks {
                ensure_usb_track_entry(&mut tracks_map, usb_root,
                    &t.usb_path,
                    DjSoftwareId::Serato,
                    &t.title,
                    &t.artist,
                    t.album.as_deref(),
                    t.genre.as_deref(),
                    t.bpm,
                    t.musical_key.as_deref(),
                    t.duration_sec,
                    t.bitrate_kbps,
                    None,
                    t.file_size,
                    None,
                    None,
                );
            }
        }

        for (rel_crate, abs_crate) in &crate_files {
            if let Ok(paths) = parse_serato_crate(abs_crate) {
                let raw_name = abs_crate
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Crate".to_string());
                let name = raw_name.replace("%%", " / ");
                let mut refs = Vec::with_capacity(paths.len());
                for p in paths {
                    let clean = ensure_usb_relative_path(&p);
                    if let Some(st) = tracks_map.get(&clean.to_ascii_lowercase()) {
                        refs.push(to_track_ref(
                            &st.title,
                            &st.artist,
                            &clean,
                            st.duration_sec,
                            st.bpm,
                            &st.musical_key,
                            Some(st.file_size),
                        ));
                    } else {
                        let (a, t) = parse_artist_title_from_filename(&get_basename(&clean));
                        refs.push(to_track_ref(&t, &a, &clean, 0, 0.0, "", None));
                    }
                }
                existing_playlists.push(StudioPlaylist {
                    id: format!("serato:{name}"),
                    name,
                    format: DjSoftwareId::Serato,
                    folder_path: None,
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some(rel_crate.clone()),
                });
            }
        }
    }

    // 5. Traktor Pro (collection.nml)
    if let Some((rel_nml, nml_path)) = find_first_existing(
        usb_root,
        &[
            "Traktor/collection.nml",
            "collection.nml",
            "Native Instruments/collection.nml",
        ],
    ) {
        add_format_unique(&mut detected_formats, DjSoftwareId::Traktor);
        if let Ok(content) = fs::read_to_string(&nml_path) {
            let parsed = parse_traktor_nml(&content);
            let by_pk: HashMap<String, &_> = parsed
                .entries
                .iter()
                .map(|e| (e.primary_key.to_ascii_lowercase(), e))
                .collect();
            for e in &parsed.entries {
                ensure_usb_track_entry(&mut tracks_map, usb_root,
                    &e.usb_path,
                    DjSoftwareId::Traktor,
                    &e.title,
                    &e.artist,
                    e.album.as_deref(),
                    e.genre.as_deref(),
                    e.bpm,
                    e.musical_key.as_deref(),
                    e.duration_sec,
                    e.bitrate,
                    None,
                    None,
                    None,
                    e.comment.as_deref(),
                );
                if !e.cue_points.is_empty() {
                    attach_usb_track_cues(&mut tracks_map, &e.usb_path, &e.cue_points);
                }
            }
            for (idx, pl) in parsed.playlists.into_iter().enumerate() {
                let mut refs = Vec::new();
                for pk in pl.track_keys {
                    if let Some(e) = by_pk.get(&pk.to_ascii_lowercase()) {
                        refs.push(to_track_ref(
                            &e.title,
                            &e.artist,
                            &e.usb_path,
                            e.duration_sec.map(|d| d.round() as u32).unwrap_or(0),
                            e.bpm.unwrap_or(0.0),
                            e.musical_key.as_deref().unwrap_or(""),
                            None,
                        ));
                    } else {
                        let usb_p = dj_libraries::traktor::traktor_primary_key_to_usb_path(&pk);
                        let (a, t) = parse_artist_title_from_filename(&get_basename(&usb_p));
                        refs.push(to_track_ref(&t, &a, &usb_p, 0, 0.0, "", None));
                    }
                }
                existing_playlists.push(StudioPlaylist {
                    id: format!("traktor:{idx}:{}", pl.name),
                    name: pl.name,
                    format: DjSoftwareId::Traktor,
                    folder_path: None,
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some(rel_nml.to_string()),
                });
            }
        }
    }

    // 6. M3U8 + VirtualDJ XML
    let vdj_xml = usb_root.join("VirtualDJ/database.xml");
    if vdj_xml.is_file() || !m3u8_files.is_empty() {
        add_format_unique(&mut detected_formats, DjSoftwareId::M3u8);
        if let Ok(content) = fs::read_to_string(&vdj_xml) {
            let parsed = parse_virtualdj_database_xml(&content);
            for s in &parsed.songs {
                ensure_usb_track_entry(&mut tracks_map, usb_root,
                    &s.usb_path,
                    DjSoftwareId::M3u8,
                    &s.title,
                    &s.artist,
                    None,
                    s.genre.as_deref(),
                    s.bpm,
                    s.musical_key.as_deref(),
                    s.duration_sec,
                    None,
                    None,
                    s.file_size,
                    None,
                    None,
                );
                if !s.cue_points.is_empty() {
                    attach_usb_track_cues(&mut tracks_map, &s.usb_path, &s.cue_points);
                }
            }
            for (idx, pl) in parsed.playlists.into_iter().enumerate() {
                let refs = pl
                    .track_paths
                    .into_iter()
                    .map(|p| {
                        let (a, t) = parse_artist_title_from_filename(&get_basename(&p));
                        to_track_ref(&t, &a, &p, 0, 0.0, "", None)
                    })
                    .collect();
                existing_playlists.push(StudioPlaylist {
                    id: format!("vdj:{idx}:{}", pl.name),
                    name: pl.name,
                    format: DjSoftwareId::M3u8,
                    folder_path: Some("VirtualDJ".to_string()),
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some("VirtualDJ/database.xml".to_string()),
                });
            }
        }

        for (idx, (rel_m3u, abs_m3u)) in m3u8_files.into_iter().enumerate() {
            if let Ok(content) = fs::read_to_string(&abs_m3u) {
                let parsed = parse_m3u8(&content);
                let name = abs_m3u
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Playlist".to_string());
                let refs = parsed
                    .tracks
                    .into_iter()
                    .map(|t| {
                        ensure_usb_track_entry(&mut tracks_map, usb_root,
                            &t.path,
                            DjSoftwareId::M3u8,
                            &t.title,
                            &t.artist,
                            None,
                            None,
                            None,
                            None,
                            t.duration_sec,
                            None,
                            None,
                            None,
                            None,
                            None,
                        );
                        to_track_ref(
                            &t.title,
                            &t.artist,
                            &t.path,
                            t.duration_sec.map(|d| d.round() as u32).unwrap_or(0),
                            0.0,
                            "",
                            None,
                        )
                    })
                    .collect();
                existing_playlists.push(StudioPlaylist {
                    id: format!("m3u8:{idx}:{name}"),
                    name,
                    format: DjSoftwareId::M3u8,
                    folder_path: None,
                    is_persisted: Some(true),
                    tracks: refs,
                    source_file_path: Some(rel_m3u),
                });
            }
        }
    }

    check_cancelled(cancel)?;

    // Parallel lofty metadata enrichment only for tracks missing core DB metadata (avoids parsing 20k+ ID3 headers when Engine/Rekordbox already indexed them).
    let keys_to_enrich: Vec<(String, PathBuf)> = tracks_map
        .iter()
        .filter_map(|(k, t)| {
            let needs = t.duration_sec == 0 || t.bpm <= 0.0 || t.musical_key.is_empty();
            if needs {
                t.local_path
                    .as_ref()
                    .map(|lp| (k.clone(), PathBuf::from(lp)))
            } else {
                None
            }
        })
        .collect();

    let enrich_total = keys_to_enrich.len();
    let mut enriched: Vec<(String, crate::audio::ExtendedAudioTags)> =
        Vec::with_capacity(enrich_total);
    if enrich_total > 0 {
        for chunk in keys_to_enrich.chunks(160) {
            check_cancelled(cancel)?;
            on_progress(StudioExportProgress {
                phase: "scan".into(),
                current: 0,
                total: 0,
                message: format!(
                    "Leyendo etiquetas ID3/BPM en '{drive_label}': {}/{enrich_total} pistas…",
                    enriched.len()
                ),
            });
            let mut batch_res: Vec<(String, crate::audio::ExtendedAudioTags)> = chunk
                .par_iter()
                .map(|(k, p)| (k.clone(), read_extended_audio_tags(p, false)))
                .collect();
            enriched.append(&mut batch_res);
        }
    }

    for (k, tags) in enriched {
        if let Some(track) = tracks_map.get_mut(&k) {
            merge_extended_tags_into_track(track, &tags);
        }
    }

    // Propagate hydrated cues/grids/sizes back into scanned playlist track refs so selective transfers retain them.
    if !existing_playlists.is_empty() {
        let mut ref_cues_by_rel: HashMap<String, Vec<StudioCuePoint>> = HashMap::new();
        let mut ref_grids_by_rel: HashMap<String, Vec<BeatGridMarker>> = HashMap::new();
        for t in tracks_map.values() {
            if let Some(rel) = t.usb_relative_path.as_deref() {
                let key_rel = ensure_usb_relative_path(rel).to_ascii_lowercase();
                if !t.cue_points.is_empty() {
                    ref_cues_by_rel.insert(key_rel.clone(), t.cue_points.clone());
                }
                if !t.beat_grid.is_empty() {
                    ref_grids_by_rel.insert(key_rel, t.beat_grid.clone());
                }
            }
        }
        for pl in &mut existing_playlists {
            for r in &mut pl.tracks {
                let rel_key = ensure_usb_relative_path(&r.usb_relative_path).to_ascii_lowercase();
                if let Some(cues) = ref_cues_by_rel.get(&rel_key) {
                    r.cue_points = cues.clone();
                }
                if let Some(grid) = ref_grids_by_rel.get(&rel_key) {
                    r.beat_grid = grid.clone();
                }
            }
        }
    }

    // Folder telemetry breakdown
    let mut folder_map: HashMap<String, (usize, u64, Vec<DjSoftwareId>)> = HashMap::new();
    for track in tracks_map.values() {
        let folder = match track.usb_relative_path.as_deref() {
            Some(rel) if rel.contains('/') => rel.split('/').next().unwrap_or("Root").to_string(),
            _ => "(Root)".to_string(),
        };
        let entry = folder_map.entry(folder).or_insert((0, 0, Vec::new()));
        entry.0 += 1;
        entry.1 += track.file_size;
        for fmt in &track.present_in_formats {
            add_format_unique(&mut entry.2, *fmt);
        }
    }

    let mut folder_stats: Vec<UsbFolderStat> = folder_map
        .into_iter()
        .map(|(folder, (track_count, total_bytes, formats))| UsbFolderStat {
            folder,
            track_count,
            total_bytes,
            formats,
        })
        .collect();
    folder_stats.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes).then(a.folder.cmp(&b.folder)));

    let mut codec_stats: Vec<CodecStat> = codec_counts
        .into_iter()
        .map(|(ext, count)| CodecStat { ext, count })
        .collect();
    codec_stats.sort_by(|a, b| b.count.cmp(&a.count).then(a.ext.cmp(&b.ext)));

    let mut existing_tracks: Vec<StudioTrack> = tracks_map.into_values().collect();
    existing_tracks.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    Ok(UsbStudioSummary {
        drive_label,
        root_path: usb_root.display().to_string(),
        connected_at: Local::now().to_rfc3339(),
        detected_formats,
        existing_playlists,
        existing_tracks,
        total_files_scanned,
        audio_files_count,
        total_audio_bytes,
        folder_stats,
        codec_stats,
        engine_running: is_engine_dj_running(),
        rekordbox_running: is_rekordbox_running(),
    })
}

/// Inspects local audio file paths or directories selected/dropped by the user and returns full StudioTrack records.
pub fn collect_local_audio_tracks(raw_paths: &[String]) -> Vec<StudioTrack> {
    let mut files = Vec::new();
    for raw in raw_paths {
        let p = PathBuf::from(raw);
        if p.is_file() {
            if is_audio_filename(&p.to_string_lossy()) {
                files.push(p);
            }
        } else if p.is_dir() {
            for entry in WalkDir::new(&p).into_iter().flatten() {
                if entry.file_type().is_file() && is_audio_filename(&entry.path().to_string_lossy())
                {
                    files.push(entry.path().to_path_buf());
                }
            }
        }
    }
    inspect_local_audio_files(&files)
}

/// Inspects local audio file paths selected or dropped by the user and returns full StudioTrack records.
pub fn inspect_local_audio_files(paths: &[PathBuf]) -> Vec<StudioTrack> {
    let valid_paths: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.is_file() && is_audio_filename(&p.to_string_lossy()))
        .cloned()
        .collect();

    valid_paths
        .par_iter()
        .map(|p| {
            let filename = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "track.mp3".to_string());
            let (fallback_artist, fallback_title) = parse_artist_title_from_filename(&filename);
            let tags = read_extended_audio_tags(p, false);
            StudioTrack {
                id: format!("local:{}", generate_uuid_v4()),
                filename,
                local_path: Some(p.display().to_string()),
                usb_relative_path: None,
                file_size: tags.file_size,
                title: tags.title.unwrap_or(fallback_title),
                artist: tags.artist.unwrap_or(fallback_artist),
                album: tags.album.unwrap_or_default(),
                genre: tags.genre.unwrap_or_default(),
                bpm: tags.bpm.unwrap_or(0.0),
                musical_key: tags.musical_key.unwrap_or_default(),
                duration_sec: tags.duration_sec,
                bitrate: tags.bitrate_kbps,
                sample_rate: if tags.sample_rate_hz > 0 {
                    tags.sample_rate_hz
                } else {
                    44100
                },
                year: tags.year,
                comment: tags.comment.unwrap_or_default(),
                rating: 0,
                artwork_data_url: None,
                cue_points: tags.cue_points,
                beat_grid: tags.beat_grid,
                source_kind: AudioSourceKind::LocalFile,
                present_in_formats: Vec::new(),
            }
        })
        .collect()
}

/// Imports an external `.m3u8`/`.m3u`, Rekordbox `.xml`, Traktor `.nml`, or Serato `.crate` file.
pub fn import_playlist_file(
    playlist_path: &Path,
    usb_root: Option<&Path>,
) -> Result<ImportedPlaylistResult, String> {
    import_playlist_file_with_progress(playlist_path, usb_root, None, |_| {})
}

/// Imports an external playlist file with live track progress events and cooperative cancellation.
pub fn import_playlist_file_with_progress<F>(
    playlist_path: &Path,
    usb_root: Option<&Path>,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<ImportedPlaylistResult, String>
where
    F: FnMut(StudioExportProgress),
{
    if !playlist_path.is_file() {
        return Err(format!("Archivo no encontrado: {}", playlist_path.display()));
    }
    check_cancelled(cancel)?;
    let ext = playlist_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let stem = playlist_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported Playlist".to_string());
    let base_dir = playlist_path.parent().unwrap_or(playlist_path);

    on_progress(StudioExportProgress {
        phase: "import-parse".into(),
        current: 0,
        total: 0,
        message: format!("Leyendo archivo de playlist '{stem}.{ext}'…"),
    });

    struct RawImportItem {
        rel_path: String,
        title: String,
        artist: String,
        bpm: Option<f64>,
        key: Option<String>,
        dur: Option<u32>,
        cues: Vec<StudioCuePoint>,
        beat_grid: Vec<BeatGridMarker>,
    }

    let mut raw_items: Vec<RawImportItem> = Vec::new();
    let mut title_out = stem.replace("%%", " / ");

    match ext.as_str() {
        "m3u8" | "m3u" => {
            let txt = fs::read_to_string(playlist_path).map_err(|e| e.to_string())?;
            let parsed = parse_m3u8_raw_paths(&txt);
            for t in parsed.tracks {
                raw_items.push(RawImportItem {
                    rel_path: t.path,
                    title: t.title,
                    artist: t.artist,
                    bpm: None,
                    key: None,
                    dur: t.duration_sec.map(|d| d.round() as u32),
                    cues: Vec::new(),
                    beat_grid: Vec::new(),
                });
            }
        }
        "xml" => {
            let txt = fs::read_to_string(playlist_path).map_err(|e| e.to_string())?;
            if txt.contains("<DJ_PLAYLISTS") {
                let parsed = parse_rekordbox_xml(&txt);
                let by_id: HashMap<&str, &_> = parsed
                    .tracks
                    .iter()
                    .map(|t| (t.track_id.as_str(), t))
                    .collect();
                if let Some(pl) = parsed.playlists.first() {
                    title_out = pl.name.clone();
                    for tid in &pl.track_ids {
                        if let Some(t) = by_id.get(tid.as_str()) {
                            let fs_cand = location_to_fs_path(&t.location);
                            raw_items.push(RawImportItem {
                                rel_path: if fs_cand.is_empty() {
                                    t.usb_path.clone()
                                } else {
                                    fs_cand
                                },
                                title: t.title.clone(),
                                artist: t.artist.clone(),
                                bpm: t.bpm,
                                key: t.musical_key.clone(),
                                dur: t.duration_sec.map(|d| d.round() as u32),
                                cues: t.cue_points.clone(),
                                beat_grid: t.beat_grid.clone(),
                            });
                        }
                    }
                } else {
                    for t in parsed.tracks {
                        let fs_cand = location_to_fs_path(&t.location);
                        raw_items.push(RawImportItem {
                            rel_path: if fs_cand.is_empty() {
                                t.usb_path
                            } else {
                                fs_cand
                            },
                            title: t.title,
                            artist: t.artist,
                            bpm: t.bpm,
                            key: t.musical_key,
                            dur: t.duration_sec.map(|d| d.round() as u32),
                            cues: t.cue_points,
                            beat_grid: t.beat_grid,
                        });
                    }
                }
            } else {
                let parsed = parse_virtualdj_database_xml(&txt);
                for t in parsed.songs {
                    raw_items.push(RawImportItem {
                        rel_path: t.usb_path,
                        title: t.title,
                        artist: t.artist,
                        bpm: t.bpm,
                        key: t.musical_key,
                        dur: t.duration_sec.map(|d| d.round() as u32),
                        cues: t.cue_points,
                        beat_grid: Vec::new(),
                    });
                }
            }
        }
        "nml" => {
            let txt = fs::read_to_string(playlist_path).map_err(|e| e.to_string())?;
            let parsed = parse_traktor_nml(&txt);
            let by_pk: HashMap<String, &_> = parsed
                .entries
                .iter()
                .map(|e| (e.primary_key.to_ascii_lowercase(), e))
                .collect();
            if let Some(pl) = parsed.playlists.first() {
                title_out = pl.name.clone();
                for pk in &pl.track_keys {
                    if let Some(e) = by_pk.get(&pk.to_ascii_lowercase()) {
                        raw_items.push(RawImportItem {
                            rel_path: e.usb_path.clone(),
                            title: e.title.clone(),
                            artist: e.artist.clone(),
                            bpm: e.bpm,
                            key: e.musical_key.clone(),
                            dur: e.duration_sec.map(|d| d.round() as u32),
                            cues: e.cue_points.clone(),
                            beat_grid: Vec::new(),
                        });
                    }
                }
            } else {
                for e in parsed.entries {
                    raw_items.push(RawImportItem {
                        rel_path: e.usb_path,
                        title: e.title,
                        artist: e.artist,
                        bpm: e.bpm,
                        key: e.musical_key,
                        dur: e.duration_sec.map(|d| d.round() as u32),
                        cues: e.cue_points,
                        beat_grid: Vec::new(),
                    });
                }
            }
        }
        "crate" => {
            let paths = parse_serato_crate(playlist_path).map_err(|e| e.to_string())?;
            for p in paths {
                let filename = get_basename(&p);
                let (a, t) = parse_artist_title_from_filename(&filename);
                raw_items.push(RawImportItem {
                    rel_path: p,
                    title: t,
                    artist: a,
                    bpm: None,
                    key: None,
                    dur: None,
                    cues: Vec::new(),
                    beat_grid: Vec::new(),
                });
            }
        }
        _ => {
            return Err(format!("Formato de lista no soportado: .{ext}"));
        }
    }

    let raw_total = raw_items.len();
    let mut tracks = Vec::with_capacity(raw_total);
    for (
        idx,
        RawImportItem {
            rel_path,
            title,
            artist,
            bpm,
            key,
            dur,
            cues: parsed_cues,
            beat_grid: parsed_beat_grid,
        },
    ) in raw_items.into_iter().enumerate()
    {
        check_cancelled(cancel)?;
        let filename = get_basename(&rel_path);
        on_progress(StudioExportProgress {
            phase: "import-track".into(),
            current: idx + 1,
            total: raw_total.max(1),
            message: format!("Importando [{}/{}]: {}", idx + 1, raw_total, filename),
        });
        let rel_clean = ensure_usb_relative_path(&rel_path);
        // Attempt to resolve on-disk audio file (absolute, Unix root-restored e.g. /Users/..., relative to playlist/parent, or USB root)
        let mut candidates = vec![
            Some(PathBuf::from(&rel_path)),
            Some(base_dir.join(&rel_path)),
            base_dir.parent().map(|p| p.join(&rel_path)),
            usb_root.map(|r| r.join(&rel_path)),
            usb_root.map(|r| r.join(&rel_clean)),
        ];
        #[cfg(unix)]
        if !rel_clean.is_empty() {
            candidates.push(Some(PathBuf::from(format!("/{rel_clean}"))));
        }
        let resolved_abs = candidates
            .into_iter()
            .flatten()
            .find(|cand| cand.is_file());

        let (local_path, usb_rel, file_size, is_usb, final_tags) = if let Some(abs) = resolved_abs {
            let tags = read_extended_audio_tags(&abs, false);
            let matched_usb_rel = usb_root
                .and_then(|r| abs.strip_prefix(r).ok())
                .map(|p| ensure_usb_relative_path(&p.to_string_lossy()))
                .filter(|p| !p.is_empty());
            let on_usb = matched_usb_rel.is_some();
            (
                Some(abs.display().to_string()),
                matched_usb_rel,
                tags.file_size,
                on_usb,
                Some(tags),
            )
        } else {
            let clean_usb = (!rel_clean.is_empty()).then_some(rel_clean);
            let on_usb = clean_usb.is_some() && usb_root.is_some();
            (None, clean_usb, 0, on_usb, None)
        };

        let mut st = StudioTrack {
            id: format!("imp:{}", generate_uuid_v4()),
            filename: filename.clone(),
            local_path,
            usb_relative_path: usb_rel,
            file_size,
            title: if title.is_empty() { filename } else { title },
            artist: if artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                artist
            },
            album: String::new(),
            genre: String::new(),
            bpm: bpm.unwrap_or(0.0),
            musical_key: key.unwrap_or_default(),
            duration_sec: dur.unwrap_or(0),
            bitrate: 0,
            sample_rate: 44100,
            year: 0,
            comment: String::new(),
            rating: 0,
            artwork_data_url: None,
            cue_points: parsed_cues,
            beat_grid: parsed_beat_grid,
            source_kind: if is_usb {
                AudioSourceKind::UsbFile
            } else {
                AudioSourceKind::LocalFile
            },
            present_in_formats: Vec::new(),
        };
        if let Some(tags) = final_tags {
            if st.cue_points.is_empty() && !tags.cue_points.is_empty() {
                merge_cues_into_track(&mut st.cue_points, &tags.cue_points);
            }
            if st.beat_grid.is_empty() && !tags.beat_grid.is_empty() {
                st.beat_grid = tags.beat_grid.clone();
            }
            if let Some(t) = tags.title {
                st.title = t;
            }
            if let Some(a) = tags.artist {
                st.artist = a;
            }
            if let Some(alb) = tags.album {
                st.album = alb;
            }
            if let Some(g) = tags.genre {
                st.genre = g;
            }
            if st.bpm <= 0.0 {
                if let Some(b) = tags.bpm {
                    st.bpm = b;
                }
            }
            if st.musical_key.is_empty() {
                if let Some(k) = tags.musical_key {
                    st.musical_key = k;
                }
            }
            if st.duration_sec == 0 {
                st.duration_sec = tags.duration_sec;
            }
            st.bitrate = tags.bitrate_kbps;
            if tags.sample_rate_hz > 0 {
                st.sample_rate = tags.sample_rate_hz;
            }
            st.year = tags.year;
            if let Some(c) = tags.comment {
                st.comment = c;
            }
        }
        tracks.push(st);
    }

    Ok(ImportedPlaylistResult {
        suggested_title: title_out,
        tracks,
    })
}

fn find_matching_usb_track<'a>(
    track: &StudioTrack,
    usb_tracks: &'a [StudioTrack],
    usb_root: &Path,
) -> Option<&'a StudioTrack> {
    if let Some(rel) = track.usb_relative_path.as_deref() {
        let clean = ensure_usb_relative_path(rel);
        if usb_root.join(&clean).is_file() {
            if let Some(found) = usb_tracks
                .iter()
                .find(|u| {
                    u.usb_relative_path.as_deref().map(str::to_ascii_lowercase)
                        == Some(clean.to_ascii_lowercase())
                        && (track.file_size == 0
                            || u.file_size == 0
                            || track.file_size == u.file_size)
                })
            {
                return Some(found);
            }
        }
    }
    usb_tracks
        .iter()
        .find(|u| tracks_are_equivalent(track, *u))
}

fn sanitize_usb_relative_path_with_options(raw_rel: &str, strip_diacritics: bool) -> String {
    let normalized = ensure_usb_relative_path(raw_rel);
    let raw_segs: Vec<&str> = normalized
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .collect();
    if raw_segs.is_empty() {
        return String::new();
    }
    let last_idx = raw_segs.len() - 1;
    raw_segs
        .into_iter()
        .enumerate()
        .map(|(idx, seg)| {
            if idx == last_idx {
                sanitize_filename_with_options(seg, strip_diacritics)
            } else {
                sanitize_folder_segment_with_options(seg, strip_diacritics)
            }
        })
        .collect::<Vec<String>>()
        .join("/")
}

#[inline]
fn is_rekordbox_format(fmt: DjSoftwareId) -> bool {
    matches!(fmt, DjSoftwareId::RekordboxPdb | DjSoftwareId::RekordboxXml)
}

fn normalize_rekordbox_playlist_title(title: &str) -> String {
    let clean = normalize_rekordbox_diacritics(title).trim().to_string();
    if clean.is_empty() {
        title.trim().to_string()
    } else {
        clean
    }
}

fn normalize_rekordbox_cues(cues: &[StudioCuePoint]) -> Vec<StudioCuePoint> {
    cues.iter()
        .map(|c| {
            let mut copy = c.clone();
            copy.name = normalize_rekordbox_diacritics(&copy.name);
            copy
        })
        .collect()
}

#[inline]
fn maybe_normalize_rb_text(value: &str, normalize: bool) -> String {
    if normalize {
        normalize_rekordbox_diacritics(value)
    } else {
        value.to_string()
    }
}

#[inline]
fn maybe_normalize_rb_opt(value: &str, normalize: bool) -> Option<String> {
    (!value.is_empty()).then(|| maybe_normalize_rb_text(value, normalize))
}

fn build_rekordbox_xml_track(
    tr: &StudioTrack,
    usb_path: String,
    normalize_diacritics: bool,
) -> RekordboxXmlBuildTrack {
    let cue_points = if normalize_diacritics {
        normalize_rekordbox_cues(&tr.cue_points)
    } else {
        tr.cue_points.clone()
    };
    RekordboxXmlBuildTrack {
        usb_path,
        title: maybe_normalize_rb_text(&tr.title, normalize_diacritics),
        artist: maybe_normalize_rb_text(&tr.artist, normalize_diacritics),
        album: maybe_normalize_rb_opt(&tr.album, normalize_diacritics),
        genre: maybe_normalize_rb_opt(&tr.genre, normalize_diacritics),
        bpm: (tr.bpm > 0.0).then_some(tr.bpm),
        musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
        duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
        bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
        sample_rate: (tr.sample_rate > 0).then_some(tr.sample_rate),
        file_size: Some(tr.file_size),
        year: (tr.year > 0).then_some(tr.year),
        comment: maybe_normalize_rb_opt(&tr.comment, normalize_diacritics),
        cue_points,
        beat_grid: tr.beat_grid.clone(),
    }
}

fn compute_unique_renamed_title(base: &str, existing: &[&StudioPlaylist]) -> String {
    let names: HashSet<String> = existing
        .iter()
        .map(|p| p.name.trim().to_ascii_lowercase())
        .collect();
    let mut n = 2usize;
    let mut cand = format!("{base} ({n})");
    while names.contains(&cand.to_ascii_lowercase()) {
        n += 1;
        cand = format!("{base} ({n})");
    }
    cand
}

/// Analyzes destination format collisions and audio transfer requirements prior to USB export.
pub fn analyze_studio_export(
    usb_root: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    target_formats: &[DjSoftwareId],
) -> Result<Vec<FormatConflictReport>, String> {
    analyze_studio_export_with_options(usb_root, playlist_title, tracks, target_formats, false)
}

/// Analyzes destination format collisions with optional Rekordbox diacritic normalization.
pub fn analyze_studio_export_with_options(
    usb_root: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    target_formats: &[DjSoftwareId],
    normalize_rekordbox_diacritics_opt: bool,
) -> Result<Vec<FormatConflictReport>, String> {
    let summary = scan_usb_studio(usb_root)?;
    let clean_title = playlist_title.trim();

    let mut reports = Vec::with_capacity(target_formats.len());
    for &fmt in target_formats {
        let lookup_title = if normalize_rekordbox_diacritics_opt && is_rekordbox_format(fmt) {
            normalize_rekordbox_playlist_title(clean_title)
        } else {
            clean_title.to_string()
        };
        let same_fmt_pls: Vec<&StudioPlaylist> = summary
            .existing_playlists
            .iter()
            .filter(|p| p.format == fmt)
            .collect();
        let existing_pl = same_fmt_pls
            .iter()
            .copied()
            .find(|p| p.folder_path.is_none() && p.name.trim().eq_ignore_ascii_case(&lookup_title))
            .or_else(|| {
                same_fmt_pls
                    .iter()
                    .copied()
                    .find(|p| p.name.trim().eq_ignore_ascii_case(&lookup_title))
            })
            .cloned();

        let existing_refs: Vec<&StudioTrackRef> = existing_pl
            .as_ref()
            .map(|p| p.tracks.iter().collect())
            .unwrap_or_default();

        let mut added = Vec::new();
        let mut kept = Vec::new();
        let mut bytes_to_copy = 0u64;
        let mut reused_files_count = 0usize;
        let mut seen_local_sources: HashSet<String> = HashSet::new();

        for tr in tracks {
            let matched_usb = find_matching_usb_track(tr, &summary.existing_tracks, usb_root);
            if matched_usb.is_some() {
                reused_files_count += 1;
            } else if let Some(lp) = tr.local_path.as_deref() {
                if seen_local_sources.insert(lp.to_string()) {
                    bytes_to_copy += tr.file_size;
                } else {
                    reused_files_count += 1;
                }
            } else {
                bytes_to_copy += tr.file_size;
            }

            let tr_key = build_track_match_key(
                &tr.filename,
                Some(tr.file_size),
                Some(&tr.artist),
                Some(&tr.title),
            );
            let in_existing_pl = existing_refs.iter().any(|r| {
                r.match_key == tr_key
                    || (tr
                        .usb_relative_path
                        .as_deref()
                        .map(|p| p.eq_ignore_ascii_case(&r.usb_relative_path))
                        .unwrap_or(false))
            });
            if in_existing_pl {
                kept.push(tr.clone());
            } else {
                added.push(tr.clone());
            }
        }

        let removed_from_existing: Vec<StudioTrackRef> = existing_refs
            .into_iter()
            .filter(|r| {
                !tracks.iter().any(|tr| {
                    let tr_key = build_track_match_key(
                        &tr.filename,
                        Some(tr.file_size),
                        Some(&tr.artist),
                        Some(&tr.title),
                    );
                    r.match_key == tr_key
                        || (tr
                            .usb_relative_path
                            .as_deref()
                            .map(|p| p.eq_ignore_ascii_case(&r.usb_relative_path))
                            .unwrap_or(false))
                })
            })
            .cloned()
            .collect();

        let order_changed = existing_pl
            .as_ref()
            .map(|p| {
                p.tracks.len() != tracks.len()
                    || p.tracks.iter().zip(tracks.iter()).any(|(a, b)| {
                        let b_key = build_track_match_key(
                            &b.filename,
                            Some(b.file_size),
                            Some(&b.artist),
                            Some(&b.title),
                        );
                        a.match_key != b_key
                    })
            })
            .unwrap_or(false);

        let renamed_title = if existing_pl.is_some() {
            compute_unique_renamed_title(clean_title, &same_fmt_pls)
        } else {
            format!("{clean_title} (2)")
        };

        let strategy = if existing_pl.is_some() {
            ConflictStrategy::Rename
        } else {
            ConflictStrategy::Update
        };

        reports.push(FormatConflictReport {
            format: fmt,
            format_label: fmt.label().to_string(),
            existing_playlist: existing_pl,
            strategy,
            renamed_title,
            diff: PlaylistDiffSummary {
                added,
                kept,
                removed_from_existing,
                order_changed,
                bytes_to_copy,
                reused_files_count,
            },
        });
    }

    Ok(reports)
}

fn determine_shared_audio_folder(
    formats: &[DjSoftwareId],
    usb_root: &Path,
) -> &'static str {
    let has_rekordbox = formats.contains(&DjSoftwareId::RekordboxPdb)
        || formats.contains(&DjSoftwareId::RekordboxXml)
        || usb_root.join("Contents").is_dir();
    if has_rekordbox {
        "Contents"
    } else if formats.contains(&DjSoftwareId::EngineDj)
        || usb_root.join("Engine Library/Music").is_dir()
    {
        "Engine Library/Music"
    } else {
        "Music"
    }
}

fn backup_file_if_exists(
    usb_root: &Path,
    backup_root: &Path,
    rel_path: &str,
) {
    let src = usb_root.join(rel_path);
    if !src.is_file() {
        return;
    }
    let dst = backup_root.join(rel_path);
    if let Some(parent) = dst.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::copy(&src, &dst);
}

fn resolve_non_colliding_usb_rel(usb_root: &Path, preferred_rel: &str, source_size: u64) -> (String, bool) {
    let abs = usb_root.join(preferred_rel);
    if !abs.exists() {
        return (preferred_rel.to_string(), false);
    }
    // Same file size at same target path -> reuse directly!
    if let Ok(meta) = abs.metadata() {
        if meta.len() == source_size {
            return (preferred_rel.to_string(), true);
        }
    }
    let stem = dj_libraries::utils::strip_extension(&get_basename(preferred_rel));
    let ext = get_extension(preferred_rel);
    let parent = Path::new(preferred_rel)
        .parent()
        .map(|p| ensure_usb_relative_path(&p.to_string_lossy()))
        .unwrap_or_default();
    let mut counter = 1usize;
    loop {
        let cand_name = if ext.is_empty() {
            format!("{stem} ({counter})")
        } else {
            format!("{stem} ({counter}).{ext}")
        };
        let cand_rel = if parent.is_empty() {
            cand_name
        } else {
            format!("{parent}/{cand_name}")
        };
        let cand_abs = usb_root.join(&cand_rel);
        if !cand_abs.exists() {
            return (cand_rel, false);
        }
        if let Ok(meta) = cand_abs.metadata() {
            if meta.len() == source_size {
                return (cand_rel, true);
            }
        }
        counter += 1;
    }
}

fn resolve_target_db_paths(usb_root: &Path) -> (&'static str, &'static str, &'static str) {
    let eng_db_rel = if usb_root.join("Engine Library/m.db").is_file()
        && !usb_root.join("Engine Library/Database2/m.db").is_file()
    {
        "Engine Library/m.db"
    } else {
        "Engine Library/Database2/m.db"
    };
    let rb_xml_rel = if usb_root.join("PIONEER/rekordbox.xml").is_file()
        && !usb_root.join("rekordbox.xml").is_file()
    {
        "PIONEER/rekordbox.xml"
    } else {
        "rekordbox.xml"
    };
    let traktor_nml_rel = if usb_root.join("collection.nml").is_file()
        && !usb_root.join("Traktor/collection.nml").is_file()
    {
        "collection.nml"
    } else if usb_root.join("Native Instruments/collection.nml").is_file()
        && !usb_root.join("Traktor/collection.nml").is_file()
    {
        "Native Instruments/collection.nml"
    } else {
        "Traktor/collection.nml"
    };
    (eng_db_rel, rb_xml_rel, traktor_nml_rel)
}

fn create_studio_backup(
    usb_root: &Path,
    active_formats: &[DjSoftwareId],
    playlist_titles: &[&str],
    eng_db_rel: &str,
    rb_xml_rel: &str,
    traktor_nml_rel: &str,
) -> Option<String> {
    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let rel = format!("_dj_usb_sync_backup/{ts}");
    let backup_root = usb_root.join(&rel);
    for fmt in active_formats {
        match fmt {
            DjSoftwareId::RekordboxPdb => {
                backup_file_if_exists(usb_root, &backup_root, "PIONEER/rekordbox/export.pdb");
            }
            DjSoftwareId::RekordboxXml => {
                backup_file_if_exists(usb_root, &backup_root, rb_xml_rel);
            }
            DjSoftwareId::EngineDj => {
                backup_file_if_exists(usb_root, &backup_root, eng_db_rel);
                backup_file_if_exists(usb_root, &backup_root, &format!("{eng_db_rel}-wal"));
                backup_file_if_exists(usb_root, &backup_root, &format!("{eng_db_rel}-shm"));
            }
            DjSoftwareId::Serato => {
                backup_file_if_exists(usb_root, &backup_root, "_Serato_/database V2");
                for title in playlist_titles {
                    let serato_safe_name = sanitize_filename(&title.trim().replace(" / ", "%%"));
                    backup_file_if_exists(
                        usb_root,
                        &backup_root,
                        &format!("_Serato_/Subcrates/{serato_safe_name}.crate"),
                    );
                }
            }
            DjSoftwareId::Traktor => {
                backup_file_if_exists(usb_root, &backup_root, traktor_nml_rel);
            }
            DjSoftwareId::M3u8 => {
                for title in playlist_titles {
                    let safe_name = sanitize_filename(title.trim());
                    backup_file_if_exists(
                        usb_root,
                        &backup_root,
                        &format!("Playlists/{safe_name}.m3u8"),
                    );
                }
                backup_file_if_exists(usb_root, &backup_root, "VirtualDJ/database.xml");
            }
        }
    }
    if backup_root.exists() {
        Some(rel)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_or_reuse_track_on_usb(
    usb_root: &Path,
    tr: &StudioTrack,
    shared_audio_root: &str,
    normalize_copied_paths: bool,
    existing_usb_tracks: &mut Vec<StudioTrack>,
    copied_local_map: &mut HashMap<String, String>,
    copied_audio_files: &mut usize,
    reused_audio_files: &mut usize,
) -> Result<(StudioTrack, String), String> {
    let resolved_usb_rel = if let Some(existing_match) =
        find_matching_usb_track(tr, existing_usb_tracks, usb_root)
    {
        if let Some(rel) = &existing_match.usb_relative_path {
            ensure_usb_relative_path(rel)
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let final_rel = if !resolved_usb_rel.is_empty() && usb_root.join(&resolved_usb_rel).is_file() {
        *reused_audio_files += 1;
        resolved_usb_rel
    } else if let Some(local_src) = tr.local_path.as_deref() {
        if let Some(prev) = copied_local_map.get(local_src) {
            *reused_audio_files += 1;
            prev.clone()
        } else {
            let src_path = Path::new(local_src);
            if !src_path.is_file() {
                return Err(format!("Archivo de audio no disponible: {local_src}"));
            }
            let src_size = src_path.metadata().map(|m| m.len()).unwrap_or(tr.file_size);
            let preserved_rel = tr
                .usb_relative_path
                .as_deref()
                .map(|p| sanitize_usb_relative_path_with_options(p, normalize_copied_paths))
                .filter(|p| {
                    !p.is_empty() && !p.to_ascii_lowercase().starts_with("_dj_usb_sync_backup/")
                });
            let desired_rel = if let Some(rel) = preserved_rel {
                rel
            } else {
                let artist_dir = sanitize_folder_segment_with_options(
                    if tr.artist.trim().is_empty() {
                        "Unknown Artist"
                    } else {
                        &tr.artist
                    },
                    normalize_copied_paths,
                );
                let safe_file = sanitize_filename_with_options(&tr.filename, normalize_copied_paths);
                format!("{shared_audio_root}/{artist_dir}/{safe_file}")
            };
            let (dest_rel, was_reused) =
                resolve_non_colliding_usb_rel(usb_root, &desired_rel, src_size);
            let dest_abs = usb_root.join(&dest_rel);
            if was_reused {
                *reused_audio_files += 1;
            } else {
                if let Some(parent) = dest_abs.parent() {
                    fs::create_dir_all(parent).map_err(|e| {
                        format!("No se pudo crear carpeta '{}': {e}", parent.display())
                    })?;
                }
                fs::copy(src_path, &dest_abs).map_err(|e| {
                    format!(
                        "Error copiando '{}' al USB: {e}",
                        src_path.display()
                    )
                })?;
                *copied_audio_files += 1;
                let mut copied_entry = tr.clone();
                copied_entry.usb_relative_path = Some(dest_rel.clone());
                copied_entry.local_path = Some(dest_abs.display().to_string());
                copied_entry.file_size = src_size;
                copied_entry.source_kind = AudioSourceKind::UsbFile;
                existing_usb_tracks.push(copied_entry);
            }
            copied_local_map.insert(local_src.to_string(), dest_rel.clone());
            dest_rel
        }
    } else if let Some(rel) = tr.usb_relative_path.as_deref() {
        let clean_rel = ensure_usb_relative_path(rel);
        if !clean_rel.is_empty() && usb_root.join(&clean_rel).is_file() {
            *reused_audio_files += 1;
            clean_rel
        } else {
            return Err(format!(
                "La pista '{}' referencia '{}' pero no existe en el USB ni tiene archivo local.",
                tr.title, clean_rel
            ));
        }
    } else {
        return Err(format!(
            "La pista '{}' no tiene archivo origen local ni ruta en el USB.",
            tr.title
        ));
    };

    let mut updated_track = tr.clone();
    updated_track.usb_relative_path = Some(final_rel.clone());
    Ok((updated_track, final_rel))
}

#[allow(clippy::too_many_arguments)]
fn write_exported_playlist_to_format(
    usb_root: &Path,
    fmt: DjSoftwareId,
    effective_title: &str,
    strategy: ConflictStrategy,
    exported_tracks: &[(StudioTrack, String)],
    clear_cues_when_empty: bool,
    normalize_rb_diacritics: bool,
    eng_db_rel: &str,
    rb_xml_rel: &str,
    traktor_nml_rel: &str,
    written_files: &mut Vec<String>,
) -> Result<(), String> {
    let mut push_written = |rel: String| {
        if !written_files.iter().any(|w| w == &rel) {
            written_files.push(rel);
        }
    };

    match fmt {
        DjSoftwareId::RekordboxPdb => {
            let mut rb_tracks = Vec::with_capacity(exported_tracks.len());
            for (tr, rel) in exported_tracks {
                let effective_cues = if normalize_rb_diacritics {
                    normalize_rekordbox_cues(&tr.cue_points)
                } else {
                    tr.cue_points.clone()
                };
                let anlz_dir = compute_rekordbox_anlz_dir(rel);
                let anlz_rel = format!("{anlz_dir}/ANLZ0000.DAT");
                let anlz_abs = usb_root.join(&anlz_rel);
                let anlz_ext_abs = usb_root.join(format!("{anlz_dir}/ANLZ0000.EXT"));
                if !anlz_abs.is_file() || !effective_cues.is_empty() || clear_cues_when_empty {
                    if let Some(parent) = anlz_abs.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let dat = build_rekordbox_anlz_dat_with_cues_and_grid(
                        rel,
                        if tr.bpm > 0.0 { Some(tr.bpm) } else { None },
                        if tr.duration_sec > 0 {
                            Some(tr.duration_sec as f64)
                        } else {
                            None
                        },
                        &effective_cues,
                        &tr.beat_grid,
                    );
                    let _ = fs::write(&anlz_abs, &dat);
                    if !effective_cues.is_empty() {
                        let ext = build_rekordbox_anlz_ext_with_cues(rel, &effective_cues);
                        let _ = fs::write(&anlz_ext_abs, &ext);
                    } else if clear_cues_when_empty && anlz_ext_abs.is_file() {
                        let _ = fs::remove_file(&anlz_ext_abs);
                    }
                }
                // Rekordbox modify_device_relPath_to_absPath prepends <mount_root> directly
                // (e.g. /Volumes/USB), so analyze_path in export.pdb must include /PIONEER/...
                let clean_anlz = anlz_rel.trim_start_matches('/');
                rb_tracks.push(RekordboxBuildTrack {
                    usb_path: rel.clone(),
                    title: maybe_normalize_rb_text(&tr.title, normalize_rb_diacritics),
                    artist: maybe_normalize_rb_text(&tr.artist, normalize_rb_diacritics),
                    album: maybe_normalize_rb_opt(&tr.album, normalize_rb_diacritics),
                    genre: maybe_normalize_rb_opt(&tr.genre, normalize_rb_diacritics),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
                    sample_rate: (tr.sample_rate > 0).then_some(tr.sample_rate),
                    file_size: Some(tr.file_size),
                    year: (tr.year > 0).then_some(tr.year),
                    comment: maybe_normalize_rb_opt(&tr.comment, normalize_rb_diacritics),
                    analyze_path: Some(format!("/{clean_anlz}")),
                });
            }

            let pdb_rel = "PIONEER/rekordbox/export.pdb";
            let pdb_abs = usb_root.join(pdb_rel);
            let existing_pdb = fs::read(&pdb_abs)
                .ok()
                .and_then(|b| parse_rekordbox_pdb(&b).ok());
            let out_bytes =
                build_rekordbox_pdb(effective_title, &rb_tracks, existing_pdb.as_ref(), strategy);
            if let Some(parent) = pdb_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                // Remove stale Rekordbox 7 Device Library Plus SQLite caches so RB7
                // re-imports the freshly written export.pdb instead of serving old data.
                for stale in [
                    "exportLibrary.db",
                    "exportLibrary.db-wal",
                    "exportLibrary.db-shm",
                    "exportSyncCore.db",
                    "exportSyncCore.db-wal",
                    "exportSyncCore.db-shm",
                ] {
                    let p = parent.join(stale);
                    if p.exists() {
                        let _ = fs::remove_file(p);
                    }
                }
            }
            fs::write(&pdb_abs, &out_bytes).map_err(|e| e.to_string())?;
            push_written(pdb_rel.to_string());
        }

        DjSoftwareId::RekordboxXml => {
            let xml_rel = rb_xml_rel;
            let xml_abs = usb_root.join(xml_rel);
            let existing_xml = fs::read_to_string(&xml_abs)
                .ok()
                .map(|c| parse_rekordbox_xml(&c));
            let build_tracks: Vec<RekordboxXmlBuildTrack> = exported_tracks
                .iter()
                .map(|(tr, rel)| build_rekordbox_xml_track(tr, rel.clone(), normalize_rb_diacritics))
                .collect();
            let xml_out = build_rekordbox_xml(
                effective_title,
                &build_tracks,
                existing_xml.as_ref(),
                strategy,
            );
            if let Some(parent) = xml_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&xml_abs, xml_out).map_err(|e| e.to_string())?;
            push_written(xml_rel.to_string());
        }

        DjSoftwareId::EngineDj => {
            let db_rel = eng_db_rel;
            let db_dir = Path::new(db_rel)
                .parent()
                .map(|p| ensure_usb_relative_path(&p.to_string_lossy()))
                .unwrap_or_default();
            let db_abs = usb_root.join(db_rel);
            let eng_tracks: Vec<EngineTrackInsertInput> = exported_tracks
                .iter()
                .map(|(tr, rel)| EngineTrackInsertInput {
                    usb_path: rel.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: (!tr.album.is_empty()).then(|| tr.album.clone()),
                    genre: (!tr.genre.is_empty()).then(|| tr.genre.clone()),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
                    file_size: Some(tr.file_size),
                    year: (tr.year > 0).then_some(tr.year),
                    comment: (!tr.comment.is_empty()).then(|| tr.comment.clone()),
                    sample_rate: (tr.sample_rate > 0).then_some(tr.sample_rate),
                    cue_points: tr.cue_points.clone(),
                    beat_grid: tr.beat_grid.clone(),
                    clear_cues_when_empty,
                })
                .collect();
            upsert_engine_playlist_mdb(
                &db_abs,
                effective_title,
                strategy,
                &eng_tracks,
                &db_dir,
            )
            .map_err(|e| e.to_string())?;
            push_written(db_rel.to_string());
        }

        DjSoftwareId::Serato => {
            let db_rel = "_Serato_/database V2";
            let db_abs = usb_root.join(db_rel);
            let existing_db = fs::read(&db_abs)
                .ok()
                .map(|b| parse_serato_database_v2(&b));
            let s_tracks: Vec<SeratoBuildTrack> = exported_tracks
                .iter()
                .map(|(tr, rel)| SeratoBuildTrack {
                    usb_path: rel.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: (!tr.album.is_empty()).then(|| tr.album.clone()),
                    genre: (!tr.genre.is_empty()).then(|| tr.genre.clone()),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    file_size: Some(tr.file_size),
                })
                .collect();
            let db_bytes = build_serato_database_v2(&s_tracks, existing_db.as_ref());
            if let Some(parent) = db_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&db_abs, db_bytes).map_err(|e| e.to_string())?;
            push_written(db_rel.to_string());

            let crate_name = sanitize_filename(&effective_title.replace(" / ", "%%"));
            let crate_rel = format!("_Serato_/Subcrates/{crate_name}.crate");
            let crate_abs = usb_root.join(&crate_rel);
            let mut paths: Vec<String> = if strategy == ConflictStrategy::Merge {
                parse_serato_crate(&crate_abs).unwrap_or_default()
            } else {
                Vec::new()
            };
            let mut seen: HashSet<String> =
                paths.iter().map(|p| p.to_ascii_lowercase()).collect();
            for (_, rel) in exported_tracks {
                if seen.insert(rel.to_ascii_lowercase()) {
                    paths.push(rel.clone());
                }
            }
            let crate_bytes = build_serato_crate(&paths);
            if let Some(parent) = crate_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&crate_abs, crate_bytes).map_err(|e| e.to_string())?;
            push_written(crate_rel);

            // Tag Serato Markers2/Markers_ and Serato BeatGrid ID3v2 GEOB frames ONLY on copied USB audio files
            for (tr, rel) in exported_tracks {
                if tr.cue_points.is_empty() && tr.beat_grid.is_empty() {
                    continue;
                }
                let dst_audio = usb_root.join(rel);
                if dst_audio.starts_with(usb_root) && dst_audio.is_file() {
                    let _ = write_serato_metadata_to_audio(
                        &dst_audio,
                        &tr.cue_points,
                        &tr.beat_grid,
                        (tr.bpm > 0.0).then_some(tr.bpm),
                    );
                }
            }
        }

        DjSoftwareId::Traktor => {
            let nml_rel = traktor_nml_rel;
            let nml_abs = usb_root.join(nml_rel);
            let existing_nml = fs::read_to_string(&nml_abs)
                .ok()
                .map(|c| parse_traktor_nml(&c));
            let trk_tracks: Vec<TraktorBuildTrack> = exported_tracks
                .iter()
                .map(|(tr, rel)| TraktorBuildTrack {
                    usb_path: rel.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: (!tr.album.is_empty()).then(|| tr.album.clone()),
                    genre: (!tr.genre.is_empty()).then(|| tr.genre.clone()),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
                    comment: (!tr.comment.is_empty()).then(|| tr.comment.clone()),
                    cue_points: tr.cue_points.clone(),
                })
                .collect();
            let nml_out = build_traktor_nml(
                effective_title,
                &trk_tracks,
                existing_nml.as_ref(),
                strategy,
            );
            if let Some(parent) = nml_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&nml_abs, nml_out).map_err(|e| e.to_string())?;
            push_written(nml_rel.to_string());
        }

        DjSoftwareId::M3u8 => {
            let m3u_name = sanitize_filename(effective_title);
            let m3u_rel = format!("Playlists/{m3u_name}.m3u8");
            let m3u_abs = usb_root.join(&m3u_rel);
            let mut m3u_tracks: Vec<M3u8Track> = if strategy == ConflictStrategy::Merge {
                fs::read_to_string(&m3u_abs)
                    .ok()
                    .map(|c| parse_m3u8(&c).tracks)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let mut seen: HashSet<String> = m3u_tracks
                .iter()
                .map(|t| t.path.to_ascii_lowercase())
                .collect();
            for (tr, rel) in exported_tracks {
                if seen.insert(rel.to_ascii_lowercase()) {
                    m3u_tracks.push(M3u8Track {
                        path: rel.clone(),
                        title: tr.title.clone(),
                        artist: tr.artist.clone(),
                        duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    });
                }
            }
            if let Some(parent) = m3u_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&m3u_abs, build_m3u8(&m3u_tracks, 1)).map_err(|e| e.to_string())?;
            push_written(m3u_rel);

            // VirtualDJ database.xml alongside M3U8
            let vdj_rel = "VirtualDJ/database.xml";
            let vdj_abs = usb_root.join(vdj_rel);
            let existing_vdj = fs::read_to_string(&vdj_abs)
                .ok()
                .map(|c| parse_virtualdj_database_xml(&c));
            let vdj_tracks: Vec<VirtualDjTrack> = exported_tracks
                .iter()
                .map(|(tr, rel)| VirtualDjTrack {
                    usb_path: rel.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    genre: (!tr.genre.is_empty()).then(|| tr.genre.clone()),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    file_size: Some(tr.file_size),
                    cue_points: tr.cue_points.clone(),
                })
                .collect();
            if let Some(parent) = vdj_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(
                &vdj_abs,
                build_virtualdj_database_xml(&vdj_tracks, existing_vdj.as_ref()),
            )
            .map_err(|e| e.to_string())?;
            push_written(vdj_rel.to_string());
        }
    }
    Ok(())
}

/// Executes USB audio transfer (single copy, deduplicated) and writes all selected DJ databases.
pub fn execute_studio_export<F>(
    usb_root: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    target_formats: &[DjSoftwareId],
    strategies: &HashMap<DjSoftwareId, ConflictStrategy>,
    create_backup: bool,
    on_progress: F,
) -> Result<StudioExportResult, String>
where
    F: FnMut(StudioExportProgress),
{
    execute_studio_export_cancellable(
        usb_root,
        playlist_title,
        tracks,
        target_formats,
        strategies,
        create_backup,
        TransferCuesMode::UserOnly,
        None,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_studio_export_cancellable<F>(
    usb_root: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    target_formats: &[DjSoftwareId],
    strategies: &HashMap<DjSoftwareId, ConflictStrategy>,
    create_backup: bool,
    cues_mode: TransferCuesMode,
    cancel: Option<&AtomicBool>,
    on_progress: F,
) -> Result<StudioExportResult, String>
where
    F: FnMut(StudioExportProgress),
{
    execute_studio_export_cancellable_with_options(
        usb_root,
        playlist_title,
        tracks,
        target_formats,
        strategies,
        create_backup,
        cues_mode,
        false,
        cancel,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_studio_export_cancellable_with_options<F>(
    usb_root: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    target_formats: &[DjSoftwareId],
    strategies: &HashMap<DjSoftwareId, ConflictStrategy>,
    create_backup: bool,
    cues_mode: TransferCuesMode,
    normalize_rb_diacritics: bool,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<StudioExportResult, String>
where
    F: FnMut(StudioExportProgress),
{
    let clean_title = playlist_title.trim();
    if clean_title.is_empty() {
        return Err("La playlist necesita un nombre antes de exportar.".to_string());
    }
    if tracks.is_empty() {
        return Err("La playlist no tiene pistas para exportar.".to_string());
    }
    check_cancelled(cancel)?;

    let active_formats: Vec<DjSoftwareId> = target_formats
        .iter()
        .copied()
        .filter(|f| strategies.get(f).copied().unwrap_or(ConflictStrategy::Update) != ConflictStrategy::Skip)
        .collect();
    if active_formats.is_empty() {
        return Err("Todos los formatos seleccionados están en modo Omitir.".to_string());
    }

    let normalize_copied_paths =
        normalize_rb_diacritics && active_formats.iter().any(|&f| is_rekordbox_format(f));

    let total_steps = (tracks.len() + active_formats.len()).max(1);
    on_progress(StudioExportProgress {
        phase: "scan".into(),
        current: 0,
        total: 0,
        message: "Analizando estado del USB destino…".into(),
    });

    let mut summary = scan_usb_studio_with_progress(usb_root, cancel, |p| on_progress(p))?;
    check_cancelled(cancel)?;
    let (eng_db_rel, rb_xml_rel, traktor_nml_rel) = resolve_target_db_paths(usb_root);

    let backup_folder_rel = if create_backup {
        on_progress(StudioExportProgress {
            phase: "backup".into(),
            current: 0,
            total: total_steps,
            message: "Creando copia de seguridad previa en el USB…".into(),
        });
        create_studio_backup(
            usb_root,
            &active_formats,
            &[clean_title],
            eng_db_rel,
            rb_xml_rel,
            traktor_nml_rel,
        )
    } else {
        None
    };

    let shared_audio_root = determine_shared_audio_folder(&active_formats, usb_root);
    let mut exported_tracks: Vec<(StudioTrack, String)> = Vec::with_capacity(tracks.len());
    let mut copied_local_map: HashMap<String, String> = HashMap::new();
    let mut written_files: Vec<String> = Vec::new();
    let mut copied_audio_files = 0usize;
    let mut reused_audio_files = 0usize;

    let clear_cues_when_empty = !matches!(cues_mode, TransferCuesMode::IncludeAll);
    for (idx, tr) in tracks.iter().enumerate() {
        check_cancelled(cancel)?;
        let prev_copied = copied_audio_files;
        let mut pair = copy_or_reuse_track_on_usb(
            usb_root,
            tr,
            shared_audio_root,
            normalize_copied_paths,
            &mut summary.existing_tracks,
            &mut copied_local_map,
            &mut copied_audio_files,
            &mut reused_audio_files,
        )?;
        pair.0.cue_points = filter_cues_by_mode(&pair.0.cue_points, cues_mode);
        let action = if copied_audio_files > prev_copied {
            "Copiando"
        } else {
            "Reutilizando"
        };
        on_progress(StudioExportProgress {
            phase: if copied_audio_files > prev_copied {
                "copy-audio".into()
            } else {
                "reuse-audio".into()
            },
            current: idx + 1,
            total: total_steps,
            message: format!("{action} [{}/{}]: {}", idx + 1, tracks.len(), tr.title),
        });
        exported_tracks.push(pair);
    }

    let existing_titles_by_fmt = |fmt: DjSoftwareId| -> Vec<&StudioPlaylist> {
        summary
            .existing_playlists
            .iter()
            .filter(|p| p.format == fmt)
            .collect()
    };

    for (f_idx, &fmt) in active_formats.iter().enumerate() {
        check_cancelled(cancel)?;
        let strategy = strategies
            .get(&fmt)
            .copied()
            .unwrap_or(ConflictStrategy::Update);
        let format_title = if normalize_rb_diacritics && is_rekordbox_format(fmt) {
            normalize_rekordbox_playlist_title(clean_title)
        } else {
            clean_title.to_string()
        };
        let effective_title = if strategy == ConflictStrategy::Rename {
            let pls = existing_titles_by_fmt(fmt);
            if pls
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(&format_title))
            {
                compute_unique_renamed_title(&format_title, &pls)
            } else {
                format_title
            }
        } else {
            format_title
        };

        on_progress(StudioExportProgress {
            phase: "write-db".into(),
            current: tracks.len() + f_idx + 1,
            total: total_steps,
            message: format!("Escribiendo base de datos: {}", fmt.label()),
        });

        write_exported_playlist_to_format(
            usb_root,
            fmt,
            &effective_title,
            strategy,
            &exported_tracks,
            clear_cues_when_empty,
            normalize_rb_diacritics,
            eng_db_rel,
            rb_xml_rel,
            traktor_nml_rel,
            &mut written_files,
        )?;
    }

    Ok(StudioExportResult {
        exported_formats: active_formats,
        written_files,
        copied_audio_files,
        reused_audio_files,
        backup_folder: backup_folder_rel,
    })
}

fn merge_extended_tags_into_track(track: &mut StudioTrack, tags: &ExtendedAudioTags) {
    if let Some(t) = tags
        .title
        .as_ref()
        .filter(|_| track.title.is_empty() || track.title == track.filename)
    {
        track.title = t.clone();
    }
    if let Some(a) = tags.artist.as_ref().filter(|_| {
        track.artist.is_empty()
            || track.artist == "Unknown Artist"
            || track.artist == "Desconocido"
    }) {
        track.artist = a.clone();
    }
    if track.album.is_empty() {
        if let Some(alb) = &tags.album {
            track.album = alb.clone();
        }
    }
    if track.genre.is_empty() {
        if let Some(g) = &tags.genre {
            track.genre = g.clone();
        }
    }
    if track.bpm <= 0.0 {
        if let Some(b) = tags.bpm {
            track.bpm = b;
        }
    }
    if track.musical_key.is_empty() {
        if let Some(mk) = &tags.musical_key {
            track.musical_key = mk.clone();
        }
    }
    if track.duration_sec == 0 && tags.duration_sec > 0 {
        track.duration_sec = tags.duration_sec;
    }
    if track.bitrate == 0 && tags.bitrate_kbps > 0 {
        track.bitrate = tags.bitrate_kbps;
    }
    if tags.sample_rate_hz > 0 {
        track.sample_rate = tags.sample_rate_hz;
    }
    if track.year == 0 && tags.year > 0 {
        track.year = tags.year;
    }
    if track.comment.is_empty() {
        if let Some(c) = &tags.comment {
            track.comment = c.clone();
        }
    }
    if track.cue_points.is_empty() && !tags.cue_points.is_empty() {
        merge_cues_into_track(&mut track.cue_points, &tags.cue_points);
    }
    if track.beat_grid.is_empty() && !tags.beat_grid.is_empty() {
        track.beat_grid = tags.beat_grid.clone();
    }
}

/// Resolves only tracks referenced by selected playlists directly on `source_usb_root`,
/// falling back to a lightweight filename/size walk (never parsing unrelated ID3 tags) only when a track cannot be located at its path.
struct SourceTrackResolutionContext<'a> {
    source_usb_root: &'a Path,
    by_rel: HashMap<String, PathBuf>,
    by_name_size: HashMap<(String, u64), PathBuf>,
    by_name: HashMap<String, PathBuf>,
    tags_cache: HashMap<PathBuf, ExtendedAudioTags>,
    indexed_fallback: bool,
}

impl<'a> SourceTrackResolutionContext<'a> {
    fn new(source_usb_root: &'a Path) -> Self {
        Self {
            source_usb_root,
            by_rel: HashMap::new(),
            by_name_size: HashMap::new(),
            by_name: HashMap::new(),
            tags_cache: HashMap::new(),
            indexed_fallback: false,
        }
    }

    fn ensure_fallback_indexed<F>(
        &mut self,
        cancel: Option<&AtomicBool>,
        on_progress: &mut F,
    ) -> Result<(), String>
    where
        F: FnMut(StudioExportProgress),
    {
        if self.indexed_fallback {
            return Ok(());
        }
        check_cancelled(cancel)?;
        on_progress(StudioExportProgress {
            phase: "scan".into(),
            current: 0,
            total: 0,
            message: format!(
                "Indexando rutas de archivo en USB origen ({}) sin leer etiquetas globales…",
                self.source_usb_root.display()
            ),
        });
        for entry in WalkDir::new(self.source_usb_root).into_iter().flatten() {
            check_cancelled(cancel)?;
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(rel_p) = entry.path().strip_prefix(self.source_usb_root) else {
                continue;
            };
            let rel_str = ensure_usb_relative_path(&rel_p.to_string_lossy());
            let rel_lower = rel_str.to_ascii_lowercase();
            if should_skip_walk_path(&rel_lower) || !is_audio_filename(&rel_str) {
                continue;
            }
            let abs = entry.path().to_path_buf();
            self.by_rel.insert(rel_lower, abs.clone());
            let fname_lower = get_basename(&rel_str).to_ascii_lowercase();
            if let Ok(meta) = entry.metadata() {
                self.by_name_size
                    .entry((fname_lower.clone(), meta.len()))
                    .or_insert_with(|| abs.clone());
            }
            self.by_name.entry(fname_lower).or_insert(abs);
        }
        self.indexed_fallback = true;
        Ok(())
    }

    fn resolve_playlist<F>(
        &mut self,
        refs: &[StudioTrackRef],
        hydrate_tags: bool,
        cancel: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> Result<(Vec<StudioTrack>, usize), String>
    where
        F: FnMut(StudioExportProgress),
    {
        let mut hydrated = Vec::with_capacity(refs.len());
        let mut missing = 0usize;

        for r in refs {
            check_cancelled(cancel)?;
            let clean_rel = ensure_usb_relative_path(&r.usb_relative_path);
            let direct_abs = (!clean_rel.is_empty())
                .then(|| self.source_usb_root.join(&clean_rel))
                .filter(|p| p.is_file());

            let abs_src = if let Some(abs) = direct_abs {
                Some(abs)
            } else {
                // Fallback indexes filenames only (zero global ID3/DB parsing) when a selected track is missing at its path.
                self.ensure_fallback_indexed(cancel, &mut on_progress)?;
                let fname_lower = if r.filename.is_empty() {
                    get_basename(&clean_rel)
                } else {
                    r.filename.clone()
                }
                .to_ascii_lowercase();
                (!clean_rel.is_empty())
                    .then(|| self.by_rel.get(&clean_rel.to_ascii_lowercase()).cloned())
                    .flatten()
                    .or_else(|| {
                        r.file_size
                            .and_then(|sz| self.by_name_size.get(&(fname_lower.clone(), sz)).cloned())
                    })
                    .or_else(|| (!fname_lower.is_empty()).then(|| self.by_name.get(&fname_lower).cloned()).flatten())
                    .filter(|p| p.is_file())
            };

            let Some(valid_src) = abs_src else {
                missing += 1;
                continue;
            };

            let filename = if r.filename.is_empty() {
                get_basename(&clean_rel)
            } else {
                r.filename.clone()
            };
            let mut track = StudioTrack {
                id: format!("src:{}", r.match_key),
                filename,
                local_path: Some(valid_src.display().to_string()),
                usb_relative_path: (!clean_rel.is_empty()).then_some(clean_rel.clone()),
                file_size: r.file_size.unwrap_or(0),
                title: if r.title.is_empty() {
                    get_basename(&clean_rel)
                } else {
                    r.title.clone()
                },
                artist: if r.artist.is_empty() {
                    "Unknown Artist".into()
                } else {
                    r.artist.clone()
                },
                album: String::new(),
                genre: String::new(),
                bpm: r.bpm,
                musical_key: r.musical_key.clone(),
                duration_sec: r.duration_sec,
                bitrate: 0,
                sample_rate: 44100,
                year: 0,
                comment: String::new(),
                rating: 0,
                artwork_data_url: None,
                cue_points: r.cue_points.clone(),
                beat_grid: r.beat_grid.clone(),
                source_kind: AudioSourceKind::UsbFile,
                present_in_formats: Vec::new(),
            };

            if track.file_size == 0 {
                track.file_size = valid_src.metadata().map(|m| m.len()).unwrap_or(0);
            }
            if hydrate_tags {
                let tags = self
                    .tags_cache
                    .entry(valid_src.clone())
                    .or_insert_with(|| read_extended_audio_tags(&valid_src, false));
                merge_extended_tags_into_track(&mut track, tags);
            }
            let source_usb_rel = valid_src
                .strip_prefix(self.source_usb_root)
                .ok()
                .map(|rel| ensure_usb_relative_path(&rel.to_string_lossy()))
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    track
                        .usb_relative_path
                        .as_deref()
                        .map(ensure_usb_relative_path)
                        .filter(|s| !s.is_empty())
                });
            track.local_path = Some(valid_src.display().to_string());
            // Preserve the relative folder structure from source_usb_root for target placement
            track.usb_relative_path = source_usb_rel;
            hydrated.push(track);
        }

        Ok((hydrated, missing))
    }
}

fn compute_unique_renamed_title_from_set(base: &str, existing_lower: &HashSet<String>) -> String {
    let mut n = 2usize;
    let mut cand = format!("{base} ({n})");
    while existing_lower.contains(&cand.to_ascii_lowercase()) {
        n += 1;
        cand = format!("{base} ({n})");
    }
    cand
}

/// Analyzes a multi-playlist transfer from one USB/folder to another prior to execution.
pub fn analyze_usb_to_usb_transfer(
    source_usb_root: &Path,
    target_usb_root: &Path,
    playlists: &[UsbTransferPlaylistInput],
) -> Result<UsbTransferAnalysis, String> {
    if playlists.is_empty() {
        return Err("Selecciona al menos una playlist para transferir.".to_string());
    }
    let mut source_resolver = SourceTrackResolutionContext::new(source_usb_root);
    let target_summary = scan_usb_studio(target_usb_root)?;

    let mut total_track_refs = 0usize;
    let mut missing_on_source_count = 0usize;
    let mut existing_on_target_count = 0usize;
    let mut bytes_to_copy = 0u64;
    let mut seen_unique_sources: HashSet<String> = HashSet::new();
    let mut seen_target_reused: HashSet<String> = HashSet::new();
    let mut colliding_set: HashSet<String> = HashSet::new();
    let mut colliding_playlists: Vec<String> = Vec::new();

    for pl in playlists {
        total_track_refs += pl.tracks.len();
        let (hydrated, missing) =
            source_resolver.resolve_playlist(&pl.tracks, false, None, |_| {})?;
        missing_on_source_count += missing;

        for tr in &hydrated {
            let src_key = tr.local_path.clone().unwrap_or_else(|| tr.id.clone());
            if !seen_unique_sources.insert(src_key.clone()) {
                continue;
            }
            if find_matching_usb_track(tr, &target_summary.existing_tracks, target_usb_root).is_some() {
                if seen_target_reused.insert(src_key) {
                    existing_on_target_count += 1;
                }
            } else {
                bytes_to_copy += tr.file_size;
            }
        }

        let fmts: Vec<DjSoftwareId> = if pl.target_formats.is_empty() {
            vec![pl.source_format]
        } else {
            pl.target_formats.clone()
        };
        let clean_name = pl.name.trim();
        for fmt in fmts {
            if target_summary
                .existing_playlists
                .iter()
                .any(|ep| ep.format == fmt && ep.name.trim().eq_ignore_ascii_case(clean_name))
            {
                let tag = format!("{} [{}]", clean_name, fmt.short_badge());
                if colliding_set.insert(tag.clone()) {
                    colliding_playlists.push(tag);
                }
            }
        }
    }

    Ok(UsbTransferAnalysis {
        playlist_count: playlists.len(),
        total_track_refs,
        unique_tracks_count: seen_unique_sources.len(),
        existing_on_target_count,
        missing_on_source_count,
        bytes_to_copy,
        colliding_playlists,
    })
}

/// Transfers selected, filtered-by-format, or all playlists from a source USB to a target USB,
/// deduplicating shared audio copies across playlists and creating a single atomic backup.
pub fn execute_usb_to_usb_transfer<F>(
    source_usb_root: &Path,
    target_usb_root: &Path,
    playlists: &[UsbTransferPlaylistInput],
    conflict_strategy: ConflictStrategy,
    skip_missing_tracks: bool,
    create_backup: bool,
    on_progress: F,
) -> Result<UsbTransferResult, String>
where
    F: FnMut(StudioExportProgress),
{
    execute_usb_to_usb_transfer_cancellable(
        source_usb_root,
        target_usb_root,
        playlists,
        conflict_strategy,
        skip_missing_tracks,
        create_backup,
        TransferCuesMode::UserOnly,
        None,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_usb_to_usb_transfer_cancellable<F>(
    source_usb_root: &Path,
    target_usb_root: &Path,
    playlists: &[UsbTransferPlaylistInput],
    conflict_strategy: ConflictStrategy,
    skip_missing_tracks: bool,
    create_backup: bool,
    cues_mode: TransferCuesMode,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<UsbTransferResult, String>
where
    F: FnMut(StudioExportProgress),
{
    if playlists.is_empty() {
        return Err("Selecciona al menos una playlist para transferir.".to_string());
    }
    check_cancelled(cancel)?;

    let selected_track_count: usize = playlists.iter().map(|pl| pl.tracks.len()).sum();
    on_progress(StudioExportProgress {
        phase: "scan".into(),
        current: 0,
        total: 0,
        message: format!(
            "Verificando {} pista(s) de {} playlist(s) seleccionada(s)…",
            selected_track_count,
            playlists.len()
        ),
    });
    let mut source_resolver = SourceTrackResolutionContext::new(source_usb_root);

    check_cancelled(cancel)?;
    on_progress(StudioExportProgress {
        phase: "scan".into(),
        current: 0,
        total: 0,
        message: format!(
            "Escaneando USB destino ({})…",
            target_usb_root.display()
        ),
    });
    let mut target_summary =
        scan_usb_studio_with_progress(target_usb_root, cancel, |p| on_progress(p))?;
    let (eng_db_rel, rb_xml_rel, traktor_nml_rel) = resolve_target_db_paths(target_usb_root);
    let clear_cues_when_empty = !matches!(cues_mode, TransferCuesMode::IncludeAll);

    let mut all_formats: Vec<DjSoftwareId> = Vec::new();
    let mut titles_refs: Vec<&str> = Vec::with_capacity(playlists.len());
    let mut total_work: usize = 0;
    for pl in playlists {
        titles_refs.push(pl.name.as_str());
        let fmts = if pl.target_formats.is_empty() {
            std::slice::from_ref(&pl.source_format)
        } else {
            pl.target_formats.as_slice()
        };
        total_work += pl.tracks.len() + fmts.len();
        for &f in fmts {
            if !all_formats.contains(&f) {
                all_formats.push(f);
            }
        }
    }
    let total_work = total_work.max(1);

    let backup_folder_rel = if create_backup {
        check_cancelled(cancel)?;
        on_progress(StudioExportProgress {
            phase: "backup".into(),
            current: 0,
            total: total_work,
            message: "Creando copia de seguridad de las bases DJ en destino…".into(),
        });
        create_studio_backup(
            target_usb_root,
            &all_formats,
            &titles_refs,
            eng_db_rel,
            rb_xml_rel,
            traktor_nml_rel,
        )
    } else {
        None
    };

    let shared_audio_root = determine_shared_audio_folder(&all_formats, target_usb_root);
    let mut copied_local_map: HashMap<String, String> = HashMap::new();
    let mut written_files: Vec<String> = Vec::new();
    let mut exported_formats: Vec<DjSoftwareId> = Vec::new();
    let mut copied_audio_files = 0usize;
    let mut reused_audio_files = 0usize;
    let mut skipped_missing_tracks = 0usize;
    let mut exported_playlists = 0usize;
    let mut warnings: Vec<String> = Vec::new();

    let mut existing_titles_by_fmt: HashMap<DjSoftwareId, HashSet<String>> = HashMap::new();
    for ep in &target_summary.existing_playlists {
        existing_titles_by_fmt
            .entry(ep.format)
            .or_default()
            .insert(ep.name.trim().to_ascii_lowercase());
    }

    let total_pls = playlists.len().max(1);
    let mut done_steps = 0usize;
    for (pl_idx, pl) in playlists.iter().enumerate() {
        check_cancelled(cancel)?;
        let clean_title = pl.name.trim();
        let target_fmts: Vec<DjSoftwareId> = if pl.target_formats.is_empty() {
            vec![pl.source_format]
        } else {
            pl.target_formats.clone()
        };
        if clean_title.is_empty() {
            warnings.push(format!("Playlist #{}, sin nombre, omitida.", pl_idx + 1));
            done_steps = (done_steps + pl.tracks.len() + target_fmts.len()).min(total_work);
            continue;
        }

        on_progress(StudioExportProgress {
            phase: "playlist".into(),
            current: done_steps,
            total: total_work,
            message: format!(
                "Playlist [{}/{}]: {} ({} pistas)",
                pl_idx + 1,
                total_pls,
                clean_title,
                pl.tracks.len()
            ),
        });

        let (hydrated, missing_cnt) =
            source_resolver.resolve_playlist(&pl.tracks, true, cancel, |p| on_progress(p))?;
        if missing_cnt > 0 {
            if !skip_missing_tracks {
                return Err(format!(
                    "La playlist '{}' tiene {} pista(s) cuyo audio no existe en el USB origen.",
                    clean_title, missing_cnt
                ));
            }
            skipped_missing_tracks += missing_cnt;
            warnings.push(format!(
                "'{}': {} pista(s) sin archivo de audio en origen omitida(s).",
                clean_title, missing_cnt
            ));
        }
        if hydrated.is_empty() {
            warnings.push(format!(
                "'{}': omitida por no tener pistas de audio válidas.",
                clean_title
            ));
            done_steps = (done_steps + pl.tracks.len() + target_fmts.len()).min(total_work);
            continue;
        }

        let missing_or_skipped_tracks = pl.tracks.len().saturating_sub(hydrated.len());
        done_steps = (done_steps + missing_or_skipped_tracks).min(total_work);

        let mut exported_tracks: Vec<(StudioTrack, String)> = Vec::with_capacity(hydrated.len());
        for (t_idx, tr) in hydrated.iter().enumerate() {
            check_cancelled(cancel)?;
            let prev_copied = copied_audio_files;
            let mut pair = copy_or_reuse_track_on_usb(
                target_usb_root,
                tr,
                shared_audio_root,
                false,
                &mut target_summary.existing_tracks,
                &mut copied_local_map,
                &mut copied_audio_files,
                &mut reused_audio_files,
            )?;
            pair.0.cue_points = filter_cues_by_mode(&pair.0.cue_points, cues_mode);
            done_steps = (done_steps + 1).min(total_work);
            let copied_now = copied_audio_files > prev_copied;
            on_progress(StudioExportProgress {
                phase: if copied_now {
                    "copy-audio".into()
                } else {
                    "reuse-audio".into()
                },
                current: done_steps,
                total: total_work,
                message: format!(
                    "{} [{}/{}] · {} ({})",
                    if copied_now { "Copiando" } else { "Reutilizando" },
                    t_idx + 1,
                    hydrated.len(),
                    if tr.title.is_empty() { &tr.filename } else { &tr.title },
                    pair.1
                ),
            });
            exported_tracks.push(pair);
        }

        let mut wrote_any_fmt = false;
        for &fmt in &target_fmts {
            check_cancelled(cancel)?;
            let titles_set = existing_titles_by_fmt.entry(fmt).or_default();
            let exists_on_target = titles_set.contains(&clean_title.to_ascii_lowercase());

            if exists_on_target && conflict_strategy == ConflictStrategy::Skip {
                warnings.push(format!(
                    "'{}' ({}): omitida por existir en destino.",
                    clean_title,
                    fmt.short_badge()
                ));
                done_steps = (done_steps + 1).min(total_work);
                continue;
            }

            let effective_title = if exists_on_target && conflict_strategy == ConflictStrategy::Rename {
                compute_unique_renamed_title_from_set(clean_title, titles_set)
            } else {
                clean_title.to_string()
            };

            done_steps = (done_steps + 1).min(total_work);
            on_progress(StudioExportProgress {
                phase: "write-db".into(),
                current: done_steps,
                total: total_work,
                message: format!(
                    "Escribiendo {} para '{}'…",
                    fmt.label(),
                    effective_title
                ),
            });

            write_exported_playlist_to_format(
                target_usb_root,
                fmt,
                &effective_title,
                conflict_strategy,
                &exported_tracks,
                clear_cues_when_empty,
                false,
                eng_db_rel,
                rb_xml_rel,
                traktor_nml_rel,
                &mut written_files,
            )?;

            titles_set.insert(effective_title.trim().to_ascii_lowercase());
            if !exported_formats.contains(&fmt) {
                exported_formats.push(fmt);
            }
            wrote_any_fmt = true;
        }

        if wrote_any_fmt {
            exported_playlists += 1;
        }
    }

    Ok(UsbTransferResult {
        exported_playlists,
        exported_formats,
        written_files,
        copied_audio_files,
        reused_audio_files,
        skipped_missing_tracks,
        warnings,
        backup_folder: backup_folder_rel,
    })
}

/// Writes a standalone playlist file (`.m3u8`, `.xml`, `.nml`, `.crate`) to any user path.
pub fn export_standalone_playlist(
    dest_path: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
) -> Result<(), String> {
    export_standalone_playlist_with_options(dest_path, playlist_title, tracks, false)
}

/// Writes a standalone playlist file with optional Rekordbox diacritic normalization for `.xml`.
pub fn export_standalone_playlist_with_options(
    dest_path: &Path,
    playlist_title: &str,
    tracks: &[StudioTrack],
    normalize_rb_diacritics: bool,
) -> Result<(), String> {
    let ext = dest_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "m3u8".to_string());

    let track_rel = |tr: &StudioTrack| -> String {
        tr.usb_relative_path
            .clone()
            .or_else(|| tr.local_path.clone())
            .unwrap_or_else(|| tr.filename.clone())
    };

    match ext.as_str() {
        "xml" => {
            let eff_title = if normalize_rb_diacritics {
                normalize_rekordbox_playlist_title(playlist_title)
            } else {
                playlist_title.to_string()
            };
            let items: Vec<RekordboxXmlBuildTrack> = tracks
                .iter()
                .map(|tr| build_rekordbox_xml_track(tr, track_rel(tr), normalize_rb_diacritics))
                .collect();
            let xml = build_rekordbox_xml(&eff_title, &items, None, ConflictStrategy::Update);
            fs::write(dest_path, xml).map_err(|e| e.to_string())
        }
        "nml" => {
            let items: Vec<TraktorBuildTrack> = tracks
                .iter()
                .map(|tr| TraktorBuildTrack {
                    usb_path: track_rel(tr),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: (!tr.album.is_empty()).then(|| tr.album.clone()),
                    genre: (!tr.genre.is_empty()).then(|| tr.genre.clone()),
                    bpm: (tr.bpm > 0.0).then_some(tr.bpm),
                    musical_key: (!tr.musical_key.is_empty()).then(|| tr.musical_key.clone()),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                    bitrate_kbps: (tr.bitrate > 0).then_some(tr.bitrate),
                    comment: (!tr.comment.is_empty()).then(|| tr.comment.clone()),
                    cue_points: tr.cue_points.clone(),
                })
                .collect();
            let nml = build_traktor_nml(playlist_title, &items, None, ConflictStrategy::Update);
            fs::write(dest_path, nml).map_err(|e| e.to_string())
        }
        "crate" => {
            let paths: Vec<String> = tracks.iter().map(track_rel).collect();
            fs::write(dest_path, build_serato_crate(&paths)).map_err(|e| e.to_string())
        }
        _ => {
            let items: Vec<M3u8Track> = tracks
                .iter()
                .map(|tr| M3u8Track {
                    path: track_rel(tr),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    duration_sec: (tr.duration_sec > 0).then_some(tr.duration_sec as f64),
                })
                .collect();
            fs::write(dest_path, build_m3u8(&items, 0)).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn dummy_track(local: &Path, artist: &str, title: &str, bpm: f64, key: &str) -> StudioTrack {
        let filename = local.file_name().unwrap().to_string_lossy().to_string();
        let file_size = fs::metadata(local).unwrap().len();
        StudioTrack {
            id: format!("loc:{filename}"),
            filename,
            local_path: Some(local.display().to_string()),
            usb_relative_path: None,
            file_size,
            title: title.into(),
            artist: artist.into(),
            album: "Test EP".into(),
            genre: "House".into(),
            bpm,
            musical_key: key.into(),
            duration_sec: 240,
            bitrate: 320,
            sample_rate: 44100,
            year: 2025,
            comment: String::new(),
            rating: 0,
            artwork_data_url: None,
            cue_points: Vec::new(),
            beat_grid: Vec::new(),
            source_kind: AudioSourceKind::LocalFile,
            present_in_formats: Vec::new(),
        }
    }

    #[test]
    fn test_full_usb_export_conflict_backup_and_rescan() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dedupp_studio_workflow_{nanos}"));
        let src_dir = root.join("local_src");
        let usb_dir = root.join("usb_drive");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&usb_dir).unwrap();

        let track1_file = src_dir.join("Carlita - Warmup.mp3");
        let track2_file = src_dir.join("Solomun - Closing.flac");
        fs::write(&track1_file, vec![0xAAu8; 4096]).unwrap();
        fs::write(&track2_file, vec![0xBBu8; 8192]).unwrap();

        let mut tr1 = dummy_track(&track1_file, "Carlita", "Warmup", 124.0, "6A");
        tr1.cue_points = vec![
            StudioCuePoint {
                slot: 0,
                position_sec: 12.5,
                name: "Intro".into(),
                color: "#e8590c".into(),
            },
            StudioCuePoint {
                slot: 2,
                position_sec: 64.0,
                name: "Drop".into(),
                color: "#2b8a3e".into(),
            },
        ];
        let tr2 = dummy_track(&track2_file, "Solomun", "Closing", 126.0, "7A");

        let all_formats = vec![
            DjSoftwareId::RekordboxPdb,
            DjSoftwareId::RekordboxXml,
            DjSoftwareId::EngineDj,
            DjSoftwareId::Serato,
            DjSoftwareId::Traktor,
            DjSoftwareId::M3u8,
        ];

        // Export 1: track 1 to all 6 formats
        let strats1: HashMap<DjSoftwareId, ConflictStrategy> = all_formats
            .iter()
            .map(|f| (*f, ConflictStrategy::Update))
            .collect();
        let res1 = execute_studio_export(
            &usb_dir,
            "Friday Club",
            std::slice::from_ref(&tr1),
            &all_formats,
            &strats1,
            true,
            |_| {},
        )
        .expect("first export failed");
        assert_eq!(res1.exported_formats.len(), 6);
        assert_eq!(res1.copied_audio_files, 1);
        assert_eq!(res1.reused_audio_files, 0);

        // Rescan USB and verify all 6 formats, playlist & hot cues round-tripped
        let scan1 = scan_usb_studio(&usb_dir).expect("scan1 failed");
        assert_eq!(scan1.detected_formats.len(), 6);
        assert_eq!(scan1.audio_files_count, 1);
        assert_eq!(scan1.existing_tracks[0].cue_points.len(), 2);
        assert_eq!(scan1.existing_tracks[0].cue_points[0].name, "Intro");
        assert!((scan1.existing_tracks[0].cue_points[0].position_sec - 12.5).abs() < 0.01);
        assert_eq!(scan1.existing_tracks[0].cue_points[1].slot, 2);
        assert_eq!(scan1.existing_tracks[0].cue_points[1].name, "Drop");
        assert!(scan1
            .existing_playlists
            .iter()
            .any(|p| p.name == "Friday Club" && p.format == DjSoftwareId::EngineDj));
        assert!(scan1
            .existing_playlists
            .iter()
            .any(|p| p.name == "Friday Club" && p.format == DjSoftwareId::RekordboxPdb));

        // Analyze conflict before second export with [tr1, tr2]
        let reports = analyze_studio_export(
            &usb_dir,
            "Friday Club",
            &[tr1.clone(), tr2.clone()],
            &all_formats,
        )
        .expect("analyze failed");
        assert_eq!(reports.len(), 6);
        for rep in &reports {
            assert!(rep.existing_playlist.is_some());
            assert_eq!(rep.strategy, ConflictStrategy::Rename);
            assert_eq!(rep.diff.reused_files_count, 1);
            assert_eq!(rep.diff.bytes_to_copy, 8192);
        }

        // Export 2 with Merge + Backup
        let strats2: HashMap<DjSoftwareId, ConflictStrategy> = all_formats
            .iter()
            .map(|f| (*f, ConflictStrategy::Merge))
            .collect();
        let res2 = execute_studio_export(
            &usb_dir,
            "Friday Club",
            &[tr1.clone(), tr2.clone()],
            &all_formats,
            &strats2,
            true,
            |_| {},
        )
        .expect("second export failed");
        assert_eq!(res2.copied_audio_files, 1);
        assert_eq!(res2.reused_audio_files, 1);
        assert!(res2.backup_folder.is_some());

        // Export 3: a second distinct playlist across all 6 formats (tests Engine DJ nextListId chain)
        let res3 = execute_studio_export(
            &usb_dir,
            "Saturday Afterhours",
            &[tr2, tr1],
            &all_formats,
            &strats1,
            false,
            |_| {},
        )
        .expect("third export (second playlist) failed");
        assert_eq!(res3.exported_formats.len(), 6);
        assert_eq!(res3.copied_audio_files, 0);
        assert_eq!(res3.reused_audio_files, 2);

        let scan2 = scan_usb_studio(&usb_dir).expect("scan2 failed");
        assert_eq!(scan2.audio_files_count, 2);
        assert!(scan2
            .existing_playlists
            .iter()
            .any(|p| p.name == "Saturday Afterhours" && p.format == DjSoftwareId::EngineDj));

        // Regression: FLAC vs MP3 with same Artist/Title must NOT be treated as equivalent
        let mp3_alt = src_dir.join("Solomun - Closing.mp3");
        fs::write(&mp3_alt, vec![0xCCu8; 3072]).unwrap();
        let tr_mp3_alt = dummy_track(&mp3_alt, "Solomun", "Closing", 126.0, "7A");
        let rep_diff_codec = analyze_studio_export(
            &usb_dir,
            "Codec Check",
            &[tr_mp3_alt],
            &[DjSoftwareId::M3u8],
        )
        .unwrap();
        assert_eq!(rep_diff_codec[0].diff.reused_files_count, 0);
        assert_eq!(rep_diff_codec[0].diff.bytes_to_copy, 3072);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_macos_appledouble_filtering_and_absolute_xml_import() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dedupp_macos_compat_{nanos}"));
        let usb_dir = root.join("usb_drive");
        let music_sub = usb_dir.join("Music").join("House");
        let local_mac_dir = root.join("local_mac_music");
        fs::create_dir_all(&music_sub).unwrap();
        fs::create_dir_all(&local_mac_dir).unwrap();

        let real_usb_track = music_sub.join("Real Track.mp3");
        let appledouble_usb = music_sub.join("._Real Track.mp3");
        let local_mac_track = local_mac_dir.join("Mac Collection Track.mp3");
        fs::write(&real_usb_track, vec![0xAAu8; 4096]).unwrap();
        fs::write(&appledouble_usb, vec![0x00u8; 4096]).unwrap();
        fs::write(&local_mac_track, vec![0xBBu8; 4096]).unwrap();

        let scan = scan_usb_studio(&usb_dir).expect("scan failed");
        assert_eq!(scan.audio_files_count, 1);
        assert_eq!(scan.existing_tracks[0].filename, "Real Track.mp3");

        let dropped = collect_local_audio_tracks(&[usb_dir.display().to_string()]);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].filename, "Real Track.mp3");

        // Simulates macOS/Windows Rekordbox XML with file://localhost/<abs_path>
        let xml_path = root.join("mac_rekordbox.xml");
        let abs_clean = local_mac_track.display().to_string().replace('\\', "/");
        let uri_tail = abs_clean.trim_start_matches('/').replace(' ', "%20");
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<DJ_PLAYLISTS Version="1.0.0">
  <COLLECTION Entries="1">
    <TRACK TrackID="1" Name="Mac Track" Artist="Mac DJ" Location="file://localhost/{uri_tail}" />
  </COLLECTION>
  <PLAYLISTS>
    <NODE Type="0" Name="ROOT" Count="1">
      <NODE Name="Mac Set" Type="1" KeyType="0" Entries="1">
        <TRACK Key="1" />
      </NODE>
    </NODE>
  </PLAYLISTS>
</DJ_PLAYLISTS>"#
        );
        fs::write(&xml_path, xml).unwrap();

        let imported = import_playlist_file(&xml_path, Some(&usb_dir)).expect("import xml failed");
        assert_eq!(imported.tracks.len(), 1);
        assert_eq!(
            imported.tracks[0].local_path.as_deref().map(PathBuf::from),
            Some(local_mac_track.clone())
        );
        assert_eq!(imported.tracks[0].source_kind, AudioSourceKind::LocalFile);
        assert!(imported.tracks[0].usb_relative_path.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_usb_to_usb_transfer_deduplicates_audio_and_supports_format_conversion() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dedupp_usb2usb_{nanos}"));
        let usb_src = root.join("usb_source");
        let usb_dst = root.join("usb_dest");
        let pool = root.join("seed_audio");
        fs::create_dir_all(&usb_src).unwrap();
        fs::create_dir_all(&usb_dst).unwrap();
        fs::create_dir_all(&pool).unwrap();

        let shared_mp3 = pool.join("Fisher - Losing It.mp3");
        let eng_only_mp3 = pool.join("Carl Cox - Inferno.mp3");
        let serato_mp3 = pool.join("Solomun - Late Night.mp3");
        fs::write(&shared_mp3, vec![0xAAu8; 2048]).unwrap();
        fs::write(&eng_only_mp3, vec![0xBBu8; 3072]).unwrap();
        fs::write(&serato_mp3, vec![0xCCu8; 4096]).unwrap();

        let t_shared = dummy_track(&shared_mp3, "Fisher", "Losing It", 125.0, "6A");
        let t_eng = dummy_track(&eng_only_mp3, "Carl Cox", "Inferno", 130.0, "8A");
        let t_ser = dummy_track(&serato_mp3, "Solomun", "Late Night", 122.0, "4A");

        // Seed Source USB with Engine DJ + Serato playlists sharing `t_shared`
        let mut s_map = HashMap::new();
        s_map.insert(DjSoftwareId::EngineDj, ConflictStrategy::Update);
        s_map.insert(DjSoftwareId::Serato, ConflictStrategy::Update);
        execute_studio_export(
            &usb_src,
            "Denon Warmup",
            &[t_shared.clone(), t_eng.clone()],
            &[DjSoftwareId::EngineDj],
            &s_map,
            false,
            |_| {},
        )
        .unwrap();
        execute_studio_export(
            &usb_src,
            "Serato Peak",
            &[t_shared.clone(), t_ser.clone()],
            &[DjSoftwareId::Serato],
            &s_map,
            false,
            |_| {},
        )
        .unwrap();

        // Also place a distinct track inside a custom nested source folder and reference it in M3U8 on usb_src
        let custom_rel = "HOUSE/AMNESIA IBIZA/Fisher - Amnesia Exclusivo.mp3";
        let custom_abs = usb_src.join(custom_rel);
        fs::create_dir_all(custom_abs.parent().unwrap()).unwrap();
        fs::write(&custom_abs, vec![0xDDu8; 2560]).unwrap();
        let playlists_src_dir = usb_src.join("Playlists");
        fs::create_dir_all(&playlists_src_dir).unwrap();
        fs::write(
            playlists_src_dir.join("Ibiza Custom.m3u8"),
            format!("#EXTM3U\n#EXTINF:200,Fisher - Amnesia Exclusivo\n../{custom_rel}\n"),
        )
        .unwrap();

        let src_scan = scan_usb_studio(&usb_src).unwrap();
        assert!(src_scan.existing_playlists.len() >= 3);

        // Convert all Engine DJ, Serato, and M3U8 playlists from Source USB to Destination USB
        // including EngineDj target to verify SQLite write staging and source folder layout preservation
        let batch: Vec<UsbTransferPlaylistInput> = src_scan
            .existing_playlists
            .iter()
            .filter(|p| {
                matches!(
                    p.format,
                    DjSoftwareId::EngineDj | DjSoftwareId::Serato | DjSoftwareId::M3u8
                )
            })
            .map(|p| UsbTransferPlaylistInput {
                id: p.id.clone(),
                name: p.name.clone(),
                source_format: p.format,
                target_formats: vec![
                    DjSoftwareId::RekordboxPdb,
                    DjSoftwareId::EngineDj,
                    DjSoftwareId::M3u8,
                ],
                tracks: p.tracks.clone(),
            })
            .collect();

        let analysis = analyze_usb_to_usb_transfer(&usb_src, &usb_dst, &batch).unwrap();
        assert_eq!(analysis.playlist_count, batch.len());
        assert_eq!(analysis.unique_tracks_count, 4);
        assert_eq!(analysis.existing_on_target_count, 0);
        assert_eq!(analysis.bytes_to_copy, 2048 + 3072 + 4096 + 2560);

        let res = execute_usb_to_usb_transfer(
            &usb_src,
            &usb_dst,
            &batch,
            ConflictStrategy::Update,
            true,
            false,
            |_| {},
        )
        .unwrap();

        assert_eq!(res.exported_playlists, batch.len());
        // `t_shared` appears in Engine+Serato, so 4 unique audio files copied total
        assert_eq!(res.copied_audio_files, 4);
        assert!(res.reused_audio_files >= 1);

        // Source USB relative folder layout must be preserved rather than rewritten under Contents/<Artist>
        assert!(
            usb_dst.join(custom_rel).is_file(),
            "Expected source USB hierarchy '{}' to be preserved on target USB",
            custom_rel
        );
        assert!(
            !usb_dst
                .join("Contents/Fisher/Fisher - Amnesia Exclusivo.mp3")
                .exists(),
            "Must not force source-USB tracks into Contents/<Artist>/<File>"
        );

        let dst_scan = scan_usb_studio(&usb_dst).unwrap();
        assert!(dst_scan
            .existing_playlists
            .iter()
            .any(|p| p.name == "Denon Warmup" && p.format == DjSoftwareId::RekordboxPdb));
        assert!(dst_scan
            .existing_playlists
            .iter()
            .any(|p| p.name == "Denon Warmup" && p.format == DjSoftwareId::EngineDj));
        assert!(dst_scan
            .existing_playlists
            .iter()
            .any(|p| p.name == "Serato Peak" && p.format == DjSoftwareId::M3u8));
        assert!(dst_scan
            .existing_playlists
            .iter()
            .any(|p| p.name == "Ibiza Custom" && p.format == DjSoftwareId::EngineDj));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_usb_transfer_cancellation_aborts_cleanly() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dedupp_usb_cancel_{nanos}"));
        let usb_src = root.join("src");
        let usb_dst = root.join("dst");
        fs::create_dir_all(&usb_src).unwrap();
        fs::create_dir_all(&usb_dst).unwrap();

        let src_mp3 = usb_src.join("Cancel Track.mp3");
        fs::write(&src_mp3, vec![0x11u8; 1024]).unwrap();
        let cancel = AtomicBool::new(true);
        let batch = vec![UsbTransferPlaylistInput {
            id: "pl1".into(),
            name: "Cancel Test".into(),
            source_format: DjSoftwareId::M3u8,
            target_formats: vec![DjSoftwareId::EngineDj],
            tracks: vec![to_track_ref(
                "Cancel Track",
                "Tester",
                "Cancel Track.mp3",
                120,
                126.0,
                "8A",
                Some(1024),
            )],
        }];

        let err = execute_usb_to_usb_transfer_cancellable(
            &usb_src,
            &usb_dst,
            &batch,
            ConflictStrategy::Update,
            true,
            false,
            TransferCuesMode::UserOnly,
            Some(&cancel),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(err, STUDIO_CANCELLED_ERR);
        assert!(!usb_dst.join("Engine Library/Database2/m.db").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_usb_transfer_respects_cues_mode_and_skips_unrelated_source_files() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dedupp_usb_cues_opt_{nanos}"));
        let usb_src = root.join("src");
        let usb_dst = root.join("dst");
        fs::create_dir_all(&usb_src).unwrap();
        fs::create_dir_all(&usb_dst).unwrap();

        // Selected playlist audio file at explicit relative path
        let sel_rel = "POOL/Selected Track.mp3";
        let sel_abs = usb_src.join(sel_rel);
        fs::create_dir_all(sel_abs.parent().unwrap()).unwrap();
        fs::write(&sel_abs, vec![0x22u8; 2048]).unwrap();

        // Unrelated sibling directory & corrupt DB to confirm full-source scan is skipped
        // when all selected track paths exist directly on source USB
        let noise_dir = usb_src.join("_Serato_");
        fs::create_dir_all(&noise_dir).unwrap();
        fs::write(usb_src.join("UNRELATED_TRACK.mp3"), vec![0x55u8; 4096]).unwrap();

        let track_ref = StudioTrackRef {
            match_key: build_track_match_key(
                "Selected Track.mp3",
                Some(2048),
                Some("Artist A"),
                Some("Track A"),
            ),
            title: "Track A".into(),
            artist: "Artist A".into(),
            filename: "Selected Track.mp3".into(),
            usb_relative_path: sel_rel.into(),
            duration_sec: 180,
            bpm: 124.0,
            musical_key: "8A".into(),
            file_size: Some(2048),
            cue_points: vec![
                StudioCuePoint {
                    slot: 0,
                    position_sec: 8.0,
                    name: "Energy 6".into(),
                    color: "#e8590c".into(),
                },
                StudioCuePoint {
                    slot: 1,
                    position_sec: 32.0,
                    name: "Mi Drop".into(),
                    color: "#0b7285".into(),
                },
            ],
            beat_grid: Vec::new(),
        };

        let batch = vec![UsbTransferPlaylistInput {
            id: "pl1".into(),
            name: "DJPOOLRECORDS".into(),
            source_format: DjSoftwareId::EngineDj,
            target_formats: vec![DjSoftwareId::EngineDj],
            tracks: vec![track_ref],
        }];

        let mut progress_msgs = Vec::new();
        // 1) Analyze only checks selected tracks
        let analysis = analyze_usb_to_usb_transfer(&usb_src, &usb_dst, &batch).unwrap();
        assert_eq!(analysis.unique_tracks_count, 1);
        assert_eq!(analysis.missing_on_source_count, 0);

        // 2) IncludeAll writes both Energy 6 and Mi Drop
        execute_usb_to_usb_transfer_cancellable(
            &usb_src,
            &usb_dst,
            &batch,
            ConflictStrategy::Update,
            true,
            false,
            TransferCuesMode::IncludeAll,
            None,
            |p| progress_msgs.push(p.message),
        )
        .unwrap();
        assert!(
            !progress_msgs
                .iter()
                .any(|m| m.contains("Indexando rutas") || m.contains("Leyendo etiquetas ID3/BPM en 'src'")),
            "Should resolve direct paths without falling back to source scan/ID3 enrichment: {:?}",
            progress_msgs
        );
        let mdb = usb_dst.join("Engine Library/Database2/m.db");
        let parsed_all = parse_engine_mdb(&mdb, "Engine Library/Database2", None).unwrap();
        assert_eq!(parsed_all.tracks[0].cue_points.len(), 2);

        // 3) UserOnly strips Energy 6 and leaves only Mi Drop
        execute_usb_to_usb_transfer_cancellable(
            &usb_src,
            &usb_dst,
            &batch,
            ConflictStrategy::Update,
            true,
            false,
            TransferCuesMode::UserOnly,
            None,
            |_| {},
        )
        .unwrap();
        let parsed_user = parse_engine_mdb(&mdb, "Engine Library/Database2", None).unwrap();
        assert_eq!(parsed_user.tracks[0].cue_points.len(), 1);
        assert_eq!(parsed_user.tracks[0].cue_points[0].name, "Mi Drop");

        // 4) StripAll clears all cues including Mi Drop on existing Engine DB rows
        execute_usb_to_usb_transfer_cancellable(
            &usb_src,
            &usb_dst,
            &batch,
            ConflictStrategy::Update,
            true,
            false,
            TransferCuesMode::StripAll,
            None,
            |_| {},
        )
        .unwrap();
        let parsed_stripped = parse_engine_mdb(&mdb, "Engine Library/Database2", None).unwrap();
        assert!(parsed_stripped.tracks[0].cue_points.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
