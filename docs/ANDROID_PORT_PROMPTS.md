# 📱 Guía y Prompts para Continuar el Port a **Dedupp Mobile (Android + USB OTG)**

Rama de trabajo: **`feature/android-support`**

Este documento contiene prompts listos para copiar y pegar por fases, diseñados para que cualquier colaborador (o agente de código) pueda continuar el desarrollo de **Dedupp Mobile** sin perder contexto técnico.

---

## Estado actual (Etapas 1 y 2 completadas ✅ — Empezar en la **Etapa 3**)

En `feature/android-support` ya quedaron completadas **tanto la Etapa 1 como la Etapa 2**:

### Lo ya implementado en el repositorio (NO hay que repetirlo)
- **Etapa 1 — Perfil `mobile-lite` y aislamiento multiplataforma**:
  - **`crates/core/Cargo.toml`** y **`gui/src-tauri/Cargo.toml`**: feature **`mobile-lite`** y aislamiento de `cpal`, `trash` y `rfd` bajo `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` (Android nunca descarga ni compila esas dependencias de escritorio).
  - **`crates/core/src/safe_actions.rs`**, **`player.rs`**, **`preflight.rs`** y **`crates/dj-libraries/src/lib.rs`**: `EliminationMode::Trash` redirigido a `Quarantine`, `NativeAudioPlayer` sin `cpal` en móvil, `statfs` y límites de montaje Android (`/storage`, `/storage/emulated`, `/mnt/media_rw`).
  - **`gui/src-tauri/src/{lib,studio_commands,preflight_commands,updater}.rs`**: selectores `rfd` protegidos por `cfg`, detección inicial de `/storage` y `/mnt/media_rw`, soporte `.apk`/`.aab` en `updater.rs`.
  - **`gui/ui/index.html` y `gui/ui/app.js`**: detección explícita de `platform-android`.
- **Etapa 2 — Proyecto Android Tauri v2 (`gen/android/`) y primera APK compilada**:
  - **`gui/src-tauri/gen/android/`**: scaffold completo generado (`compileSdk = 36`, `targetSdk = 35`, `minSdk = 24`, `ndk/27.3.13750724`).
  - **`gui/package.json`**: script `tauri` para que Gradle ejecute `android-studio-script`.
  - **`gui/src-tauri/capabilities/default.json`** (solo desktop) y **`capabilities/mobile.json`** (`android`, `iOS`).
  - **`docs/ANDROID.md`**: requisitos exactos de JDK 17, Rust targets y Android SDK/NDK, además del comando probado para compilar la APK debug ARM64 (`app-universal-debug.apk`).

> [!IMPORTANT]
> **Qué debe hacer el colaborador al clonar `feature/android-support`**:
> 1. **No ejecutar** `tauri android init` ni rehacer la Etapa 2 (ya está en el repo).
> 2. Configurar únicamente su entorno local (JDK 17, Android SDK 35/36, NDK `27.3.13750724` y `rustup target add aarch64-linux-android ...`) siguiendo [ANDROID.md](./ANDROID.md) y comprobar que le compila/arranca la APK en su móvil o emulador.
> 3. **Empezar directamente el desarrollo con el prompt de la Etapa 3** de abajo.

---

## Etapa 2 — Entorno Android SDK/NDK + Scaffold Tauri v2 (`gen/android`) ✅ COMPLETADA

> Ya implementada y verificada en `feature/android-support` (commit `31f6024`, APK debug ARM64 compilada).  
> Únicamente si necesitas regenerar `gen/android/` desde cero o configurar un equipo nuevo, sigue las instrucciones de [ANDROID.md](./ANDROID.md).

---

## Etapa 3 — Puente USB OTG (SAF + `ParcelFileDescriptor` + Staging Interno) ⬅️ SIGUIENTE FASE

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
