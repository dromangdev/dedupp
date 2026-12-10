use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::Emitter;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/dromangdev/dedupp/releases/latest";
const GITHUB_RELEASES_LIST_URL: &str =
    "https://api.github.com/repos/dromangdev/dedupp/releases?per_page=10";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub asset_sha256: Option<String>,
    pub can_auto_install: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub pct: u8,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSemver {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next()?.trim();
    if without_build.is_empty() {
        return None;
    }
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p.trim().to_string())),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedSemver {
        major,
        minor,
        patch,
        pre: pre.filter(|p| !p.is_empty()),
    })
}

pub fn is_version_newer(latest: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_semver(latest), parse_semver(current)) else {
        return false;
    };
    match (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (&a.pre, &b.pre) {
            (None, Some(_)) => true, // stable beats prerelease
            (Some(_), None) => false,
            (Some(pa), Some(pb)) => pa > pb,
            (None, None) => false,
        },
    }
}

pub(crate) fn select_asset_for_platform<'a>(
    assets: &'a [GitHubAsset],
    os: &str,
    arch: &str,
    running_appimage: bool,
) -> Option<&'a GitHubAsset> {
    let candidates: Vec<&GitHubAsset> = assets
        .iter()
        .filter(|a| !a.name.to_ascii_lowercase().ends_with(".tar.gz"))
        .collect();

    let pick_by = |preds: &[Box<dyn Fn(&str) -> bool>]| -> Option<&'a GitHubAsset> {
        for pred in preds {
            if let Some(found) = candidates.iter().find(|a| pred(&a.name.to_ascii_lowercase())) {
                return Some(*found);
            }
        }
        None
    };

    match os {
        "macos" => {
            let is_aarch64 = arch == "aarch64" || arch == "arm64";
            let is_x86_64 = arch == "x86_64" || arch == "amd64";
            pick_by(&[
                Box::new(|n| n.ends_with(".dmg") && n.contains("universal")),
                Box::new(move |n| {
                    n.ends_with(".dmg")
                        && is_aarch64
                        && (n.contains("aarch64") || n.contains("arm64"))
                }),
                Box::new(move |n| {
                    n.ends_with(".dmg")
                        && is_x86_64
                        && (n.contains("x64") || n.contains("x86_64") || n.contains("intel"))
                }),
                Box::new(|n| n.ends_with(".dmg")),
            ])
        }
        "windows" => pick_by(&[
            Box::new(|n| n.ends_with("-setup.exe")),
            Box::new(|n| n.ends_with(".exe")),
            Box::new(|n| n.ends_with(".msi")),
        ]),
        "linux" => {
            if running_appimage {
                pick_by(&[
                    Box::new(|n| n.ends_with(".appimage")),
                    Box::new(|n| n.ends_with(".deb")),
                ])
            } else {
                pick_by(&[
                    Box::new(|n| n.ends_with(".deb")),
                    Box::new(|n| n.ends_with(".appimage")),
                ])
            }
        }
        "android" => pick_by(&[
            Box::new(|n| n.ends_with(".apk")),
            Box::new(|n| n.ends_with(".aab")),
        ]),
        _ => None,
    }
}

fn github_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .build()
}

fn fetch_latest_release_sync() -> Result<GitHubRelease, String> {
    let user_agent = format!("Dedupp/{}", env!("CARGO_PKG_VERSION"));
    let agent = github_agent();

    let resp = agent
        .get(GITHUB_LATEST_RELEASE_URL)
        .set("User-Agent", &user_agent)
        .set("Accept", "application/vnd.github+json")
        .call();

    match resp {
        Ok(r) => r
            .into_json::<GitHubRelease>()
            .map_err(|e| format!("Error leyendo respuesta de GitHub: {e}")),
        Err(ureq::Error::Status(404, _)) => {
            let list_resp = agent
                .get(GITHUB_RELEASES_LIST_URL)
                .set("User-Agent", &user_agent)
                .set("Accept", "application/vnd.github+json")
                .call()
                .map_err(|e| format!("No se pudo consultar GitHub Releases: {e}"))?;
            let releases = list_resp
                .into_json::<Vec<GitHubRelease>>()
                .map_err(|e| format!("Error parseando lista de releases: {e}"))?;
            releases
                .into_iter()
                .find(|r| !r.draft && !r.prerelease)
                .ok_or_else(|| "No hay ninguna release pública disponible aún.".to_string())
        }
        Err(e) => Err(format!("No se pudo comprobar si hay actualizaciones: {e}")),
    }
}

fn check_app_update_sync() -> Result<UpdateCheckResult, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let release = fetch_latest_release_sync()?;
    let latest_version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = is_version_newer(&latest_version, &current_version);
    let running_appimage = std::env::var_os("APPIMAGE").is_some();
    let selected = select_asset_for_platform(
        &release.assets,
        std::env::consts::OS,
        std::env::consts::ARCH,
        running_appimage,
    );

    let asset_sha256 = selected
        .and_then(|a| a.digest.as_deref())
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.trim().to_ascii_lowercase());

    Ok(UpdateCheckResult {
        current_version,
        latest_version,
        update_available,
        release_name: release
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| release.tag_name.clone()),
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        published_at: release.published_at.unwrap_or_default(),
        asset_name: selected.map(|a| a.name.clone()),
        asset_url: selected.map(|a| a.browser_download_url.clone()),
        asset_size: selected.map(|a| a.size).unwrap_or(0),
        asset_sha256,
        can_auto_install: selected.is_some(),
    })
}

fn emit_progress(app: &tauri::AppHandle, progress: AppUpdateProgress) {
    let _ = app.emit("app-update-progress", progress);
}

fn download_release_asset(
    app: &tauri::AppHandle,
    url: &str,
    dest_path: &Path,
    expected_size: u64,
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    let user_agent = format!("Dedupp/{}", env!("CARGO_PKG_VERSION"));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(300))
        .build();

    let resp = agent
        .get(url)
        .set("User-Agent", &user_agent)
        .call()
        .map_err(|e| format!("Error descargando actualización: {e}"))?;

    let header_len = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let total_bytes = if expected_size > 0 { expected_size } else { header_len };

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando directorio temporal: {e}"))?;
    }

    let mut out = File::create(dest_path)
        .map_err(|e| format!("No se pudo crear archivo de actualización: {e}"))?;
    let mut reader = resp.into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut hasher = Sha256::new();
    let mut last_emit = Instant::now();
    let mut last_pct = 255u8;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Lectura interrumpida durante la descarga: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Error escribiendo descarga en disco: {e}"))?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        let pct = if total_bytes > 0 {
            ((downloaded * 100) / total_bytes).min(100) as u8
        } else {
            0
        };
        if pct != last_pct || last_emit.elapsed() >= Duration::from_millis(120) {
            last_pct = pct;
            last_emit = Instant::now();
            emit_progress(
                app,
                AppUpdateProgress {
                    stage: "downloading".into(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    pct,
                    message: format!("Descargando actualización ({pct}%)…"),
                },
            );
        }
    }
    out.flush()
        .map_err(|e| format!("Error finalizando escritura en disco: {e}"))?;

    if expected_size > 0 && downloaded != expected_size {
        let _ = fs::remove_file(dest_path);
        return Err(format!(
            "Descarga incompleta ({downloaded} bytes recibidos de {expected_size})."
        ));
    }

    if let Some(expected_hex) = expected_sha256.filter(|s| !s.is_empty()) {
        emit_progress(
            app,
            AppUpdateProgress {
                stage: "verifying".into(),
                downloaded_bytes: downloaded,
                total_bytes,
                pct: 100,
                message: "Verificando integridad SHA-256…".into(),
            },
        );
        let actual_hex: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual_hex != expected_hex {
            let _ = fs::remove_file(dest_path);
            return Err("La verificación SHA-256 del paquete descargado no coincide.".to_string());
        }
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn find_running_app_bundle() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if anc.extension().and_then(|e| e.to_str()) == Some("app") {
                return anc.to_path_buf();
            }
        }
    }
    PathBuf::from("/Applications/Dedupp.app")
}

#[cfg(target_os = "macos")]
fn install_and_relaunch_macos(
    app: &tauri::AppHandle,
    dmg_path: &Path,
) -> Result<String, String> {
    use std::process::{Command, Stdio};

    let target_app = find_running_app_bundle();
    let parent_dir = target_app
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/Applications"));

    let stamp = std::process::id();
    let mount_dir = std::env::temp_dir().join(format!("dedupp_mount_{stamp}"));
    let _ = fs::create_dir_all(&mount_dir);

    emit_progress(
        app,
        AppUpdateProgress {
            stage: "installing".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            pct: 100,
            message: "Montando DMG y preparando la nueva versión…".into(),
        },
    );

    let attach = Command::new("hdiutil")
        .args([
            "attach",
            &dmg_path.to_string_lossy(),
            "-nobrowse",
            "-readonly",
            "-mountpoint",
            &mount_dir.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("No se pudo ejecutar hdiutil: {e}"))?;

    if !attach.status.success() {
        let stderr = String::from_utf8_lossy(&attach.stderr);
        let _ = fs::remove_dir_all(&mount_dir);
        return Err(format!("No se pudo montar el DMG descargado: {stderr}"));
    }

    let source_app = fs::read_dir(&mount_dir)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().and_then(|ext| ext.to_str()) == Some("app"))
        });

    let Some(src_app) = source_app else {
        let _ = Command::new("hdiutil")
            .args(["detach", &mount_dir.to_string_lossy(), "-force"])
            .output();
        let _ = fs::remove_dir_all(&mount_dir);
        return Err("No se encontró Dedupp.app dentro del DMG descargado.".to_string());
    };

    // Always stage inside a writable location first, then try swapping target_app (or ~/Applications if read-only)
    let fallback_user_apps = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join("Applications"));

    let can_write_parent = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(parent_dir.join(format!(".dedupp_write_probe_{stamp}")))
        .map(|f| {
            drop(f);
            let _ = fs::remove_file(parent_dir.join(format!(".dedupp_write_probe_{stamp}")));
            true
        })
        .unwrap_or(false);

    let install_target = if can_write_parent {
        target_app
    } else if let Some(user_apps) = fallback_user_apps {
        let _ = fs::create_dir_all(&user_apps);
        user_apps.join("Dedupp.app")
    } else {
        let _ = Command::new("hdiutil")
            .args(["detach", &mount_dir.to_string_lossy(), "-force"])
            .output();
        return Err(format!(
            "Sin permisos de escritura en '{}'. Arrastra Dedupp.app manualmente desde la carpeta de descargas.",
            parent_dir.display()
        ));
    };

    let install_parent = install_target.parent().unwrap_or(Path::new("/Applications"));
    let staging_app = install_parent.join(format!(".Dedupp.update_{stamp}.app"));
    let backup_app = install_parent.join(format!(".Dedupp.old_{stamp}.app"));
    let _ = fs::remove_dir_all(&staging_app);

    let ditto_out = Command::new("ditto")
        .args([
            &src_app.to_string_lossy().to_string(),
            &staging_app.to_string_lossy().to_string(),
        ])
        .output()
        .map_err(|e| format!("Error ejecutando ditto: {e}"))?;

    let _ = Command::new("hdiutil")
        .args(["detach", &mount_dir.to_string_lossy(), "-force"])
        .output();
    let _ = fs::remove_dir_all(&mount_dir);

    if !ditto_out.status.success() {
        let stderr = String::from_utf8_lossy(&ditto_out.stderr);
        let _ = fs::remove_dir_all(&staging_app);
        return Err(format!("No se pudo copiar la nueva versión: {stderr}"));
    }

    let _ = Command::new("xattr")
        .args(["-cr", &staging_app.to_string_lossy()])
        .output();

    let script_path = std::env::temp_dir().join(format!("dedupp_apply_update_{stamp}.sh"));
    let script_body = format!(
        r#"#!/bin/sh
PID="{pid}"
TARGET="{target}"
STAGING="{staging}"
BACKUP="{backup}"
DMG="{dmg}"
i=0
while kill -0 "$PID" 2>/dev/null && [ "$i" -lt 80 ]; do
  sleep 0.2
  i=$((i + 1))
done
rm -rf "$BACKUP"
if [ -e "$TARGET" ]; then
  mv "$TARGET" "$BACKUP" || exit 1
fi
if mv "$STAGING" "$TARGET"; then
  rm -rf "$BACKUP" "$DMG"
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$TARGET" >/dev/null 2>&1 || true
  open -n "$TARGET"
else
  [ -e "$BACKUP" ] && mv "$BACKUP" "$TARGET"
fi
rm -f "$0"
"#,
        pid = std::process::id(),
        target = install_target.display(),
        staging = staging_app.display(),
        backup = backup_app.display(),
        dmg = dmg_path.display(),
    );

    fs::write(&script_path, script_body)
        .map_err(|e| format!("No se pudo crear script de reemplazo: {e}"))?;

    Command::new("/bin/sh")
        .arg(&script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar el instalador: {e}"))?;

    emit_progress(
        app,
        AppUpdateProgress {
            stage: "restarting".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            pct: 100,
            message: "Reiniciando Dedupp con la nueva versión…".into(),
        },
    );

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        handle.exit(0);
    });

    Ok(format!("Actualizando en {}", install_target.display()))
}

#[cfg(target_os = "windows")]
fn install_and_relaunch_windows(
    app: &tauri::AppHandle,
    installer_path: &Path,
) -> Result<String, String> {
    use std::process::{Command, Stdio};

    let current_exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let is_msi = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("msi"));

    emit_progress(
        app,
        AppUpdateProgress {
            stage: "installing".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            pct: 100,
            message: "Ejecutando instalador silencioso y reiniciando…".into(),
        },
    );

    let pid = std::process::id();
    let batch_path = std::env::temp_dir().join(format!("dedupp_apply_update_{pid}.cmd"));
    let install_cmd = if is_msi {
        format!(
            "msiexec /i \"{}\" /passive /norestart",
            installer_path.display()
        )
    } else {
        format!("\"{}\" /S", installer_path.display())
    };
    let relaunch_cmd = if !current_exe.is_empty() {
        format!("if exist \"{current_exe}\" start \"\" \"{current_exe}\"")
    } else {
        String::new()
    };
    let batch_body = format!(
        "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n{install_cmd}\r\n{relaunch_cmd}\r\ndel /f /q \"{}\" 2>nul\r\ndel /f /q \"%~f0\" 2>nul\r\n",
        installer_path.display()
    );
    fs::write(&batch_path, batch_body)
        .map_err(|e| format!("No se pudo escribir script de actualización: {e}"))?;

    Command::new("cmd")
        .args(["/C", &batch_path.to_string_lossy()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el instalador: {e}"))?;

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        handle.exit(0);
    });

    Ok("Instalando actualización en Windows…".to_string())
}

#[cfg(target_os = "linux")]
fn install_and_relaunch_linux(
    app: &tauri::AppHandle,
    pkg_path: &Path,
) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let pid = std::process::id();
    let ext = pkg_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    emit_progress(
        app,
        AppUpdateProgress {
            stage: "installing".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            pct: 100,
            message: "Instalando paquete y reiniciando Dedupp…".into(),
        },
    );

    if let Some(appimage_target) = std::env::var_os("APPIMAGE").filter(|_| ext == "appimage") {
        let target = PathBuf::from(appimage_target);
        let mut perms = fs::metadata(pkg_path)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(pkg_path, perms).map_err(|e| e.to_string())?;

        let script_path = std::env::temp_dir().join(format!("dedupp_apply_update_{pid}.sh"));
        let script_body = format!(
            "#!/bin/sh\ni=0\nwhile kill -0 {pid} 2>/dev/null && [ $i -lt 60 ]; do sleep 0.2; i=$((i+1)); done\nmv -f \"{}\" \"{}\" && exec \"{}\" &\nrm -f \"$0\"\n",
            pkg_path.display(),
            target.display(),
            target.display(),
        );
        fs::write(&script_path, script_body).map_err(|e| e.to_string())?;
        Command::new("/bin/sh")
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("No se pudo lanzar actualizador AppImage: {e}"))?;

        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            handle.exit(0);
        });
        return Ok(format!("Actualizando AppImage en {}", target.display()));
    }

    if ext == "deb" {
        let status = Command::new("pkexec")
            .args(["dpkg", "-i", &pkg_path.to_string_lossy()])
            .status()
            .map_err(|e| format!("No se pudo ejecutar pkexec dpkg: {e}"))?;
        let _ = fs::remove_file(pkg_path);
        if !status.success() {
            return Err("La instalación del paquete .deb fue cancelada o falló.".to_string());
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            handle.exit(0);
        });
        return Ok("Paquete .deb instalado, reiniciando…".to_string());
    }

    Err(format!(
        "Paquete descargado en '{}'. Ábrelo para completar la instalación.",
        pkg_path.display()
    ))
}

#[tauri::command]
pub async fn get_app_version_cmd() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub async fn check_app_update_cmd(lang: Option<String>) -> Result<UpdateCheckResult, String> {
    let ui_lang = dedupp_core::UiLang::from_opt(lang.as_deref());
    tauri::async_runtime::spawn_blocking(check_app_update_sync)
        .await
        .map_err(|e| match ui_lang {
            dedupp_core::UiLang::En => format!("Error checking updates: {e}"),
            dedupp_core::UiLang::Fr => format!("Erreur vérification mise à jour : {e}"),
            dedupp_core::UiLang::Es => format!("Error comprobando actualización: {e}"),
        })?
}

#[tauri::command]
pub async fn install_app_update_cmd(
    app: tauri::AppHandle,
    lang: Option<String>,
) -> Result<String, String> {
    let ui_lang = dedupp_core::UiLang::from_opt(lang.as_deref());
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        emit_progress(
            &app_clone,
            AppUpdateProgress {
                stage: "checking".into(),
                downloaded_bytes: 0,
                total_bytes: 0,
                pct: 0,
                message: match ui_lang {
                    dedupp_core::UiLang::En => "Checking latest GitHub release…".into(),
                    dedupp_core::UiLang::Fr => "Vérification de la dernière version sur GitHub…".into(),
                    dedupp_core::UiLang::Es => "Consultando última versión en GitHub…".into(),
                },
            },
        );
        let info = check_app_update_sync()?;
        if !info.update_available {
            return Ok(match ui_lang {
                dedupp_core::UiLang::En => format!("Dedupp is already up to date (v{}).", info.current_version),
                dedupp_core::UiLang::Fr => format!("Dedupp est déjà à jour (v{}).", info.current_version),
                dedupp_core::UiLang::Es => format!("Dedupp ya está en su última versión (v{}).", info.current_version),
            });
        }
        let Some(url) = info.asset_url.as_deref() else {
            return Err(match ui_lang {
                dedupp_core::UiLang::En => "A new version is available, but no compatible installer was found for this OS.".to_string(),
                dedupp_core::UiLang::Fr => "Une nouvelle version est disponible, mais aucun installateur compatible n'a été trouvé.".to_string(),
                dedupp_core::UiLang::Es => "Hay una nueva versión disponible, pero no se encontró un instalador compatible para este sistema.".to_string(),
            });
        };
        let filename = info
            .asset_name
            .unwrap_or_else(|| format!("dedupp_update_{}", info.latest_version));
        let dest_path = std::env::temp_dir().join(format!(
            "dedupp_update_{}_{}",
            info.latest_version, filename
        ));
        download_release_asset(
            &app_clone,
            url,
            &dest_path,
            info.asset_size,
            info.asset_sha256.as_deref(),
        )?;

        #[cfg(target_os = "macos")]
        {
            install_and_relaunch_macos(&app_clone, &dest_path)
        }
        #[cfg(target_os = "windows")]
        {
            install_and_relaunch_windows(&app_clone, &dest_path)
        }
        #[cfg(target_os = "linux")]
        {
            install_and_relaunch_linux(&app_clone, &dest_path)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            Err(match ui_lang {
                dedupp_core::UiLang::En => format!("Package downloaded to '{}'. Install it manually.", dest_path.display()),
                dedupp_core::UiLang::Fr => format!("Paquet téléchargé dans « {} ». Installez-le manuellement.", dest_path.display()),
                dedupp_core::UiLang::Es => format!("Paquete descargado en '{}'. Instálalo manualmente.", dest_path.display()),
            })
        }
    })
    .await
    .map_err(|e| match ui_lang {
        dedupp_core::UiLang::En => format!("Error installing update: {e}"),
        dedupp_core::UiLang::Fr => format!("Erreur lors de la mise à jour : {e}"),
        dedupp_core::UiLang::Es => format!("Error ejecutando actualización: {e}"),
    })?
}

#[tauri::command]
pub async fn open_external_url_cmd(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("URL externa no válida.".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("No se pudo abrir el enlace: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map_err(|e| format!("No se pudo abrir el enlace: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("No se pudo abrir el enlace: {e}"))?;
    }
    #[cfg(target_os = "android")]
    {
        return Err("La apertura nativa de enlaces en Android se integrará vía Intent / tauri-plugin-opener en la Etapa 3.".to_string());
    }
    #[cfg(not(target_os = "android"))]
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_version_newer("0.4.1", "0.4.0"));
        assert!(is_version_newer("v0.5.0", "0.4.9"));
        assert!(is_version_newer("0.10.0", "0.4.2"));
        assert!(is_version_newer("1.0.0", "0.99.99"));
        assert!(!is_version_newer("0.4.0", "0.4.0"));
        assert!(!is_version_newer("v0.3.9", "0.4.0"));
        assert!(is_version_newer("0.4.1", "0.4.1-beta.1"));
        assert!(!is_version_newer("0.4.1-beta.1", "0.4.1"));
    }

    #[test]
    fn test_select_asset_for_platform() {
        let assets = vec![
            GitHubAsset {
                name: "dedupp_0.4.1_macos_universal.tar.gz".into(),
                browser_download_url: "https://example.com/cli-mac.tar.gz".into(),
                size: 100,
                digest: None,
            },
            GitHubAsset {
                name: "Dedupp_0.4.1_aarch64.dmg".into(),
                browser_download_url: "https://example.com/arm.dmg".into(),
                size: 200,
                digest: None,
            },
            GitHubAsset {
                name: "Dedupp_0.4.1_universal.dmg".into(),
                browser_download_url: "https://example.com/uni.dmg".into(),
                size: 300,
                digest: Some("sha256:abcdef".into()),
            },
            GitHubAsset {
                name: "Dedupp_0.4.1_x64-setup.exe".into(),
                browser_download_url: "https://example.com/win.exe".into(),
                size: 400,
                digest: None,
            },
            GitHubAsset {
                name: "Dedupp_0.4.1_amd64.deb".into(),
                browser_download_url: "https://example.com/lin.deb".into(),
                size: 500,
                digest: None,
            },
            GitHubAsset {
                name: "Dedupp_0.4.1_amd64.AppImage".into(),
                browser_download_url: "https://example.com/lin.AppImage".into(),
                size: 600,
                digest: None,
            },
        ];

        assert_eq!(
            select_asset_for_platform(&assets, "macos", "aarch64", false)
                .unwrap()
                .name,
            "Dedupp_0.4.1_universal.dmg"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "macos", "x86_64", false)
                .unwrap()
                .name,
            "Dedupp_0.4.1_universal.dmg"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "windows", "x86_64", false)
                .unwrap()
                .name,
            "Dedupp_0.4.1_x64-setup.exe"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "linux", "x86_64", false)
                .unwrap()
                .name,
            "Dedupp_0.4.1_amd64.deb"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "linux", "x86_64", true)
                .unwrap()
                .name,
            "Dedupp_0.4.1_amd64.AppImage"
        );
    }
}
