//! Tauri IPC commands for Pre-Flight Cabina (USB Hardware & Audio Readiness Audit).

use dedupp_core::preflight::{
    apply_preflight_tag_fixes, compute_preflight_verdict_and_score,
    convert_preflight_tracks_to_cdj_wav, detect_usb_filesystem_with_lang,
    list_usb_preflight_scopes, reaudit_preflight_tracks, remove_usb_junk_files,
    run_cabina_preflight, CabinaHardwareProfile, DjDbHealthReport, FilesystemInfo, JunkCleanResult,
    PreflightConvertResult, PreflightFixResult, PreflightLang, PreflightOptions, PreflightProgress,
    PreflightReport, PreflightScopePlaylist, PreflightScoreSummary, PreflightTagFix,
    PreflightTrackReport,
};
use dedupp_core::DiskSpaceInfo;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

pub struct PreflightState {
    pub cancel_flag: Arc<AtomicBool>,
}

impl PreflightState {
    pub fn new() -> Self {
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[tauri::command]
pub fn cancel_preflight_cmd(state: State<'_, PreflightState>) {
    state.cancel_flag.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn detect_usb_filesystem_cmd(
    root_dir: String,
    profile: CabinaHardwareProfile,
    lang: Option<String>,
) -> FilesystemInfo {
    detect_usb_filesystem_with_lang(
        PathBuf::from(&root_dir).as_path(),
        profile,
        PreflightLang::from_opt(lang.as_deref()),
    )
}

#[tauri::command]
pub async fn list_usb_preflight_scopes_cmd(
    root_dir: String,
) -> Result<Vec<PreflightScopePlaylist>, String> {
    let root = PathBuf::from(&root_dir);
    tauri::async_runtime::spawn_blocking(move || list_usb_preflight_scopes(&root))
        .await
        .map_err(|e| format!("Error listando playlists USB: {e}"))
}

#[tauri::command]
pub async fn run_cabina_preflight_cmd(
    root_dir: String,
    profile: CabinaHardwareProfile,
    run_acoustic: bool,
    target_paths: Option<Vec<String>>,
    scope_label: Option<String>,
    lang: Option<String>,
    app: AppHandle,
    state: State<'_, PreflightState>,
) -> Result<PreflightReport, String> {
    state.cancel_flag.store(false, Ordering::Relaxed);
    let cancel = Arc::clone(&state.cancel_flag);
    let root = PathBuf::from(&root_dir);
    let opts = PreflightOptions {
        profile,
        run_acoustic,
        target_paths: target_paths.map(|list| list.into_iter().map(PathBuf::from).collect()),
        scope_label,
        lang,
    };

    tauri::async_runtime::spawn_blocking(move || {
        run_cabina_preflight(&root, &opts, Some(cancel.as_ref()), |prog| {
            let _ = app.emit("preflight-progress", prog);
        })
    })
    .await
    .map_err(|e| format!("Error ejecutando hilo Pre-Flight: {e}"))?
}

#[tauri::command]
pub async fn fix_preflight_tags_cmd(
    fixes: Vec<PreflightTagFix>,
) -> Result<PreflightFixResult, String> {
    tauri::async_runtime::spawn_blocking(move || apply_preflight_tag_fixes(&fixes))
        .await
        .map_err(|e| format!("Error aplicando corrección de tags: {e}"))
}

#[tauri::command]
pub async fn reaudit_preflight_tracks_cmd(
    root_dir: String,
    profile: CabinaHardwareProfile,
    run_acoustic: bool,
    lang: Option<String>,
    paths: Vec<String>,
) -> Result<Vec<PreflightTrackReport>, String> {
    let root = PathBuf::from(&root_dir);
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        reaudit_preflight_tracks(&root, profile, run_acoustic, lang.as_deref(), &path_bufs)
    })
    .await
    .map_err(|e| format!("Error re-evaluando pistas: {e}"))?
}

#[tauri::command]
pub fn recompute_preflight_score_cmd(
    filesystem: FilesystemInfo,
    disk_space: Option<DiskSpaceInfo>,
    db_health: DjDbHealthReport,
    profile: CabinaHardwareProfile,
    total_tracks: usize,
    critical_tracks: usize,
    warning_tracks: usize,
) -> PreflightScoreSummary {
    compute_preflight_verdict_and_score(
        &filesystem,
        &disk_space,
        &db_health,
        profile,
        total_tracks,
        critical_tracks,
        warning_tracks,
    )
}

#[tauri::command]
pub async fn convert_preflight_tracks_cmd(
    root_dir: String,
    paths: Vec<String>,
    max_sample_rate_hz: u32,
    app: AppHandle,
) -> Result<PreflightConvertResult, String> {
    let root = PathBuf::from(&root_dir);
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        convert_preflight_tracks_to_cdj_wav(&root, &path_bufs, max_sample_rate_hz, |cur, tot, file| {
            let _ = app.emit(
                "preflight-progress",
                PreflightProgress {
                    current: cur,
                    total: tot,
                    stage: "converting".to_string(),
                    current_file: file.to_string(),
                },
            );
        })
    })
    .await
    .map_err(|e| format!("Error convirtiendo audio a WAV 24-bit: {e}"))
}

#[tauri::command]
pub async fn clean_usb_junk_cmd(paths: Vec<String>) -> Result<JunkCleanResult, String> {
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || remove_usb_junk_files(&path_bufs))
        .await
        .map_err(|e| format!("Error limpiando archivos basura: {e}"))
}

#[tauri::command]
pub async fn export_preflight_report_cmd(
    default_filename: String,
    content: String,
    extension: String,
) -> Result<Option<String>, String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        let _ = (default_filename, content, extension);
        return Err("Exportación de informe desktop deshabilitada en mobile-lite/Android (pendiente puente SAF).".to_string());
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        let ext = extension.trim_start_matches('.').to_ascii_lowercase();
        let filter_label = if ext == "json" { "JSON Report" } else { "Markdown / Text" };
        let safe_name = dj_libraries::utils::sanitize_filename(if default_filename.trim().is_empty() {
            "preflight_cabina"
        } else {
            default_filename.trim()
        });

        let dest_opt = tauri::async_runtime::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_file_name(format!("{safe_name}.{ext}"))
                .add_filter(filter_label, &[ext.as_str()])
                .save_file()
        })
        .await
        .map_err(|e| format!("Error abriendo diálogo guardar: {e}"))?;

        let Some(dest) = dest_opt else {
            return Ok(None);
        };

        std::fs::write(&dest, content).map_err(|e| format!("No se pudo escribir informe: {e}"))?;
        Ok(Some(dest.display().to_string()))
    }
}

#[tauri::command]
pub fn reveal_in_file_manager_cmd(path: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return Err("En Android usa la vista de archivos OTG integrada.".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let p = PathBuf::from(&path);
        let folder = if p.is_file() {
            p.parent().unwrap_or(&p)
        } else {
            p.as_path()
        };

        #[cfg(target_os = "macos")]
        {
            let mut cmd = std::process::Command::new("open");
            if p.is_file() {
                cmd.arg("-R").arg(&p);
            } else {
                cmd.arg(folder);
            }
            cmd.spawn().map_err(|e| format!("Error abriendo Finder: {e}"))?;
            return Ok(());
        }

        #[cfg(target_os = "windows")]
        {
            let mut cmd = std::process::Command::new("explorer");
            if p.is_file() {
                cmd.arg(format!("/select,{}", p.display()));
            } else {
                cmd.arg(folder);
            }
            cmd.spawn().map_err(|e| format!("Error abriendo Explorador: {e}"))?;
            return Ok(());
        }

        #[cfg(target_os = "linux")]
        {
            std::process::Command::new("xdg-open")
                .arg(folder)
                .spawn()
                .map_err(|e| format!("Error abriendo gestor de archivos: {e}"))?;
            return Ok(());
        }

        #[allow(unreachable_code)]
        Ok(())
    }
}
