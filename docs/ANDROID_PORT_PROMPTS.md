# 📱 Guía y Prompts para Continuar el Port a **Dedupp Mobile (Android + USB OTG)**

Rama de trabajo: **`feature/android-support`**

Este documento contiene prompts listos para copiar y pegar por fases, diseñados para que cualquier colaborador (o agente de código) pueda continuar el desarrollo de **Dedupp Mobile** sin perder contexto técnico.

---

## Estado actual (Etapa 1 completada)

En `feature/android-support` ya quedó preparada la base compilable sin dependencias desktop:
- **`crates/core/Cargo.toml`**: feature `default = ["desktop-audio", "desktop-trash"]` y perfil **`mobile-lite = []`** (desactiva `cpal` y `trash`).
- **`crates/core/src/safe_actions.rs`**: `send_to_trash` deshabilitado en `mobile-lite` / `android`; `execute_with_progress` redirige `EliminationMode::Trash` → `EliminationMode::Quarantine` (`.dedupp_quarantine/`).
- **`crates/core/src/player.rs`**: `cpal` desacoplado tras `#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]`; en `mobile-lite` el backend mantiene la API de comandos sin abrir hilos nativos ni requerir `oboe`/`libc++_shared.so`, delegando la reproducción al `AudioStreamServer` + `<audio>` / WebAudio del WebView.
- **`crates/core/src/preflight.rs` y `crates/dj-libraries/src/lib.rs`**: soporte `#[cfg(target_os = "android")]` en `probe_filesystem_type` (`statfs`) e `is_mount_boundary` (`/storage`, `/storage/emulated`, `/mnt/media_rw`).
- **`gui/src-tauri/Cargo.toml`, `lib.rs`, `studio_commands.rs`, `preflight_commands.rs`, `updater.rs`**: feature **`mobile-lite`** (`default = ["desktop"]`), `rfd` opcional solo para desktop, listado inicial de `/storage` y `/mnt/media_rw` en Android, y soporte `.apk`/`.aab` en `updater::select_asset_for_platform`.
- **`gui/ui/index.html` y `gui/ui/app.js`**: detección explícita de `platform-android` (evita activar estilos/arrastre de macOS en Android WebView).

---

## Etapa 2 — Entorno Android SDK/NDK + Scaffold Tauri v2 (`gen/android`)

> **Objetivo**: Dejar instalado el toolchain Android (`aarch64-linux-android`, SDK, NDK), generar `gui/src-tauri/gen/android` con Tauri v2 y compilar la primera APK arrancable en emulador o móvil físico.

### Prompt para Etapa 2
```text
Estamos trabajando en la rama `feature/android-support` de Dedupp (`/Users/dromang/Music/Ableton/DJ/Dedupp`) para construir **Dedupp Mobile** usando el perfil Cargo `mobile-lite`.

Contexto ya implementado en Etapa 1:
- `crates/core/Cargo.toml` tiene `mobile-lite` (sin `cpal` ni `trash`).
- `gui/src-tauri/Cargo.toml` tiene `mobile-lite = ["dedupp-core/mobile-lite"]` (sin `rfd`).
- `gui/src-tauri/src/lib.rs` ya expone `#[cfg_attr(mobile, tauri::mobile_entry_point)]`.

Tu tarea en esta Etapa 2:
1. Comprueba/instala el toolchain Android en este equipo (usa el plugin/skill `android-cli` si está disponible):
   - Targets Rust: `aarch64-linux-android` (y opcionalmente `x86_64-linux-android` para emulador).
   - Android SDK (`platforms/android-34` o `35`, `build-tools`, `platform-tools`) y **Android NDK** (necesario porque `rusqlite` usa `bundled`).
2. Limpia cualquier warning en `cargo check -p dedupp-gui --no-default-features --features mobile-lite`.
3. Inicializa el proyecto móvil de Tauri v2 (`cd gui && npx @tauri-apps/cli@2.12.5 android init`) generando `gui/src-tauri/gen/android/`.
4. Crea `gui/src-tauri/capabilities/mobile.json` con los permisos necesarios para móvil (sin `window:allow-start-dragging` de desktop) y ajusta `gui/src-tauri/tauri.conf.json` si hace falta `bundle` / `app` para móvil.
5. Verifica que compila una APK debug real con `--no-default-features --features mobile-lite` para `aarch64-linux-android` y prueba a instalarla/lanzarla en un emulador o dispositivo conectado.
6. Documenta en `docs/ANDROID.md` los requisitos exactos de SDK/NDK y comandos usados, sin romper la compilación desktop (`cargo test --workspace`).
```

---

## Etapa 3 — Puente USB OTG (SAF + `ParcelFileDescriptor` + Staging Interno)

> **Objetivo**: Hacer que Dedupp Mobile lea y escriba pendrives DJ reales conectados por USB OTG en Android 11+ (Scoped Storage) a máxima velocidad y sin riesgo de corrupción.

### Prompt para Etapa 3
```text
Seguimos en `feature/android-support` de Dedupp para implementar el núcleo de almacenamiento **USB OTG** en Android (`gui/src-tauri/gen/android/` + `gui/src-tauri/` + `crates/core/`).

Reglas de arquitectura obligatorias para rendimiento y seguridad en OTG:
1. **No** hagas `walkdir` ni `rusqlite` directamente sobre URIs `content://` archivo por archivo vía IPC lento.
2. En el plugin nativo Kotlin (`gui/src-tauri/gen/android/.../OtgSafPlugin.kt`):
   - Implementa selector de volumen/carpeta OTG mediante `Intent.ACTION_OPEN_DOCUMENT_TREE` con persistencia de permisos (`takePersistableUriPermission`).
   - Implementa un **escaneo rápido en una sola pasada** usando `DocumentsContract.buildChildDocumentsUriUsingTree` + cursor de columnas (`DOCUMENT_ID`, `DISPLAY_NAME`, `MIME_TYPE`, `SIZE`, `LAST_MODIFIED`), filtrando directamente audio DJ, `.m3u8/.xml/.nml/.crate` y carpetas `PIONEER/`, `Engine Library/`, `_Serato_/`.
   - Expón apertura de descriptores nativos (`ParcelFileDescriptor.detachFd()`) para que Rust lea cabeceras de audio (tags `lofty`, validación `E-8305` / 32-bit float y decodificación puntual `symphonia` con `File::from_raw_fd`) **sin copiar archivos de 50 MB al teléfono**.
   - Implementa un **Staging Transaccional** en `app_cache_dir/otg_stage/`:
     - Al abrir un USB OTG, sincroniza hacia staging únicamente las bases DJ ligeras (`PIONEER/rekordbox/export.pdb`, `PIONEER/USBANLZ/...`, `Engine Library/Database2/*.db`, `_Serato_/`, playlists).
     - Ejecuta `dj-libraries`, `studio.rs` y `preflight.rs` sobre el staging local rápido.
     - Al confirmar cambios/exportación, escribe de vuelta al árbol SAF del USB OTG de forma segura (con respaldo opcional en `_dj_usb_sync_backup/`).
3. Conecta este puente en `gui/src-tauri/src/` (`pick_usb_directory_cmd`, `list_available_drives`, `scan_usb_studio_cmd`, `run_cabina_preflight_cmd`, `execute_studio_export_cmd`) y en `crates/core` cuando `target_os = "android"`, respetando al 100% los flujos actuales de macOS/Windows/Linux.
4. Añade soporte para que `open_external_url_cmd` en `gui/src-tauri/src/updater.rs` abra URLs externas (como PayPal / GitHub Releases) mediante `Intent.ACTION_VIEW` en Android.
5. Verifica tests en desktop (`cargo test --workspace`) y prueba el flujo completo conectando un USB OTG (o simulando árbol SAF en emulador) cargando `export.pdb` / `m.db`.
```

---

## Etapa 4 — UI Móvil Dedupp Mobile, WebAudio & IA Local Acotada

> **Objetivo**: Adaptar la experiencia visual al móvil/tablet (táctil, rápida y limpia) manteniendo `ES / EN / FR`, reproductor WebAudio sin `cpal` y Auto-CUE IA con consumo controlado.

### Prompt para Etapa 4
```text
Trabajamos en `feature/android-support` de Dedupp sobre `gui/ui/` y `crates/core/src/auto_cues.rs`.

Objetivos de esta Etapa 4 (Perfil Dedupp Mobile Lite):
1. **Concurrencia móvil en IA Local (`crates/core/src/auto_cues.rs` y `audio.rs`)**:
   - Bajo `feature = "mobile-lite"` o `target_os = "android"`, limita el tamaño de lote/hilos de `rayon` (p. ej. 2–3 hilos máx.) en `generate_auto_cues_batch` y `preanalyze_beatgrids_batch` para evitar picos de RAM/batería en móviles al decodificar FLAC/WAV por OTG.
   - En el Limpiador (`scan_directory`), deja el análisis acústico FFT (`analyze_acoustics`) **desactivado por defecto** en `platform-android` (activable manualmente por el usuario o por pista).
2. **Reproductor Lite sin `cpal` (`gui/ui/waveform_deck.js`)**:
   - Cuando `platform-android` esté activo (o `playerStatus.available === false`), usa exclusivamente el stream HTTP Range de `AudioStreamServer` (`stream_url`) con `<audio>` + WebAudio (`GainNode` / `BiquadFilterNode` opcional) sin invocar errores si los comandos `cpal` devuelven modo móvil.
   - Asegúrate de que el tap táctil en Pads A–H, barra de progreso y botones `Play/Pause`, `-15s/+15s` respondan instantáneamente sin hover dependiente de ratón.
3. **Interfaz Responsive & Táctil (`gui/ui/index.html`, `gui/ui/mobile.css`)**:
   - Carga `mobile.css` condicionalmente o mediante `.platform-android` / `@media (max-width: 820px)` para mostrar una **barra de navegación inferior fija** (Limpiador USB, Studio, Pre-Flight, Ajustes) y áreas táctiles ≥ 44px.
   - Oculta en `.platform-android` botones exclusivamente de escritorio (*Abrir Papelera*, *Ver en Finder/Explorador*, *Conversión masiva WAV 24-bit* si se marca como desktop-only, o muestra aviso claro).
   - Añade todas las nuevas cadenas de permisos OTG / modo móvil en `gui/ui/locales/es.js`, `gui/ui/locales/en.js` y `gui/ui/locales/fr.js`.
4. Valida sintaxis con `find gui -name '*.js' -exec node --check {} +` y prueba visualmente en emulador Android tanto en vertical (teléfono) como en horizontal (tablet), verificando layouts con `android layout` / `android screen`.
```

---

## Etapa 5 — CI Multiplataforma Android (`.apk` / `.aab`) y Release

> **Objetivo**: Automatizar la compilación de **Dedupp Mobile** en GitHub Actions junto a macOS, Windows y Linux.

### Prompt para Etapa 5
```text
Estamos cerrando la rama `feature/android-support` de Dedupp.

Tareas de esta Etapa 5:
1. Actualiza `.github/workflows/ci.yml` para añadir un job `build-android` (en `ubuntu-22.04` con Android SDK/NDK, Java 17 y `aarch64-linux-android`):
   - Valida `cargo check -p dedupp-core --no-default-features --features mobile-lite`.
   - Compila la APK release (`npx @tauri-apps/cli@2.12.5 build` o `tauri android build --apk` con `--no-default-features --features mobile-lite`), alineando el nombre del artefacto (`Dedupp_<version>_android_arm64.apk`).
   - Sube el artefacto en workflow runs y adjúntalo a GitHub Releases (soportando también sufijo `-android` en `prepare` al estilo de `-linux`, `-windows`, `-macos`).
2. Configura firma release segura mediante secrets de GitHub Actions (`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEY_ALIAS`, `ANDROID_STORE_PASSWORD`, `ANDROID_KEY_PASSWORD`) con fallback a firma debug/unsigned en PRs sin secrets.
3. Actualiza `README.md`, `CHANGELOG.md` y `docs/ANDROID.md` con instrucciones de instalación de la APK en Android (incluido acceso USB OTG).
4. Ejecuta todos los checks del workspace (`find gui -name '*.js' -exec node --check {} +`, `cargo test --workspace`, `cargo check -p dedupp-gui --no-default-features --features mobile-lite`) antes de hacer merge/release.
```
