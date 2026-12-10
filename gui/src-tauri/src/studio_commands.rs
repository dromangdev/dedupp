use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;

use dedupp_core::audio::{
    compute_waveform_data, preview_waveform_bins, read_extended_audio_tags, WaveformData,
};
use dedupp_core::auto_cues::{
    generate_auto_cues_batch, generate_auto_cues_for_file_with_beatgrid,
    preanalyze_beatgrids_batch, BatchAutoCueInput, PreanalyzeGridInput, PreanalyzeGridResult,
    TrackAutoCuesResult,
};
use dedupp_core::player::{
    AudioOutputDeviceInfo, NativeAudioPlayer, PlayerParams, PlayerStatus,
};
use dedupp_core::studio::{
    analyze_studio_export, analyze_usb_to_usb_transfer, collect_local_audio_tracks,
    execute_studio_export_cancellable, execute_usb_to_usb_transfer_cancellable,
    import_playlist_file_with_progress, scan_usb_studio_with_progress, ImportedPlaylistResult,
};
#[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
use dedupp_core::studio::{export_standalone_playlist, inspect_local_audio_files};
use dj_libraries::engine_dj::is_engine_dj_running;
use dj_libraries::is_rekordbox_running;
use dj_libraries::types::{
    ConflictStrategy, DjSoftwareId, FormatConflictReport, StudioExportProgress,
    StudioExportResult, StudioTrack, TransferCuesMode, UsbStudioSummary, UsbTransferAnalysis,
    UsbTransferPlaylistInput, UsbTransferResult,
};
use dj_libraries::utils::{ensure_usb_relative_path, generate_uuid_v4};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPreviewPayload {
    pub track_id: String,
    pub stream_url: Option<String>,
    pub peaks: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform: Option<WaveformData>,
    pub artwork_data_url: Option<String>,
    pub duration_sec: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAppsStatus {
    pub engine_running: bool,
    pub rekordbox_running: bool,
}

pub struct AudioStreamServer {
    port: u16,
    token: String,
    registry: Arc<RwLock<HashMap<String, PathBuf>>>,
}

impl AudioStreamServer {
    pub fn start() -> Self {
        let token = generate_uuid_v4().replace('-', "");
        let registry: Arc<RwLock<HashMap<String, PathBuf>>> = Arc::new(RwLock::new(HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback audio server");
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);

        let reg_clone = Arc::clone(&registry);
        let tok_clone = token.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let reg = Arc::clone(&reg_clone);
                let tok = tok_clone.clone();
                thread::spawn(move || {
                    let _ = handle_audio_http_client(stream, &tok, &reg);
                });
            }
        });

        Self {
            port,
            token,
            registry,
        }
    }

    fn make_safe_key(key: &str) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in key.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let prefix: String = key
            .chars()
            .take(32)
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        format!("{prefix}_{hash:016x}")
    }

    pub fn register_path(&self, key: &str, path: PathBuf) -> String {
        let safe_key = Self::make_safe_key(key);
        if let Ok(mut guard) = self.registry.write() {
            guard.insert(safe_key.clone(), path);
        }
        format!("http://127.0.0.1:{}/audio/{}/{}", self.port, self.token, safe_key)
    }

    pub fn clear_usb_tracks(&self) {
        if let Ok(mut guard) = self.registry.write() {
            guard.retain(|k, _| !k.starts_with("usb_"));
        }
    }

    pub fn register_tracks(&self, tracks: &[StudioTrack], usb_root: Option<&Path>) {
        let Ok(mut guard) = self.registry.write() else {
            return;
        };
        for tr in tracks {
            let candidate = tr
                .local_path
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .or_else(|| {
                    usb_root.and_then(|r| {
                        tr.usb_relative_path
                            .as_deref()
                            .map(|rel| r.join(ensure_usb_relative_path(rel)))
                            .filter(|p| p.is_file())
                    })
                });
            if let Some(abs) = candidate {
                let safe_key = Self::make_safe_key(&tr.id);
                guard.insert(safe_key, abs);
            }
        }
    }
}

pub struct StudioState {
    pub audio_server: AudioStreamServer,
    pub native_player: NativeAudioPlayer,
    pub operation_cancel: Arc<AtomicBool>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioState {
    pub fn new() -> Self {
        Self {
            audio_server: AudioStreamServer::start(),
            native_player: NativeAudioPlayer::start(),
            operation_cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[tauri::command]
pub fn cancel_studio_operation_cmd(state: State<'_, StudioState>) {
    state.operation_cancel.store(true, Ordering::SeqCst);
}

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("aif") | Some("aiff") => "audio/aiff",
        Some("m4a") | Some("mp4") | Some("alac") => "audio/mp4",
        Some("ogg") => "audio/ogg",
        Some("opus") => "audio/opus",
        Some("aac") => "audio/aac",
        _ => "application/octet-stream",
    }
}

fn handle_audio_http_client(
    mut stream: std::net::TcpStream,
    expected_token: &str,
    registry: &Arc<RwLock<HashMap<String, PathBuf>>>,
) -> std::io::Result<()> {
    let mut req_bytes = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    while req_bytes.len() < 16384 {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        req_bytes.extend_from_slice(&chunk[..n]);
        if req_bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    if req_bytes.is_empty() {
        return Ok(());
    }
    let req_str = String::from_utf8_lossy(&req_bytes);
    let mut lines = req_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("");
    let target = raw_target.split('?').next().unwrap_or("");

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n";
        stream.write_all(resp.as_bytes())?;
        return Ok(());
    }

    if method != "GET" && method != "HEAD" {
        stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }

    let expected_prefix = format!("/audio/{expected_token}/");
    let Some(key) = target.strip_prefix(&expected_prefix) else {
        stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };

    let path_opt = registry.read().ok().and_then(|m| m.get(key).cloned());
    let Some(file_path) = path_opt.filter(|p| p.is_file()) else {
        stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };

    let mut range_header: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Range") {
                range_header = Some(v.trim().to_string());
                break;
            }
        }
    }

    let mut file = File::open(&file_path)?;
    let total_len = file.metadata()?.len();
    let mime = content_type_for_path(&file_path);

    if total_len == 0 {
        if range_header.is_some() {
            let hdr = "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */0\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
            stream.write_all(hdr.as_bytes())?;
            return Ok(());
        }
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: 0\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(hdr.as_bytes())?;
        return Ok(());
    }

    let (status_line, start, end) = if let Some(rh) = range_header {
        let spec = rh.strip_prefix("bytes=").unwrap_or(&rh).split(',').next().unwrap_or("");
        let (s_str, e_str) = spec.split_once('-').unwrap_or((spec, ""));
        let s_trim = s_str.trim();
        let e_trim = e_str.trim();

        let (start, end) = if s_trim.is_empty() {
            let suffix = e_trim.parse::<u64>().unwrap_or(0);
            if suffix == 0 {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(hdr.as_bytes())?;
                return Ok(());
            }
            let st = total_len.saturating_sub(suffix);
            (st, total_len - 1)
        } else {
            let Ok(st) = s_trim.parse::<u64>() else {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(hdr.as_bytes())?;
                return Ok(());
            };
            let en = if e_trim.is_empty() {
                total_len - 1
            } else {
                e_trim.parse::<u64>().unwrap_or(total_len - 1).min(total_len - 1)
            };
            if st >= total_len || st > en {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(hdr.as_bytes())?;
                return Ok(());
            }
            (st, en)
        };
        ("HTTP/1.1 206 Partial Content", start, end)
    } else {
        ("HTTP/1.1 200 OK", 0, total_len - 1)
    };

    let chunk_len = (end - start) + 1;
    let extra_range_hdr = if status_line.contains("206") {
        format!("Content-Range: bytes {start}-{end}/{total_len}\r\n")
    } else {
        String::new()
    };

    let headers = format!(
        "{status_line}\r\nContent-Type: {mime}\r\nContent-Length: {chunk_len}\r\n{extra_range_hdr}Accept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(headers.as_bytes())?;

    if method == "HEAD" {
        return Ok(());
    }

    file.seek(SeekFrom::Start(start))?;
    let mut remaining = chunk_len;
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let read_n = file.read(&mut buf[..to_read])?;
        if read_n == 0 {
            break;
        }
        if stream.write_all(&buf[..read_n]).is_err() {
            break;
        }
        remaining -= read_n as u64;
    }
    Ok(())
}

#[tauri::command]
pub async fn scan_usb_studio_cmd(
    app: tauri::AppHandle,
    root_dir: String,
    state: State<'_, StudioState>,
) -> Result<UsbStudioSummary, String> {
    let root_path = PathBuf::from(&root_dir);
    let summary = tauri::async_runtime::spawn_blocking(move || {
        scan_usb_studio_with_progress(&root_path, None, |progress| {
            let _ = app.emit("studio-scan-progress", progress);
        })
    })
    .await
    .map_err(|e| format!("Error de hilo: {e}"))??;
    state.audio_server.clear_usb_tracks();
    state
        .audio_server
        .register_tracks(&summary.existing_tracks, Some(Path::new(&root_dir)));
    Ok(summary)
}

#[tauri::command]
pub async fn pick_audio_files_cmd(state: State<'_, StudioState>) -> Result<Vec<StudioTrack>, String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        let _ = state;
        return Err("Selector de audio desktop deshabilitado en mobile-lite/Android (pendiente puente SAF).".to_string());
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        let picked = tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title("Añadir pistas de audio al Playlist Studio")
                .add_filter(
                    "Audio DJ",
                    &[
                        "mp3", "wav", "flac", "aif", "aiff", "m4a", "mp4", "ogg", "opus", "aac", "alac",
                    ],
                )
                .pick_files()
                .unwrap_or_default()
        })
        .await
        .map_err(|e| format!("Error abriendo selector: {e}"))?;

        if picked.is_empty() {
            return Ok(Vec::new());
        }

        let tracks =
            tauri::async_runtime::spawn_blocking(move || inspect_local_audio_files(&picked))
                .await
                .map_err(|e| format!("Error analizando audio: {e}"))?;
        state.audio_server.register_tracks(&tracks, None);
        Ok(tracks)
    }
}

#[tauri::command]
pub async fn inspect_local_audio_files_cmd(
    paths: Vec<String>,
    state: State<'_, StudioState>,
) -> Result<Vec<StudioTrack>, String> {
    let expanded =
        tauri::async_runtime::spawn_blocking(move || collect_local_audio_tracks(&paths))
            .await
            .map_err(|e| format!("Error inspeccionando archivos: {e}"))?;

    state.audio_server.register_tracks(&expanded, None);
    Ok(expanded)
}

#[tauri::command]
pub async fn pick_playlist_file_cmd() -> Option<String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        return None;
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title("Importar lista de reproducción (.m3u8 / .xml / .nml / .crate)")
                .add_filter("DJ Playlists", &["m3u8", "m3u", "xml", "nml", "crate"])
                .pick_file()
                .map(|p| p.display().to_string())
        })
        .await
        .ok()
        .flatten()
    }
}

#[tauri::command]
pub async fn import_studio_playlist_cmd(
    app: tauri::AppHandle,
    file_path: String,
    usb_root: Option<String>,
    state: State<'_, StudioState>,
) -> Result<ImportedPlaylistResult, String> {
    state.operation_cancel.store(false, Ordering::SeqCst);
    let cancel = Arc::clone(&state.operation_cancel);
    let fp = PathBuf::from(&file_path);
    let ur = usb_root.as_deref().map(PathBuf::from);
    let res = tauri::async_runtime::spawn_blocking(move || {
        import_playlist_file_with_progress(&fp, ur.as_deref(), Some(&cancel), |progress| {
            let _ = app.emit("studio-export-progress", progress);
        })
    })
    .await
    .map_err(|e| format!("Error importando playlist: {e}"))??;

    state
        .audio_server
        .register_tracks(&res.tracks, usb_root.as_deref().map(Path::new));
    Ok(res)
}

#[tauri::command]
pub async fn analyze_studio_export_cmd(
    usb_root: String,
    playlist_title: String,
    tracks: Vec<StudioTrack>,
    target_formats: Vec<DjSoftwareId>,
) -> Result<Vec<FormatConflictReport>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        analyze_studio_export(Path::new(&usb_root), &playlist_title, &tracks, &target_formats)
    })
    .await
    .map_err(|e| format!("Error analizando exportación: {e}"))?
}

#[tauri::command]
pub async fn execute_studio_export_cmd(
    app: tauri::AppHandle,
    state: State<'_, StudioState>,
    usb_root: String,
    playlist_title: String,
    tracks: Vec<StudioTrack>,
    target_formats: Vec<DjSoftwareId>,
    strategies: HashMap<DjSoftwareId, ConflictStrategy>,
    create_backup: bool,
    cues_mode: Option<TransferCuesMode>,
) -> Result<StudioExportResult, String> {
    state.operation_cancel.store(false, Ordering::SeqCst);
    let cancel = Arc::clone(&state.operation_cancel);
    let effective_cues_mode = cues_mode.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        execute_studio_export_cancellable(
            Path::new(&usb_root),
            &playlist_title,
            &tracks,
            &target_formats,
            &strategies,
            create_backup,
            effective_cues_mode,
            Some(&cancel),
            |progress| {
                let _ = app.emit("studio-export-progress", progress);
            },
        )
    })
    .await
    .map_err(|e| format!("Error en hilo de exportación: {e}"))?
}

#[tauri::command]
pub async fn analyze_usb_to_usb_transfer_cmd(
    source_usb_root: String,
    target_usb_root: String,
    playlists: Vec<UsbTransferPlaylistInput>,
) -> Result<UsbTransferAnalysis, String> {
    tauri::async_runtime::spawn_blocking(move || {
        analyze_usb_to_usb_transfer(
            Path::new(&source_usb_root),
            Path::new(&target_usb_root),
            &playlists,
        )
    })
    .await
    .map_err(|e| format!("Error analizando transferencia USB: {e}"))?
}

#[tauri::command]
pub async fn execute_usb_to_usb_transfer_cmd(
    app: tauri::AppHandle,
    state: State<'_, StudioState>,
    source_usb_root: String,
    target_usb_root: String,
    playlists: Vec<UsbTransferPlaylistInput>,
    conflict_strategy: ConflictStrategy,
    skip_missing_tracks: bool,
    create_backup: bool,
    cues_mode: Option<TransferCuesMode>,
) -> Result<UsbTransferResult, String> {
    state.operation_cancel.store(false, Ordering::SeqCst);
    let cancel = Arc::clone(&state.operation_cancel);
    let effective_cues_mode = cues_mode.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        execute_usb_to_usb_transfer_cancellable(
            Path::new(&source_usb_root),
            Path::new(&target_usb_root),
            &playlists,
            conflict_strategy,
            skip_missing_tracks,
            create_backup,
            effective_cues_mode,
            Some(&cancel),
            |progress| {
                let _ = app.emit("studio-export-progress", progress);
            },
        )
    })
    .await
    .map_err(|e| format!("Error en transferencia USB a USB: {e}"))?
}

#[tauri::command]
pub async fn pick_usb_directory_cmd(title: Option<String>) -> Option<String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        let _ = title;
        return None;
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        let dlg_title = title.unwrap_or_else(|| "Seleccionar unidad USB o carpeta destino".to_string());
        tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(&dlg_title)
                .pick_folder()
                .map(|p| p.display().to_string())
        })
        .await
        .ok()
        .flatten()
    }
}

fn resolve_track_abs_path(
    local_path: Option<String>,
    usb_root: Option<String>,
    usb_relative_path: Option<String>,
) -> Option<PathBuf> {
    local_path
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            usb_root.and_then(|r| {
                usb_relative_path
                    .map(|rel| Path::new(&r).join(ensure_usb_relative_path(&rel)))
                    .filter(|p| p.is_file())
            })
        })
}

#[tauri::command]
pub fn player_list_outputs_cmd() -> Vec<AudioOutputDeviceInfo> {
    NativeAudioPlayer::list_output_devices()
}

#[tauri::command]
pub fn player_set_output_device_cmd(
    device_id: Option<String>,
    state: State<'_, StudioState>,
) -> Result<String, String> {
    state.native_player.set_output_device(device_id)
}

#[tauri::command]
pub async fn player_load_track_cmd(
    track_id: String,
    local_path: Option<String>,
    usb_root: Option<String>,
    usb_relative_path: Option<String>,
    auto_play: bool,
    state: State<'_, StudioState>,
) -> Result<PlayerStatus, String> {
    let abs_path = resolve_track_abs_path(local_path, usb_root, usb_relative_path)
        .ok_or_else(|| "Archivo de audio no encontrado en disco".to_string())?;
    let player_ref = &state.native_player;
    let decoded = tauri::async_runtime::spawn_blocking(move || {
        dedupp_core::player::decode_audio_pcm_for_player(&abs_path)
    })
    .await
    .map_err(|e| format!("Error decodificando pista: {e}"))??;
    player_ref.load_decoded_pcm(track_id, decoded, auto_play);
    Ok(player_ref.status())
}

#[tauri::command]
pub fn player_set_playing_cmd(playing: bool, state: State<'_, StudioState>) -> PlayerStatus {
    state.native_player.set_playing(playing);
    state.native_player.status()
}

#[tauri::command]
pub fn player_seek_cmd(position_sec: f64, state: State<'_, StudioState>) -> PlayerStatus {
    state.native_player.seek(position_sec);
    state.native_player.status()
}

#[tauri::command]
pub fn player_set_params_cmd(params: PlayerParams, state: State<'_, StudioState>) {
    state.native_player.set_params(params);
}

#[tauri::command]
pub fn player_get_status_cmd(state: State<'_, StudioState>) -> PlayerStatus {
    state.native_player.status()
}

#[tauri::command]
pub async fn get_track_preview_data_cmd(
    track_id: String,
    local_path: Option<String>,
    usb_root: Option<String>,
    usb_relative_path: Option<String>,
    state: State<'_, StudioState>,
) -> Result<TrackPreviewPayload, String> {
    let resolved = resolve_track_abs_path(local_path, usb_root, usb_relative_path);

    let Some(abs_path) = resolved else {
        return Ok(TrackPreviewPayload {
            track_id,
            stream_url: None,
            peaks: vec![0.25; 900],
            waveform: None,
            artwork_data_url: None,
            duration_sec: 0,
        });
    };

    let stream_url = Some(state.audio_server.register_path(&track_id, abs_path.clone()));
    let (waveform, tags) = tauri::async_runtime::spawn_blocking(move || {
        let t = read_extended_audio_tags(&abs_path, true);
        // ~100 bins/sec (up to 20,000 bins) for Rekordbox/Serato-grade zoom & transient accuracy
        let target_bins = preview_waveform_bins(t.duration_sec);
        let w = compute_waveform_data(&abs_path, target_bins);
        (w, t)
    })
    .await
    .map_err(|e| format!("Error generando preview: {e}"))?;

    Ok(TrackPreviewPayload {
        track_id,
        stream_url,
        peaks: waveform.peaks.clone(),
        waveform: Some(waveform),
        artwork_data_url: tags.artwork_data_url,
        duration_sec: tags.duration_sec,
    })
}

#[tauri::command]
pub async fn export_standalone_playlist_cmd(
    playlist_title: String,
    default_ext: String,
    tracks: Vec<StudioTrack>,
) -> Result<Option<String>, String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        let _ = (playlist_title, default_ext, tracks);
        return Err("Exportación con diálogo desktop deshabilitada en mobile-lite/Android (pendiente puente SAF).".to_string());
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        let ext_clean = default_ext.trim_start_matches('.').to_ascii_lowercase();
        let ext_final = if ext_clean.is_empty() {
            "m3u8".to_string()
        } else {
            ext_clean
        };
        let safe_name = dj_libraries::utils::sanitize_filename(if playlist_title.trim().is_empty() {
            "Setlist"
        } else {
            playlist_title.trim()
        });
        let dest_opt = tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_file_name(format!("{safe_name}.{ext_final}"))
                .add_filter("M3U8 Playlist", &["m3u8"])
                .add_filter("Rekordbox XML", &["xml"])
                .add_filter("Traktor NML", &["nml"])
                .add_filter("Serato Crate", &["crate"])
                .save_file()
        })
        .await
        .map_err(|e| format!("Error abriendo diálogo guardar: {e}"))?;

        let Some(dest) = dest_opt else {
            return Ok(None);
        };

        let dest_clone = dest.clone();
        tauri::async_runtime::spawn_blocking(move || {
            export_standalone_playlist(&dest_clone, &playlist_title, &tracks)
        })
        .await
        .map_err(|e| format!("Error guardando archivo: {e}"))??;

        Ok(Some(dest.display().to_string()))
    }
}

#[tauri::command]
pub fn check_studio_running_apps_cmd() -> RunningAppsStatus {
    RunningAppsStatus {
        engine_running: is_engine_dj_running(),
        rekordbox_running: is_rekordbox_running(),
    }
}

#[tauri::command]
pub async fn generate_track_ai_cues_cmd(
    track: StudioTrack,
    usb_root: Option<String>,
    replace_ai_cues: Option<bool>,
    cue_suffix: Option<String>,
) -> Result<TrackAutoCuesResult, String> {
    let abs_path = resolve_track_abs_path(track.local_path, usb_root, track.usb_relative_path)
        .ok_or_else(|| "No se pudo localizar el archivo de audio de esta pista.".to_string())?;
    let track_id = track.id;
    let existing = track.cue_points;
    let dur_hint = if track.duration_sec > 0 {
        Some(track.duration_sec as f64)
    } else {
        None
    };
    let bpm_hint = if track.bpm > 0.0 {
        Some(track.bpm)
    } else {
        None
    };
    let replace = replace_ai_cues.unwrap_or(true);
    let user_beat_grid = track.beat_grid;

    tauri::async_runtime::spawn_blocking(move || {
        let res = generate_auto_cues_for_file_with_beatgrid(
            &abs_path,
            dur_hint,
            bpm_hint,
            &existing,
            replace,
            cue_suffix.as_deref(),
            (!user_beat_grid.is_empty()).then_some(user_beat_grid.as_slice()),
        );
        TrackAutoCuesResult {
            track_id,
            cues: res.cues,
            generated_count: res.generated_count,
            detected_bpm: res.detected_bpm,
            beat_grid: res.beat_grid,
            beat_grid_source: res.beat_grid_source,
        }
    })
    .await
    .map_err(|e| format!("Error generando Hot Cues con IA: {e}"))
}

#[tauri::command]
pub async fn generate_playlist_ai_cues_cmd(
    app: tauri::AppHandle,
    tracks: Vec<StudioTrack>,
    usb_root: Option<String>,
    skip_existing_manual: Option<bool>,
    cue_suffix: Option<String>,
    state: State<'_, StudioState>,
) -> Result<Vec<TrackAutoCuesResult>, String> {
    state.operation_cancel.store(false, Ordering::SeqCst);
    let cancel = Arc::clone(&state.operation_cancel);
    let skip_manual = skip_existing_manual.unwrap_or(false);
    let batch: Vec<BatchAutoCueInput> = tracks
        .into_iter()
        .map(|tr| BatchAutoCueInput {
            abs_path: resolve_track_abs_path(tr.local_path, usb_root.clone(), tr.usb_relative_path),
            track_id: tr.id,
            title: tr.title,
            duration_sec: tr.duration_sec,
            bpm: tr.bpm,
            existing_cues: tr.cue_points,
            beat_grid: tr.beat_grid,
        })
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        generate_auto_cues_batch(
            &batch,
            skip_manual,
            cue_suffix.as_deref(),
            Some(&cancel),
            |current, total, title| {
                let _ = app.emit(
                    "studio-export-progress",
                    StudioExportProgress {
                        phase: "ai-cues".to_string(),
                        current,
                        total,
                        message: format!("Analizando estructura con IA: {title}"),
                    },
                );
            },
        )
    })
    .await
    .map_err(|e| format!("Error analizando setlist con IA: {e}"))?
}

/// Pre-analyzes BeatGrid and BPM in parallel for tracks without generating Hot Cues.
#[tauri::command]
pub async fn preanalyze_studio_tracks_cmd(
    app: tauri::AppHandle,
    tracks: Vec<StudioTrack>,
    usb_root: Option<String>,
    emit_progress: Option<bool>,
    state: State<'_, StudioState>,
) -> Result<Vec<PreanalyzeGridResult>, String> {
    let emit_prog = emit_progress.unwrap_or(false);
    if emit_prog {
        state.operation_cancel.store(false, Ordering::SeqCst);
    }
    let cancel = Arc::clone(&state.operation_cancel);
    let batch: Vec<PreanalyzeGridInput> = tracks
        .into_iter()
        .map(|tr| PreanalyzeGridInput {
            abs_path: resolve_track_abs_path(tr.local_path, usb_root.clone(), tr.usb_relative_path),
            track_id: tr.id,
            title: tr.title,
            duration_sec: tr.duration_sec,
            bpm: tr.bpm,
            beat_grid: tr.beat_grid,
        })
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        preanalyze_beatgrids_batch(&batch, emit_prog.then_some(cancel.as_ref()), |current, total, title| {
            if emit_prog {
                let _ = app.emit(
                    "studio-export-progress",
                    StudioExportProgress {
                        phase: "preanalyze-grid".to_string(),
                        current,
                        total,
                        message: format!("Analizando BeatGrid PCM: {title}"),
                    },
                );
            }
        })
    })
    .await
    .map_err(|e| format!("Error pre-analizando BeatGrid: {e}"))?
}
