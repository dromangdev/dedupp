mod preflight_commands;
mod studio_commands;
mod updater;

use dedupp_core::{
    analyze_duplicate_groups_acoustics, group_duplicates, DecisionEngine, DedupeCriterion,
    DedupeDecision, DiskSpaceInfo, DuplicateGroup, SafeActionExecutor, Scanner, UiLang,
};
use dj_libraries::engine_dj::{
    is_engine_dj_running, EngineCleanupResult, EngineDjDatabase, MissingEngineTrack,
};
use dj_libraries::rekordbox::{
    is_rekordbox_running, RekordboxCleanupResult, RekordboxMissingTrack, RekordboxPdbDatabase,
    RekordboxStatusInfo,
};
use dj_libraries::DetectedLibraries;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[allow(unused_imports)]
use std::path::PathBuf;
use studio_commands::{
    analyze_studio_export_cmd, analyze_usb_to_usb_transfer_cmd, cancel_studio_operation_cmd,
    check_studio_running_apps_cmd, execute_studio_export_cmd, execute_usb_to_usb_transfer_cmd,
    export_standalone_playlist_cmd, generate_playlist_ai_cues_cmd, generate_track_ai_cues_cmd,
    get_track_preview_data_cmd, import_studio_playlist_cmd, inspect_local_audio_files_cmd,
    pick_audio_files_cmd, pick_playlist_file_cmd, pick_usb_directory_cmd, player_get_status_cmd,
    player_list_outputs_cmd, player_load_track_cmd, player_seek_cmd, player_set_output_device_cmd,
    player_set_params_cmd, player_set_playing_cmd, preanalyze_studio_tracks_cmd,
    scan_usb_studio_cmd, StudioState,
};
use preflight_commands::{
    cancel_preflight_cmd, clean_usb_junk_cmd, convert_preflight_tracks_cmd,
    detect_usb_filesystem_cmd, export_preflight_report_cmd, fix_preflight_tags_cmd,
    list_usb_preflight_scopes_cmd, reaudit_preflight_tracks_cmd, recompute_preflight_score_cmd,
    reveal_in_file_manager_cmd, run_cabina_preflight_cmd, PreflightState,
};
use tauri::{DragDropEvent, Emitter, WindowEvent};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatusInfo {
    pub has_engine_dj: bool,
    pub is_running: bool,
    pub db_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveItem {
    pub label: String,
    pub path: String,
    pub is_usb: bool,
    pub disk_space: Option<DiskSpaceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgressPayload {
    pub current: usize,
    pub total: usize,
    pub current_file: String,
    pub percentage: f32,
    pub log_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResultPayload {
    pub total_tracks_found: usize,
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub detected_libraries: DetectedLibraries,
}

/// Comprueba si una carpeta raíz contiene carpetas o índices de software DJ soportado.
fn has_dj_library_folders(path: &Path) -> bool {
    path.join("Engine Library").exists()
        || path.join("PIONEER").exists()
        || path.join("pioneer").exists()
        || path.join("_Serato_").exists()
        || path.join("Traktor").exists()
        || path.join("VirtualDJ").exists()
        || path.join("rekordbox.xml").is_file()
}

#[tauri::command]
fn list_available_drives(lang: Option<String>) -> Vec<DriveItem> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    let lbl_dj = |name: &str, ds: &Option<DiskSpaceInfo>| match (ui_lang, ds) {
        (UiLang::En, Some(d)) => format!("🎧 DJ Drive: {} [{} free of {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::En, None) => format!("🎧 DJ Drive: {}", name),
        (UiLang::Fr, Some(d)) => format!("🎧 Lecteur DJ : {} [{} libres sur {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Fr, None) => format!("🎧 Lecteur DJ : {}", name),
        (UiLang::Es, Some(d)) => format!("🎧 Unidad DJ: {} [{} libres de {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Es, None) => format!("🎧 Unidad DJ: {}", name),
    };
    let lbl_usb = |name: &str, ds: &Option<DiskSpaceInfo>| match (ui_lang, ds) {
        (UiLang::En, Some(d)) => format!("💾 USB / Drive: {} [{} free of {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::En, None) => format!("💾 USB / Drive: {}", name),
        (UiLang::Fr, Some(d)) => format!("💾 USB / Disque : {} [{} libres sur {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Fr, None) => format!("💾 USB / Disque : {}", name),
        (UiLang::Es, Some(d)) => format!("💾 USB / Disco: {} [{} libres de {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Es, None) => format!("💾 USB / Disco: {}", name),
    };
    #[allow(unused_variables)]
    let lbl_main = |name: &str, ds: &Option<DiskSpaceInfo>| match (ui_lang, ds) {
        (UiLang::En, Some(d)) => format!("🖥️ Main Disk ({}) [{} free of {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::En, None) => format!("🖥️ Main Disk ({})", name),
        (UiLang::Fr, Some(d)) => format!("🖥️ Disque Principal ({}) [{} libres sur {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Fr, None) => format!("🖥️ Disque Principal ({})", name),
        (UiLang::Es, Some(d)) => format!("🖥️ Disco Principal ({}) [{} libres de {}]", name, d.free_formatted, d.total_formatted),
        (UiLang::Es, None) => format!("🖥️ Disco Principal ({})", name),
    };
    let mut drives = Vec::new();

    // 1. Detectar unidades montadas en macOS (/Volumes)
    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = std::fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                if name.starts_with('.') || name == "Recovery" {
                    continue;
                }
                let is_root = p == Path::new("/Volumes/Macintosh HD")
                    || std::fs::read_link(&p).map(|dest| dest == Path::new("/")).unwrap_or(false);

                let disk_space = DiskSpaceInfo::from_path(&p);
                let has_dj = !is_root && has_dj_library_folders(&p);
                let label = if is_root {
                    lbl_main(&name, &disk_space)
                } else if has_dj {
                    lbl_dj(&name, &disk_space)
                } else {
                    lbl_usb(&name, &disk_space)
                };

                drives.push(DriveItem {
                    label,
                    path: p.to_string_lossy().to_string(),
                    is_usb: !is_root,
                    disk_space,
                });
            }
        }
    }

    // 2. Detectar unidades en Windows (A:\ a Z:\)
    #[cfg(target_os = "windows")]
    {
        for letter in b'A'..=b'Z' {
            let root_str = format!("{}:\\", letter as char);
            let p = Path::new(&root_str);
            if p.exists() {
                let is_c = letter == b'C';
                let disk_space = DiskSpaceInfo::from_path(p);
                let has_dj = has_dj_library_folders(p);

                let label = if is_c {
                    lbl_main(&root_str, &disk_space)
                } else if has_dj {
                    lbl_dj(&root_str, &disk_space)
                } else {
                    lbl_usb(&root_str, &disk_space)
                };
                drives.push(DriveItem {
                    label,
                    path: root_str,
                    is_usb: !is_c,
                    disk_space,
                });
            }
        }
    }

    // 3. Detectar unidades montadas en Linux (/media, /run/media, /mnt)
    #[cfg(target_os = "linux")]
    {
        let mut scan_dirs = Vec::new();
        if let Ok(user) = std::env::var("USER") {
            scan_dirs.push(PathBuf::from(format!("/media/{}", user)));
            scan_dirs.push(PathBuf::from(format!("/run/media/{}", user)));
        }
        scan_dirs.push(PathBuf::from("/media"));
        scan_dirs.push(PathBuf::from("/mnt"));

        let mut seen_paths = std::collections::HashSet::new();

        for mount_root in scan_dirs {
            if let Ok(entries) = std::fs::read_dir(&mount_root) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && !seen_paths.contains(&p) {
                        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                        if name.starts_with('.') || name == "cdrom" {
                            continue;
                        }

                        seen_paths.insert(p.clone());
                        let disk_space = DiskSpaceInfo::from_path(&p);
                        let has_dj = has_dj_library_folders(&p);

                        let label = if has_dj {
                            lbl_dj(&name, &disk_space)
                        } else {
                            lbl_usb(&name, &disk_space)
                        };

                        drives.push(DriveItem {
                            label,
                            path: p.to_string_lossy().to_string(),
                            is_usb: true,
                            disk_space,
                        });
                    }
                }
            }
        }

        // Agregar también el disco raíz del sistema "/"
        let root_p = Path::new("/");
        let root_space = DiskSpaceInfo::from_path(root_p);
        let root_label = match (ui_lang, &root_space) {
            (UiLang::En, Some(ds)) => format!("🖥️ Root System (/) [{} free of {}]", ds.free_formatted, ds.total_formatted),
            (UiLang::En, None) => "🖥️ Root System (/)".to_string(),
            (UiLang::Fr, Some(ds)) => format!("🖥️ Système Racine (/) [{} libres sur {}]", ds.free_formatted, ds.total_formatted),
            (UiLang::Fr, None) => "🖥️ Système Racine (/)".to_string(),
            (UiLang::Es, Some(ds)) => format!("🖥️ Sistema Raíz (/) [{} libres de {}]", ds.free_formatted, ds.total_formatted),
            (UiLang::Es, None) => "🖥️ Sistema Raíz (/)".to_string(),
        };
        drives.push(DriveItem {
            label: root_label,
            path: "/".to_string(),
            is_usb: false,
            disk_space: root_space,
        });
    }

    // 4. Detectar almacenamiento local y posibles puntos USB OTG en Android
    #[cfg(target_os = "android")]
    {
        let mut seen_android = std::collections::HashSet::new();
        for base in ["/storage", "/mnt/media_rw"] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                    if !p.is_dir() || name.starts_with('.') || name == "self" {
                        continue;
                    }
                    let target = if name == "emulated" && p.join("0").is_dir() {
                        p.join("0")
                    } else {
                        p
                    };
                    if !seen_android.insert(target.clone()) {
                        continue;
                    }
                    let is_internal = name == "emulated";
                    let disk_space = DiskSpaceInfo::from_path(&target);
                    let has_dj = !is_internal && has_dj_library_folders(&target);
                    let display_name = if is_internal {
                        "Android Internal".to_string()
                    } else {
                        name
                    };
                    let label = if is_internal {
                        lbl_main(&display_name, &disk_space)
                    } else if has_dj {
                        lbl_dj(&display_name, &disk_space)
                    } else {
                        lbl_usb(&display_name, &disk_space)
                    };
                    drives.push(DriveItem {
                        label,
                        path: target.to_string_lossy().to_string(),
                        is_usb: !is_internal,
                        disk_space,
                    });
                }
            }
        }
    }

    // 3. Carpeta de Música del usuario (~/Music)
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let music_dir = Path::new(&home).join("Music");
        if music_dir.exists() {
            let disk_space = DiskSpaceInfo::from_path(&music_dir);
            let label = match (ui_lang, &disk_space) {
                (UiLang::En, Some(ds)) => format!("🎵 Music Collection (~/Music) [{} free]", ds.free_formatted),
                (UiLang::En, None) => "🎵 Music Collection (~/Music)".to_string(),
                (UiLang::Fr, Some(ds)) => format!("🎵 Collection Musicale (~/Music) [{} libres]", ds.free_formatted),
                (UiLang::Fr, None) => "🎵 Collection Musicale (~/Music)".to_string(),
                (UiLang::Es, Some(ds)) => format!("🎵 Colección de Música (~/Music) [{} libres]", ds.free_formatted),
                (UiLang::Es, None) => "🎵 Colección de Música (~/Music)".to_string(),
            };
            drives.push(DriveItem {
                label,
                path: music_dir.to_string_lossy().to_string(),
                is_usb: false,
                disk_space,
            });
        }
    }

    // 4. Carpeta de trabajo actual
    if let Ok(cwd) = std::env::current_dir() {
        let name = cwd.file_name().unwrap_or_default().to_string_lossy().to_string();
        let disk_space = DiskSpaceInfo::from_path(&cwd);
        let label = match ui_lang {
            UiLang::En => format!("📂 Working Folder ({})", name),
            UiLang::Fr => format!("📂 Dossier de Travail ({})", name),
            UiLang::Es => format!("📂 Carpeta de Trabajo ({})", name),
        };
        drives.push(DriveItem {
            label,
            path: cwd.to_string_lossy().to_string(),
            is_usb: false,
            disk_space,
        });
    }

    // Priorizar unidades que contengan colecciones DJ y unidades USB
    drives.sort_by_key(|d| {
        let p = Path::new(&d.path);
        let has_dj = has_dj_library_folders(p);
        if has_dj {
            0
        } else if d.is_usb {
            1
        } else {
            2
        }
    });

    drives
}

#[tauri::command]
fn get_disk_usage(path: String) -> Result<DiskSpaceInfo, String> {
    DiskSpaceInfo::from_path(Path::new(&path))
        .ok_or_else(|| format!("No se pudo leer la capacidad de almacenamiento para: {}", path))
}

#[tauri::command]
fn browse_folder(base_path: Option<String>) -> Result<Option<String>, String> {
    #[cfg(not(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios"))))]
    {
        let _ = base_path;
        return Err("Selector de carpeta desktop deshabilitado en mobile-lite/Android (pendiente puente SAF OTG).".to_string());
    }

    #[cfg(all(feature = "desktop", not(target_os = "android"), not(target_os = "ios")))]
    {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Selecciona una carpeta dentro de la unidad seleccionada");

        let base = base_path.as_deref().map(Path::new);

        if let Some(p) = base {
            if p.exists() {
                dialog = dialog.set_directory(p);
            }
        }

        let picked = dialog.pick_folder();

        if let (Some(picked_path), Some(base_p)) = (&picked, base) {
            #[cfg(target_os = "windows")]
            let is_subpath = {
                let p1 = picked_path.to_string_lossy().to_lowercase().replace('/', "\\");
                let mut p2 = base_p.to_string_lossy().to_lowercase().replace('/', "\\");
                if !p2.ends_with('\\') {
                    p2.push('\\');
                }
                p1.starts_with(&p2) || p1 == p2.trim_end_matches('\\')
            };
            #[cfg(not(target_os = "windows"))]
            let is_subpath = picked_path.starts_with(base_p);

            if !is_subpath {
                let unit_name = base_p
                    .file_name()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_else(|| base_p.to_string_lossy());
                return Err(format!(
                    "Has seleccionado una carpeta fuera de la unidad '{}'. Por favor selecciona una carpeta dentro de {}.",
                    unit_name,
                    base_p.display()
                ));
            }
        }

        Ok(picked.map(|p| p.to_string_lossy().to_string()))
    }
}

#[tauri::command]
async fn scan_directory(
    app: tauri::AppHandle,
    path: String,
    tolerance_secs: f64,
    analyze_acoustics: Option<bool>,
) -> Result<ScanResultPayload, String> {
    // Ejecutar en hilo de fondo para no bloquear la interfaz gráfica
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        if !p.exists() {
            return Err(format!("La ruta '{}' no existe.", path));
        }

        let scanner = Scanner::new(p);
        let app_clone = app.clone();

        let (tracks, dj_libs) = scanner.scan(None, move |prog| {
            let percentage = if prog.total > 0 {
                (prog.current as f32 / prog.total as f32) * 100.0
            } else {
                0.0
            };

            let payload = ScanProgressPayload {
                current: prog.current,
                total: prog.total,
                current_file: prog.current_file,
                percentage,
                log_message: prog.log_message,
            };

            let _ = app_clone.emit("scan-progress", &payload);
        });

        let total_tracks_found = tracks.len();
        let mut duplicate_groups = group_duplicates(tracks, tolerance_secs);

        if analyze_acoustics.unwrap_or(true) && !duplicate_groups.is_empty() {
            let app_ac = app.clone();
            analyze_duplicate_groups_acoustics(&mut duplicate_groups, |done, total, file_name| {
                let pct = if total > 0 {
                    (done as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                let log_msg = if done == 0 {
                    Some(format!("✨ Evaluando calidad real con IA en {} archivos duplicados…", total))
                } else {
                    None
                };
                let payload = ScanProgressPayload {
                    current: done,
                    total,
                    current_file: format!("IA Calidad Real: {file_name}"),
                    percentage: pct,
                    log_message: log_msg,
                };
                let _ = app_ac.emit("scan-progress", &payload);
            });
        }

        Ok(ScanResultPayload {
            total_tracks_found,
            duplicate_groups,
            detected_libraries: dj_libs,
        })
    })
    .await
    .map_err(|e| format!("Error en la tarea de escaneo: {}", e))?
}

#[tauri::command]
fn compute_decisions(
    groups: Vec<DuplicateGroup>,
    criterion: String,
    protect_cues: bool,
    lang: Option<String>,
) -> Result<Vec<DedupeDecision>, String> {
    let crit = match criterion.as_str() {
        "latest" => DedupeCriterion::LatestVersion,
        _ => DedupeCriterion::HighestQuality,
    };

    let engine = DecisionEngine::with_lang(crit, protect_cues, UiLang::from_opt(lang.as_deref()));
    let mut decisions = Vec::new();

    for g in &groups {
        if let Some(dec) = engine.decide(g) {
            decisions.push(dec);
        }
    }

    Ok(decisions)
}

#[tauri::command]
async fn apply_quarantine(
    app: tauri::AppHandle,
    root_dir: String,
    decisions: Vec<DedupeDecision>,
    mode: String,
    dry_run: bool,
) -> Result<dedupp_core::ExecutionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let elim_mode = if mode == "trash" {
            dedupp_core::EliminationMode::Trash
        } else {
            dedupp_core::EliminationMode::Quarantine
        };

        let executor = SafeActionExecutor::new(&root_dir, dry_run);
        let app_clone = app.clone();

        executor
            .execute_with_progress(&decisions, elim_mode, move |prog| {
                let _ = app_clone.emit("action-progress", &prog);
            })
            .map_err(|e| format!("Error en la ejecución: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
fn export_csv_report(
    root_dir: String,
    decisions: Vec<DedupeDecision>,
    output_path: String,
    lang: Option<String>,
) -> Result<String, String> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    let executor = SafeActionExecutor::new(&root_dir, true);
    executor
        .export_csv(&decisions, Path::new(&output_path))
        .map_err(|e| format!("CSV export error: {}", e))?;
    Ok(match ui_lang {
        UiLang::En => format!("Report saved successfully to {}", output_path),
        UiLang::Fr => format!("Rapport enregistré dans {}", output_path),
        UiLang::Es => format!("Informe guardado con éxito en {}", output_path),
    })
}

#[tauri::command]
fn open_system_trash() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // 1. Intentar activar Finder y abrir la ventana de la Papelera
        let script = "tell application \"Finder\"\nactivate\nopen trash\nend tell";
        let spawn_res = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .spawn();

        if let Ok(mut child) = spawn_res {
            // Darle hasta 1 segundo para verificar si corrió bien
            match child.wait() {
                Ok(status) if status.success() => return Ok(()),
                _ => {}
            }
        }

        // 2. Fallback: Abrir la carpeta de la papelera con el comando 'open' nativo
        let home = std::env::var("HOME").unwrap_or_else(|_| "/Users/dromang".to_string());
        let trash_path = format!("{}/.Trash", home);
        let _ = std::process::Command::new("open")
            .arg("-a")
            .arg("Finder")
            .arg(&trash_path)
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg("shell:RecycleBinFolder")
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        let opened = std::process::Command::new("xdg-open")
            .arg("trash:///")
            .spawn()
            .is_ok();

        if !opened {
            if let Ok(home) = std::env::var("HOME") {
                let trash_path = format!("{}/.local/share/Trash/files", home);
                let _ = std::process::Command::new("xdg-open")
                    .arg(&trash_path)
                    .spawn();
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        return Err("Android no dispone de papelera de sistema para explorar; usa Cuarentena en el USB.".to_string());
    }
    #[allow(unreachable_code)]
    Ok(())
}

#[tauri::command]
fn play_system_sound(#[allow(unused_variables)] sound_name: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let sound_path = match sound_name.as_str() {
            "trash" => "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/finder/move to trash.aif",
            "empty_trash" => "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/finder/empty trash.aif",
            "pop" => "/System/Library/Sounds/Pop.aiff",
            "hero" => "/System/Library/Sounds/Hero.aiff",
            "funk" => "/System/Library/Sounds/Funk.aiff",
            "glass" => "/System/Library/Sounds/Glass.aiff",
            "tink" => "/System/Library/Sounds/Tink.aiff",
            _ => "",
        };

        if !sound_path.is_empty() && Path::new(sound_path).exists() {
            let _ = std::process::Command::new("afplay")
                .arg(sound_path)
                .spawn();
            return Ok(());
        }
    }
    #[cfg(target_os = "windows")]
    {
        unsafe extern "system" {
            fn MessageBeep(uType: u32) -> i32;
        }
        unsafe {
            MessageBeep(0);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(child) = std::process::Command::new("canberra-gtk-play")
            .args(["-i", "trash-empty"])
            .spawn()
        {
            let _ = child;
            return Ok(());
        }
    }
    Ok(())
}

#[tauri::command]
fn check_engine_status(root_dir: String) -> EngineStatusInfo {
    let p = Path::new(&root_dir);
    let db_opt = EngineDjDatabase::find_in_root(p);
    let has_engine_dj = db_opt.is_some();
    let db_path = db_opt.map(|db| db.db_path.to_string_lossy().to_string());
    let is_running = is_engine_dj_running();

    EngineStatusInfo {
        has_engine_dj,
        is_running,
        db_path,
    }
}

#[tauri::command]
async fn get_engine_missing_tracks(root_dir: String) -> Result<Vec<MissingEngineTrack>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&root_dir);
        let db = EngineDjDatabase::find_in_root(p)
            .ok_or_else(|| format!("No se encontró ninguna base de datos Engine DJ en {}", root_dir))?;

        db.scan_missing_tracks()
            .map_err(|e| format!("Error escaneando pistas de Engine DJ: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
async fn purge_engine_missing_tracks(
    root_dir: String,
    track_ids: Option<Vec<i64>>,
    lang: Option<String>,
) -> Result<EngineCleanupResult, String> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        if is_engine_dj_running() {
            return Err(match ui_lang {
                UiLang::En => "Engine DJ is currently open. Close it completely before purging tracks so the database stays safe.".to_string(),
                UiLang::Fr => "Engine DJ est ouvert. Fermez-le complètement avant de purger les pistes en toute sécurité.".to_string(),
                UiLang::Es => "Engine DJ está abierto en este momento. Ciérralo completamente para poder purgar las pistas de forma segura sin corromper la base de datos.".to_string(),
            });
        }

        let p = Path::new(&root_dir);
        let db = EngineDjDatabase::find_in_root(p)
            .ok_or_else(|| format!("Engine DJ database not found in {}", root_dir))?;

        let ids_to_purge = match track_ids {
            Some(ids) if !ids.is_empty() => ids,
            _ => {
                let missing = db.scan_missing_tracks()
                    .map_err(|e| format!("Error identificando pistas rojas: {}", e))?;
                missing.into_iter().map(|m| m.id).collect()
            }
        };

        db.purge_missing_tracks(&ids_to_purge)
            .map_err(|e| format!("Error al purgar pistas de Engine DJ: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
async fn sync_engine_duplicates(
    root_dir: String,
    decisions: Vec<DedupeDecision>,
    lang: Option<String>,
) -> Result<EngineCleanupResult, String> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        if is_engine_dj_running() {
            return Err(match ui_lang {
                UiLang::En => "Engine DJ is currently open. Close it completely before syncing playlists and tracks.".to_string(),
                UiLang::Fr => "Engine DJ est ouvert. Fermez-le complètement avant de synchroniser les playlists.".to_string(),
                UiLang::Es => "Engine DJ está abierto en este momento. Ciérralo completamente para poder sincronizar las listas y pistas de forma segura.".to_string(),
            });
        }

        let p = Path::new(&root_dir);
        let db = match EngineDjDatabase::find_in_root(p) {
            Some(db) => db,
            None => return Ok(EngineCleanupResult::default()),
        };

        let mut pairs = Vec::new();
        for dec in decisions {
            let win_path = dec.keep.path;
            for discard_item in dec.discard {
                pairs.push((win_path.clone(), discard_item.track.path));
            }
        }

        db.relink_and_purge_duplicates(&pairs)
            .map_err(|e| format!("Error al sincronizar Engine DJ: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
fn check_rekordbox_status(root_dir: String) -> RekordboxStatusInfo {
    let p = Path::new(&root_dir);
    let is_running = is_rekordbox_running();
    if let Some(rkb_db) = RekordboxPdbDatabase::find_in_drive(p) {
        let total_tracks = rkb_db.total_tracks();
        let missing_count = match rkb_db.get_missing_tracks() {
            Ok(m) => m.len(),
            Err(_) => 0,
        };
        RekordboxStatusInfo {
            has_rekordbox: true,
            is_running,
            pdb_path: Some(rkb_db.pdb_path.to_string_lossy().to_string()),
            total_tracks,
            missing_tracks_count: missing_count,
        }
    } else {
        let dj_libs = DetectedLibraries::detect_in_root(p);
        let has_rekordbox = dj_libs.has_rekordbox;
        let pdb_path = dj_libs
            .rekordbox_dir
            .map(|d| d.to_string_lossy().to_string())
            .or_else(|| dj_libs.rekordbox_xml.map(|x| x.to_string_lossy().to_string()));

        RekordboxStatusInfo {
            has_rekordbox,
            is_running,
            pdb_path,
            total_tracks: 0,
            missing_tracks_count: 0,
        }
    }
}

#[tauri::command]
async fn get_rekordbox_missing_tracks(
    root_dir: String,
) -> Result<Vec<RekordboxMissingTrack>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&root_dir);
        let rkb = RekordboxPdbDatabase::find_in_drive(p).ok_or_else(|| {
            format!(
                "No se encontró base de datos Rekordbox (export.pdb) en {}",
                root_dir
            )
        })?;

        rkb.get_missing_tracks()
            .map_err(|e| format!("Error escaneando pistas rojas de Rekordbox: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
async fn purge_rekordbox_missing_tracks(
    root_dir: String,
    track_ids: Option<Vec<u32>>,
    lang: Option<String>,
) -> Result<RekordboxCleanupResult, String> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        if is_rekordbox_running() {
            return Err(match ui_lang {
                UiLang::En => "Rekordbox is currently open. Close it completely before purging booth tracks so export.pdb stays safe.".to_string(),
                UiLang::Fr => "Rekordbox est ouvert. Fermez-le complètement avant de purger la base export.pdb.".to_string(),
                UiLang::Es => "Rekordbox está abierto en este momento. Ciérralo completamente para poder purgar las pistas de forma segura sin corromper la base de datos de cabina.".to_string(),
            });
        }

        let p = Path::new(&root_dir);
        let mut rkb = RekordboxPdbDatabase::find_in_drive(p).ok_or_else(|| {
            format!(
                "No se encontró ninguna base de datos Rekordbox (export.pdb) en {}",
                root_dir
            )
        })?;

        let ids_to_purge = match track_ids {
            Some(ids) if !ids.is_empty() => ids,
            _ => {
                let missing = rkb
                    .get_missing_tracks()
                    .map_err(|e| format!("Error identificando pistas rojas de Rekordbox: {}", e))?;
                missing.into_iter().map(|m| m.id).collect()
            }
        };

        rkb.purge_missing_tracks(&ids_to_purge)
            .map_err(|e| format!("Error al purgar pistas de Rekordbox: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[tauri::command]
async fn sync_rekordbox_duplicates(
    root_dir: String,
    decisions: Vec<DedupeDecision>,
    lang: Option<String>,
) -> Result<RekordboxCleanupResult, String> {
    let ui_lang = UiLang::from_opt(lang.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        if is_rekordbox_running() {
            return Err(match ui_lang {
                UiLang::En => "Rekordbox is currently open. Close it completely before syncing booth playlists.".to_string(),
                UiLang::Fr => "Rekordbox est ouvert. Fermez-le complètement avant de synchroniser les playlists de cabine.".to_string(),
                UiLang::Es => "Rekordbox está abierto en este momento. Ciérralo completamente para poder sincronizar las listas y pistas de cabina de forma segura.".to_string(),
            });
        }

        let p = Path::new(&root_dir);
        let mut rkb = match RekordboxPdbDatabase::find_in_drive(p) {
            Some(db) => db,
            None => return Ok(RekordboxCleanupResult::default()),
        };

        let mut pairs = Vec::new();
        for dec in decisions {
            let win_path = dec.keep.path;
            for discard_item in dec.discard {
                pairs.push((win_path.clone(), discard_item.track.path));
            }
        }

        rkb.relink_and_purge_duplicates(&pairs)
            .map_err(|e| format!("Error al sincronizar Rekordbox: {}", e))
    })
    .await
    .map_err(|e| format!("Error en hilo de fondo: {}", e))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::default().build())
        .manage(StudioState::new())
        .manage(PreflightState::new())
        .setup(|app| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Some(base_cfg) = app.config().app.windows.first() {
                #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
                let mut win_config = base_cfg.clone();
                #[cfg(target_os = "macos")]
                {
                    win_config.transparent = true;
                    win_config.window_effects = Some(tauri::utils::config::WindowEffectsConfig {
                        effects: vec![
                            tauri::window::Effect::LiquidGlassRegular,
                            tauri::window::Effect::UnderWindowBackground,
                        ],
                        state: Some(tauri::window::EffectState::FollowsWindowActiveState),
                        radius: None,
                        color: None,
                        interactive: false,
                    });
                }
                tauri::WebviewWindowBuilder::from_config(app.handle(), &win_config)?.build()?;
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            if let Some(base_cfg) = app.config().app.windows.first() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), base_cfg)?.build()?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let raw_paths: Vec<String> =
                    paths.iter().map(|p| p.display().to_string()).collect();
                let _ = window.emit("studio-files-dropped", raw_paths);
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_available_drives,
            browse_folder,
            scan_directory,
            compute_decisions,
            apply_quarantine,
            export_csv_report,
            open_system_trash,
            get_disk_usage,
            play_system_sound,
            check_engine_status,
            get_engine_missing_tracks,
            purge_engine_missing_tracks,
            sync_engine_duplicates,
            check_rekordbox_status,
            get_rekordbox_missing_tracks,
            purge_rekordbox_missing_tracks,
            sync_rekordbox_duplicates,
            scan_usb_studio_cmd,
            pick_audio_files_cmd,
            inspect_local_audio_files_cmd,
            pick_playlist_file_cmd,
            import_studio_playlist_cmd,
            analyze_studio_export_cmd,
            execute_studio_export_cmd,
            analyze_usb_to_usb_transfer_cmd,
            execute_usb_to_usb_transfer_cmd,
            cancel_studio_operation_cmd,
            pick_usb_directory_cmd,
            player_list_outputs_cmd,
            player_set_output_device_cmd,
            player_load_track_cmd,
            player_set_playing_cmd,
            player_seek_cmd,
            player_set_params_cmd,
            player_get_status_cmd,
            get_track_preview_data_cmd,
            generate_track_ai_cues_cmd,
            generate_playlist_ai_cues_cmd,
            preanalyze_studio_tracks_cmd,
            export_standalone_playlist_cmd,
            check_studio_running_apps_cmd,
            updater::get_app_version_cmd,
            updater::check_app_update_cmd,
            updater::install_app_update_cmd,
            updater::open_external_url_cmd,
            cancel_preflight_cmd,
            detect_usb_filesystem_cmd,
            list_usb_preflight_scopes_cmd,
            run_cabina_preflight_cmd,
            fix_preflight_tags_cmd,
            reaudit_preflight_tracks_cmd,
            recompute_preflight_score_cmd,
            convert_preflight_tracks_cmd,
            clean_usb_junk_cmd,
            export_preflight_report_cmd,
            reveal_in_file_manager_cmd
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_drives() {
        let drives = list_available_drives(None);
        assert!(!drives.is_empty());
    }
}
