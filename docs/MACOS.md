# 🍏 Dedupp para macOS — Guía de Instalación y Uso

Esta guía describe la instalación, compatibilidad de arquitecturas y particularidades de **Dedupp** en **macOS** (Apple Silicon **M1–M6** e **Intel**).

---

## 📥 1. Instalación y Descarga

### Instalador Universal (Intel + Apple Silicon en un mismo paquete)
No necesitas instalar Rust, Xcode ni Rosetta 2. Los instaladores oficiales de macOS son **binarios Mach-O Universales (`arm64` + `x86_64`)**:

- **Aplicación de Escritorio (`.dmg`)**: [📦 **`Dedupp_0.6.3_universal.dmg`**](https://github.com/dromangdev/dedupp/releases/download/v0.6.3/Dedupp_0.6.3_universal.dmg)
- **Binario CLI portable (`dedupp`)**: [📦 **`dedupp_0.6.3_macos_universal.tar.gz`**](https://github.com/dromangdev/dedupp/releases/download/v0.6.3/dedupp_0.6.3_macos_universal.tar.gz)

### Compatibilidad Hardware y Sistema
| Arquitectura / Chip | Tipo de ejecución | macOS mínimo |
| :--- | :--- | :--- |
| **Apple Silicon (M1, M2, M3, M4, M5, M6)** (`arm64`) | Nativa (`arm64`), sin Rosetta 2 | macOS 11 Big Sur o superior (incl. Sequoia 15 y Tahoe) |
| **Intel 64-bit** (`x86_64`) | Nativa (`x86_64`) | macOS 10.13 High Sierra o superior |

---

## 🛡️ 2. Primer inicio en macOS Sequoia (15+) / Tahoe (MacBook Air 2024–2025+)

Como **Dedupp** es software libre de código abierto sin certificado comercial de pago de Apple Developer Program, macOS marca el `.dmg` descargado de internet con el atributo de cuarentena (`com.apple.quarantine`).

> [!IMPORTANT]
> A partir de **macOS Sequoia (15)**, Apple eliminó el atajo clásico de *Control + Clic → Abrir* para autorizar aplicaciones no notarizadas. Si tras arrastrar `Dedupp.app` a **Aplicaciones** aparece el aviso *"Apple no puede verificar que Dedupp no contenga software malicioso"*:

### Opción A — Desde Ajustes del Sistema (sin Terminal)
1. Arrastra **Dedupp.app** a tu carpeta **Aplicaciones** e intenta abrirla una vez (cierra el aviso pulsando **OK**).
2. Abre **Ajustes del Sistema → Privacidad y seguridad**.
3. Desplázate hasta el bloque **Seguridad** y pulsa **Abrir igualmente** junto al mensaje de *Dedupp*.
4. Confirma con tu contraseña o Touch ID. Solo se pide la primera vez.

### Opción B — Con un comando en Terminal
Tras copiar `Dedupp.app` a **Aplicaciones**, ejecuta:
```bash
xattr -cr /Applications/Dedupp.app
```
Y abre **Dedupp** normalmente desde Aplicaciones o Spotlight (`Cmd + Espacio`).

> [!TIP]
> Las actualizaciones automáticas desde **Ajustes → Actualizaciones** dentro de la propia app limpian automáticamente el atributo `com.apple.quarantine` al instalar la nueva versión.

---

## 💻 3. Uso de la CLI Universal en macOS

Si prefieres la herramienta de terminal:
```bash
tar -xzvf dedupp_0.6.3_macos_universal.tar.gz
xattr -d com.apple.quarantine ./dedupp 2>/dev/null || true
sudo install -m 755 dedupp /usr/local/bin/
```
Ejemplo en un pendrive DJ montado en `/Volumes/`:
```bash
dedupp /Volumes/MI_USB_DJ
```
