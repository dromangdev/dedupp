# Changelog

Todos los cambios notables en este proyecto serán documentados en este archivo.

El formato está basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.0.0/) y este proyecto se adhiere a [Semantic Versioning](https://semver.org/lang/es/).

---

## [0.6.3] - 2026-12-14
### Cambios
- fix(macos): seal universal app bundle with ad-hoc signature and add macOS guide
- feat(studio): add Rekordbox diacritics normalization checkbox
- fix(engine-dj): relink duplicates reliably and add E2E/i18n regression test suite
- ci(release): fall back to PR when main branch protection blocks bot push
- ci(release): automate develop -> main release promotion, version bump, changelog and multiplatform build
- ci: run fast Ubuntu checks on branches/PRs, ignore docs, and reserve heavy multi-OS builds for tags/releases
- Create FUNDING.yml

---

## [0.6.2] - 2026-12-09
### Corregido & Mejorado
- **Compatibilidad total de exportación USB para Pioneer Rekordbox 6 / 7 (`rekordbox_pdb_codec.rs`, `rekordbox_anlz.rs`, `studio.rs`, `preflight.rs`)**:
  - Corrección de estructura binaria de `export.pdb` (cabeceras, punteros de índice/tabla y páginas enlazadas) y `ANLZ0000.DAT`/`.EXT` (`PCOB` Hot Cues y BeatGrid) evitando cierres o avisos de biblioteca USB corrupta al abrir en Rekordbox.
  - Conservación de `/PIONEER/USBANLZ/...` en `analyze_path` dentro de `export.pdb` para que Rekordbox cargue correctamente Hot Cues y BeatGrid desde dispositivos USB en RB 6 y RB 7 (con retrocompatibilidad al leer rutas antiguas en Dedupp y Pre-Flight).
  - Limpieza automática de cachés SQLite previas de Rekordbox 7 Device Library Plus (`exportLibrary.db*`, `exportSyncCore.db*`) en `PIONEER/rekordbox/` tras exportar `export.pdb`, garantizando que RB 7 lea siempre la base actualizada.
- **Pre-análisis PCM de BeatGrid & controles de ajuste manual en Deck VFD (`auto_cues.rs`, `audio.rs`, `studio_commands.rs`, `studio.js`, `waveform_deck.js`, `locales/{es,en,fr}.js`)**:
  - Nuevo botón **Analizar Grid** en Playlist Studio (`preanalyze_studio_tracks_cmd` / `preanalyze_beatgrids_batch`) para pre-analizar BPM exacto y rejilla PCM en paralelo sin sobrescribir BeatGrids existentes de software DJ.
  - Controles manuales de ajuste de BeatGrid en el Deck (`◀ -10 ms`, `1.1`, `▶ +10 ms`, `÷2`, `×2`, con ajuste fino `±1 ms` usando `Shift`) completamente traducidos a `ES / EN / FR`.
- **Reproductor de preescucha sin distorsión (`player.rs`, `waveform_deck.js`, `index.html`)**:
  - Volumen por defecto ajustado al **75%** con curva logarítmica, limitador suave (`soft_limit`) y vúmetro calibrado para evitar recorte en rojo durante la preescucha en Playlist Studio.

---

## [0.6.1] - 2026-12-06
### Añadido & Mejorado
- **Arquitectura Multilenguaje Unificada (`i18n.js`, `locales/{es,en,fr}.js` y atributos declarativos `[data-i18n*]`)**:
  - Centralización de las 671 claves de interfaz en archivos modulares por idioma (`Español`, `English`, `Français`), lista para incorporar nuevos idiomas creando un único archivo de locale.
  - **Detección automática de idioma del sistema (`auto`)** en el primer arranque mediante `navigator.languages` junto con el selector manual en **Ajustes → Idioma**.
  - **Cobertura completa del 100% de la aplicación**: traducidos el asistente **Transferir USB → USB**, **Editor de Metadatos**, **Deck VFD**, controles y tooltips de **Hot Cues / BeatGrid**, mensajes del auto-actualizador, alertas de ejecución y curva Camelot.
- **Backend Rust Localizado (`UiLang` en `decision.rs`, `lib.rs` y `updater.rs`)**:
  - Motivos de selección/descarte en detección de duplicados (`DecisionEngine::with_lang` + `reason_kind` agnóstico al idioma), nombres de unidades y mensajes de actualización/purga adaptados dinámicamente a `ES / EN / FR`.

---

## [0.6.0] - 2026-12-06
### Añadido
- **Nuevo Espacio de Trabajo “Pre-Flight Cabina” (`preflight.rs`, `preflight_commands.rs`, `preflight.css` / `preflight.js`)**:
  - **Auditoría completa de USB pre-actuación con puntuación (0–100)** y diagnóstico por pista según el perfil de cabina elegido: **CDJ-2000NXS2 / XDJ-RX2**, **CDJ-3000 / Opus-Quad**, **Denon Prime / Engine OS** y **Serato / Traktor / Portátil**.
  - **Detección multiplataforma del sistema de archivos del USB** (`FAT32`, `exFAT`, `NTFS`, `HFS+`, `APFS`, etc.) en Linux, macOS y Windows, junto con espacio libre/ocupado y compatibilidad con la cabina destino.
  - **Chequeo por alcance selectivo**: permite auditar todo el USB completo o listas concretas de **Rekordbox (`export.pdb`)**, **Engine DJ (`m.db`)**, **Serato (`.crate`)** y `.m3u8`.
  - **Detección técnica de errores reales en cabina**: decodificación completa de cabecera/stream (`symphonia`) para detectar archivos corruptos o malformados, PCM 32-bit float / `> 48 kHz` o `> 96 kHz` (`E-8305`), ausencia de `USBANLZ`, carátulas pesadas (`> 1.5 MB`), rutas/nombres problemáticos, inspección acústica FFT (falsos lossless, clipping, RMS) y pistas no registradas o rojas en Rekordbox / Engine DJ.
  - **Conversor seguro a WAV 24-bit CDJ (`<= 48 kHz`)** en Rust puro con respaldo previo automático en `_dj_usb_sync_backup/` y conservación de etiquetas DJ (`Artist`, `Title`, `Album`, `Genre`, `BPM`, `Key`, `Year`, `Comment`).
  - **Auto-reparación segura de etiquetas Artista/Título**, limpieza de archivos basura del sistema (`.DS_Store`, `._*`, `Thumbs.db`, etc.), preescucha nativa directa en fila y exportación de informes `.md` y `.json`.
  - **Integración en CLI (`--preflight <PERFIL>`)** compatible con `--no-acoustic`.
  - **Traducción completa `ES / EN / FR`** de todo el módulo Pre-Flight Cabina.

### Mejorado
- **Re-auditoría incremental ultrarrápida tras reparaciones**: al corregir tags o convertir pistas individuales a WAV 24-bit CDJ, únicamente se re-analizan las pistas modificadas y se recalcula el índice de salud sin volver a escanear toda la colección del USB.
- **Maquetación de tabla fija con columnas alineadas** (`Diagnóstico & Solución` y `Acciones`), barra de explicación clara del índice de cabina y anillo de puntuación corregido en WebKitGTK/Linux.

---

## [0.5.0] - 2026-12-04
### Añadido
- **Motor Auto-CUE IA con BeatGrid PCM y Cuantización Estricta (`auto_cues.rs`)**:
  - Detección estructural automática de hasta 8 Hot Cues cronológicos (`A`–`H`, colores estilo Rekordbox) desde los nuevos botones **Auto CUE** (en pista y deck) y **Auto CUE todas** (en playlist), con icono `CUE` + estrellas rojas, sufijo configurable en Ajustes y traducción completa `ES / EN / FR`.
  - **BeatGrid PCM de alta precisión (`500 Hz` / `2 ms`)**: filtro sub-grave `< 115 Hz` para aislar el ataque del bombo, desambiguación automática de inversiones de medio pulso (`+0.5 beat`) frecuentes en bases latinas y sincopadas, calibración por residuo mediano del ataque y ajuste modular cerca de `0.0 s`.
  - **Respeto de BeatGrid DJ existente**: lectura nativa del grid configurado por el DJ en **Engine DJ (`PerformanceData.beatData`)**, **Rekordbox (`ANLZ PQTZ` y XML `<TEMPO>`)** y **Serato (`GEOB:Serato BeatGrid`)**, priorizándolo sobre el análisis PCM y cuantizando los cues sobre el grid exacto.
  - **Segmentación musical beat-a-beat sin difuminado**: clasificación por energía real en cada pulso, filtrado de micro-fills menores de 8 beats, salto de silencios iniciales hasta el primer pulso activo, avance de 1 beat en huecos breves antes de un verso (`snap_drop_exit`) y sustitución automática de antiguos cues `Energy X` junto a cues IA manteniendo los cues manuales del DJ.
- **Sincronización y Escritura de BeatGrid en Exportaciones DJ**:
  - Propaga el BeatGrid detectado en **Engine DJ (`PerformanceData.beatData`)**, **Rekordbox `ANLZ0000.DAT` (`PQTZ`)**, **Rekordbox XML (`<TEMPO>`)** y **Serato ID3 (`GEOB:Serato BeatGrid`)** únicamente cuando la pista no dispone todavía de un grid DJ propio.
- **Visualización de BeatGrid y Rejilla en el Deck VFD (`waveform_deck.js`)**:
  - Superposición de compases y pulsos sobre la onda espectral RGB con etiqueta indicadora del origen activo (`GRID DJ`, `GRID IA` o `GRID ~BPM`).
- **Análisis Acústico Espectral Real con `symphonia` + `rustfft` (`acoustic.rs`)**:
  - Evaluación espectral automática de duplicados para detectar falsos lossless y transcodes con corte de frecuencias (`<= 16.5–18.8 kHz`), recorte digital (*clipping*) y factor de cresta dinámico, integrándolo en el criterio `HighestQuality` del motor de decisión y añadiendo el flag `--no-acoustic` en CLI.
- **Iconos Nativos por Plataforma**:
  - Nuevo icono azul nativo integrado para macOS y aplicación automática del icono naranja en las builds de Linux dentro del workflow CI.

### Corregido & Mejorado
- Corregido el wrap modular de `first_kick_sec` en `build_exact_pcm_beatgrid` para no restablecer la fase a `0.0 s` cuando el primer bombo aparece después del primer compás.
- Añadidos tests de *roundtrip* para lectura/escritura de BeatGrid en Engine DJ (`m.db`) y Serato (`GEOB:Serato BeatGrid`), además de pruebas unitarias para cuantización, reemplazo de cues `Energy` y análisis acústico espectral.

---

## [0.4.1] - 2026-12-02
### Añadido
- **Auto-Actualizador Integrado (`updater.rs`)**: comprobación automática/manual de releases en GitHub, verificación SHA-256 e instalación en 1 clic desde **Ajustes → Actualizaciones**.
- **Gestión Avanzada de Energy Cues**: detección de cues `Energy X`, acciones de limpieza (**⚡ Quitar Energy** / **Limpiar cues**) y modos de exportación configurables (*Solo cues propios*, *Incluir todos*, *8 pads libres*).
- **Builds Universales macOS y Transferencia USB Selectiva**: soporte nativo `universal-apple-darwin` (`arm64` + `x86_64`), lectura/transferencia selectiva USB → USB y barra de progreso con cancelación y registro en vivo.

---

## [0.4.0] - 2026-12-01
### Añadido
- **Playlist Studio & USB (Edición y Sincronización Multi-formato)**:
  - Nuevo espacio de trabajo para explorar playlists y pistas del USB, importar archivos locales o listas externas (`.m3u8`, `.xml`, `.nml`, `.crate`), analizar conflictos (`Update`, `Merge`, `Rename` con backup automático) y exportar copiando los audios una sola vez.
  - Exportación e importación nativa en 6 ecosistemas DJ: **Pioneer Rekordbox (`export.pdb` DeviceSQL + `ANLZ0000.DAT`/`.EXT`)**, **Rekordbox XML**, **Denon Engine DJ (`m.db`)**, **Serato DJ (`database V2` + `.crate`)**, **Traktor Pro (`collection.nml`)**, y **VirtualDJ (`database.xml`) / M3U8**.
  - **Motor Armónico Camelot y Curva Interactiva**: Conversión Camelot (`1A–12B`), ordenación inteligente de setlists (`Orden Armónico`), etiquetas de compatibilidad respecto al Deck (`EXACT`, `REL`, `ADJ`, `SYNC`) y gráfica interactiva BPM/tonalidad con tooltip y clic para preescucha.
- **Sistema Completo de Hot Cues (1–8)**:
  - **8 Pads físicos interactivos** en el Deck VFD + botón `+ Cue aquí` y atajos de teclado (`1–8` marcar/saltar, `Shift + 1–8` borrar).
  - **Banderas interactivas sobre la onda**: arrastrables para ajuste fino de posición y doble clic/botón `✎` para editar nombre, paleta de 8 colores, desplazamiento `±50 ms`, fijado al cursor actual o borrado.
  - Lectura y escritura real en `ANLZ0000.DAT` (`PCOB`/`PCPT`), `ANLZ0000.EXT` (`PCO2`/`PCP2` con nombre UTF-16BE y color RGB), `rekordbox.xml` (`POSITION_MARK`), `collection.nml` (`CUE_V2`), `VirtualDJ/database.xml` (`Poi`), **Engine DJ (`m.db` Engine OS 3.0.2 con `PerformanceData.quickCues`, vistas `PlaylistPath` y triggers oficiales)** y **Serato DJ** (`GEOB:Serato Markers2` y `Serato Markers_` aplicados únicamente sobre las copias de USB).
- **Motor Audio Nativo (`cpal` CoreAudio / WASAPI / ALSA) y DSP en Tiempo Real**:
  - Reproducción nativa multiplataforma con selección de salida audio, Ecualizador de 3 bandas (`LOW/MID/HI`), filtro resonant HPF/LPF, `KEY LOCK`, `LOOP 4B`, auto-BPM y zoom hasta `32×` sobre la onda espectral de 3 bandas.
- **Exportación USB a USB por lotes**:
  - Transferencia directa entre unidades USB o carpetas DJ (por selección, todas completas o filtradas por formato destino), conservando la estructura de carpetas del USB origen, deduplicando audios, con barra de progreso dinámica, registro de eventos en vivo y cancelación cooperativa.
- **Estética nativa macOS Light/Dark & Liquid Glass** (aplicada sobre macOS manteniendo el estilo Solaris Audio Console en Windows y Linux).
- **Onda PCM Real Espectral de 3 Bandas (`symphonia`) y Zoom `1×–8×`**:
  - Decodificación PCM real para `.flac`, `.mp3`, `.wav`, `.aiff`, `.m4a`/`.aac`/`.alac` y `.ogg` en 900 segmentos con picos reales, núcleo RMS y separación frecuencial Low/Mid/High (bajos/kicks en naranja-rojo, medios en verde-turquesa, agudos en azul hielo), con caché en memoria por pista.
  - Zoom `1×`, `2×`, `4×` y `8×` mediante botones o rueda del ratón, tira panorámica superior interactiva en modo zoom, regla de tiempos y tooltip flotante `MM:SS.d`.
- **Rediseño "Solaris Audio Console" y UX**:
  - Nueva estética diurna retro-futurista de alto contraste sobre papel cálido y chasis táctil con módulo VFD de alto contraste, control de volumen integrado, filtro en vivo del setlist y adaptatividad mediante `@container` queries y `View Transitions`.

### Corregido & Mejorado
- **Engine DJ (`m.db`)**: Compatibilidad completa con Engine OS `3.0.2` (`PerformanceData`, `PRAGMA user_version = 4194305`, vistas `PlaylistPath`, triggers nativos, rutas `Track.path` relativas a `Engine Library/`) y escritura SQLite temporal segura frente a errores `attempt to write a readonly database` en unidades FAT32/exFAT (`fskit`).
- **Rekordbox PDB / XML / Traktor / VirtualDJ**: Preservación de rutas Windows/macOS/Linux en `Location`, jerarquías de carpetas, hijos existentes (`TEMPO`, marcas de memoria, `LOUDNESS`) y corrección de `empty_candidate` / guarda de páginas DeviceSQL en `export.pdb`.
- **Coincidencia de pistas y rutas USB**: Validación estricta por extensión/códec, tamaño y duración (±4 s), prevención de pérdida de pistas sin referencia USB y rutas de respaldo alineadas con las ubicaciones reales.
- **Servidor HTTP de preescucha en Tauri**: Búsqueda robusta con lectura incremental de cabeceras, soporte de rangos sufijo (`bytes=-N`) y respuesta estándar `416 Range Not Satisfiable`.

---

## [0.3.0] - 2026-11-15
### Añadido
- **Selector Multi-idioma en Ajustes (i18n)**:
  - Soporte completo para 3 idiomas: Español (🇪🇸), Inglés (🇬🇧) y Francés (🇫🇷).
  - Traducción integral de la interfaz: barra de herramientas, controles, estadísticas, estados vacíos, diálogos de confirmación, modales de Engine DJ y Rekordbox, etiquetas y panel de preferencias.
  - Persistencia de la preferencia de idioma en el almacenamiento local con cambio reactivo instantáneo.

### Corregido & Mejorado
- **Detección de librerías DJ desde subcarpetas**:
  - Tanto Engine DJ (`m.db`) como Pioneer CDJ / Rekordbox (`export.pdb`, `exportExt.pdb`, `exportLibrary.db`) se detectan de forma ascendente desde cualquier subcarpeta seleccionada hasta el punto de montaje del disco.
  - Los botones de mantenimiento *"Limpiar Engine DJ"* y *"Cabina Rekordbox"* ahora se activan automáticamente sin importar qué subdirectorio de música esté seleccionado.
- **Eliminación del botón "Restablecer a raíz"**:
  - Al funcionar la detección de librerías DJ en cualquier subcarpeta, se ha eliminado el botón redundante de restablecer a raíz (`#btn-reset-drive`) para simplificar la interfaz.
- **Texto de purga unificado a "Limpiar colección"**:
  - El botón de confirmación de purga tanto en Engine DJ como en Rekordbox muestra ahora el texto unificado *"Limpiar colección"*.
- **Spinner de progreso en análisis de duplicados**:
  - El indicador de actividad giratorio (`.mac-spinner`) en el panel de progreso ahora se oculta inmediatamente cuando concluye el análisis de duplicados o en caso de cancelación/error.
- **Detección simultánea de librerías duales en USB**:
  - Resuelto el problema por el cual en unidades USB con librerías de Engine DJ y Rekordbox a la vez sólo se reconocía una de ellas.
  - Las unidades de almacenamiento con estructuras de DJ (`Engine Library`, `PIONEER`) tienen ahora prioridad en el desplegable de unidades.

---

## [0.2.0] - 2026-11-15
### Añadido
- **Integración para Cabina Pioneer / Rekordbox (`export.pdb` & `exportExt.pdb`)**:
  - Soporte nativo y seguro para el formato DeviceSQL de pendrives y discos USB exportados para reproductores Pioneer CDJ / XDJ (CDJ-2000NXS2, CDJ-3000, XDJ-XZ, XDJ-RX3, OPUS-QUAD, etc.).
  - Detección precisa de pistas inexistentes en disco que causan el error *"TRACK NOT FOUND"* / *"LOAD ERROR"* en los reproductores de la cabina.
  - Re-vinculación atómica en playlists de Rekordbox: cuando Dedupp elimina o pone en cuarentena un duplicado de menor calidad, las listas de reproducción del USB son actualizadas a nivel de bytes para apuntar al ID de la pista conservada.
  - Purga segura de pistas huérfanas en el USB: actualización de máscaras de bits DeviceSQL y conteos de cabecera de página para que los CDJs ignoren limpiamente las pistas eliminadas sin corromper el árbol de playlists.
  - Copias de seguridad automáticas fechadas (`export.pdb.backup_YYYYMMDD_HHMMSS`) previas a cualquier escritura en el USB.
  - Comprobación en segundo plano de procesos activos (`rekordbox.app`) para prevenir bloqueos o escrituras concurrentes.
  - Interfaz de usuario dedicada: botón de acceso rápido *"Cabina Rekordbox"* en la barra de herramientas con contador dinámico de advertencias, modal de inspección previa con tabla de temas y playlists afectadas, barra de progreso y botón de purga segura.
  - Integración en el modal de deduplicación: opción de sincronizar y revincular automáticamente el USB de Rekordbox al aplicar la limpieza.
  - Integración con el CLI (`dedupp --apply`) para sincronizar `export.pdb` en modo consola.
- **Protección de Cues de Rekordbox en el Core**:
  - El escáner identifica pistas catalogadas en `export.pdb` para protegerlas bajo la política `--protect-cues`.

### Corregido
- **Ventana macOS**: Solucionado el problema que impedía mover la ventana arrastrándola desde la barra superior en macOS (habilitado permiso `core:window:allow-start-dragging` y `core:window:allow-start-resize-dragging` en el sistema de capacidades de Tauri v2, configurado `data-tauri-drag-region="deep"`, ajustado CSS para delegar eventos y añadido manejador programático nativo).

---

## [0.1.0] - 2026-11-15
### Añadido
- **Motor Core de Detección**:
  - Comparación inteligente de audio usando metadatos (`lofty`).
  - Margen de tolerancia de duración (por defecto $\pm 3.5$ segundos) para evitar eliminar mezclas distintas (*Radio Edit* vs *Extended Mix*).
  - Criterio unificado de calidad técnica: Lossless (FLAC, WAV, AIFF, ALAC) > MP3 320 kbps > AAC 256 kbps > MP3 192 kbps > menor bitrate, ponderando frecuencia de muestreo y profundidad de bits.
  - Criterio de desempate automático por versión más reciente (`mtime`).
- **Integración con Software DJ**:
  - **Engine DJ (Denon DJ / Engine OS)**:
    - Detección y mantenimiento directo de pistas huérfanas / rojas en `m.db`.
    - Re-vinculación automática de playlists hacia el tema ganador conservado.
    - Preservación de la lista enlazada secuencial (`nextEntityId`) mediante triggers nativos.
    - Copias de seguridad automáticas fechadas (`m.db.backup_*`) antes de cualquier modificación.
    - Detección en tiempo real de proceso activo para evitar conflictos de escritura.
  - **Serato DJ**: Detección de subcrates (`_Serato_/Subcrates/*.crate`) y marcadores de Cues ID3 (`GEOB:Serato Markers_`).
  - **Rekordbox**: Detección de directorios de exportación USB (`PIONEER/rekordbox`) y parseo de colecciones XML.
- **Interfaz Gráfica de Escritorio (Desktop GUI - Tauri v2)**:
  - Diseño estilo nativo macOS Dark Theme con tipografía San Francisco y controles responsive.
  - Widget interactivo de almacenamiento de unidad (espacio libre, ocupado y cálculo en tiempo real de espacio recuperable).
  - Panel de mantenimiento exclusivo para Engine DJ con vista previa de pistas y playlists afectadas.
  - Modal de confirmación con opciones de destino: Papelera del sistema (agrupados en carpeta fechada) o Cuarentena reversible (`.dedupp_quarantine/` con `manifest.json`).
  - Efectos de sonido configurables con Web Audio API y macOS nativo (Papelera clásica, Vinyl Scratch, Airhorn, Marimba armónica y Arcade Pop).
- **Herramienta CLI**:
  - Binario de terminal `dedupp` con flags para simulación (`--dry-run`), ejecución (`--apply`), selección de criterio y exportación de auditoría en CSV (`--export-csv`).
- **Empaquetado y Distribución**:
  - Instalador autónomo de macOS `.dmg` generado para Apple Silicon (`aarch64`) e incluido en `dist/Dedupp_0.1.0_aarch64.dmg`.
