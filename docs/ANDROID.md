# 🤖 Dedupp Mobile para Android — Guía de Entorno y Compilación (`mobile-lite`)

Esta guía documenta la configuración del entorno y los comandos para compilar **Dedupp Mobile** en la rama `feature/android-support`.

---

## 1. Requisitos del Entorno

- **Rust Toolchain** con targets Android instalados:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
  ```
- **JDK 17** (por ejemplo Eclipse Temurin 17 en `~/Library/Java/JavaVirtualMachines/jdk-17.../Contents/Home`).
- **Node.js ≥ 20** y `npm` / `npx` (`@tauri-apps/cli@2.12.5` invocado mediante [package.json](../gui/package.json)).
- **Android SDK & NDK** (instalables con `android` CLI o Android Studio):
  - `platform-tools`
  - `platforms/android-35` y `platforms/android-36` (`compileSdk = 36` requerido por `tauri-android` 2.12.5, `targetSdk = 35`, `minSdk = 24`)
  - `build-tools/36.0.0`
  - `ndk/27.3.13750724` (necesario para compilar `rusqlite` `bundled` y `libapp_lib.so`)

---

## 2. Arquitectura `mobile-lite` en Cargo

- **`crates/core/Cargo.toml`**:
  - `default = ["desktop-audio", "desktop-trash"]`
  - `mobile-lite = []`
  - `cpal` y `trash` quedan declarados bajo `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]`, por lo que **nunca se compilan para Android** (el reproductor en móvil usa el `AudioStreamServer` local + `<audio>` / WebAudio del WebView y la limpieza usa Cuarentena en el propio USB).
- **`gui/src-tauri/Cargo.toml`**:
  - `default = ["desktop"]`
  - `mobile-lite = ["dedupp-core/mobile-lite"]`
  - `rfd` queda restringido a escritorio (`not(any(target_os = "android", target_os = "ios"))`).
- **Permisos Tauri v2 (`capabilities/`)**:
  - [default.json](../gui/src-tauri/capabilities/default.json) restringido a `["linux", "macOS", "windows"]`.
  - [mobile.json](../gui/src-tauri/capabilities/mobile.json) activo para `["android", "iOS"]`.

---

## 3. Compilar la APK (ARM64)

Desde `gui/` con las variables de entorno configuradas:

```bash
export JAVA_HOME="$(/usr/libexec/java_home -v 17)"
export ANDROID_HOME="$HOME/Library/Android/sdk"
export NDK_HOME="$ANDROID_HOME/ndk/27.3.13750724"
export PATH="$JAVA_HOME/bin:$HOME/.local/bin:$ANDROID_HOME/platform-tools:$PATH"

cd gui
npx -y @tauri-apps/cli@2.12.5 android build --debug --apk --target aarch64 --features mobile-lite --ci
```

La APK generada se guarda en:
- `gui/src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`

---

## 4. Verificación rápida sin Android NDK (en escritorio)

```bash
cargo check -p dedupp-core --no-default-features --features mobile-lite
cargo check -p dedupp-gui --no-default-features --features mobile-lite
cargo test --workspace
```

---

## 5. Próximas Etapas
Consulta [ANDROID_PORT_PROMPTS.md](./ANDROID_PORT_PROMPTS.md) para continuar con:
- **Etapa 3**: Puente **USB OTG** (SAF `ACTION_OPEN_DOCUMENT_TREE` + `ParcelFileDescriptor` + staging interno).
- **Etapa 4**: UI móvil táctil (`platform-android` / `mobile.css`), WebAudio e IA local acotada.
- **Etapa 5**: Pipeline CI/CD en `.github/workflows/ci.yml` para `.apk` / `.aab`.
