use crate::types::{
    default_cue_color_hex, parse_hex_rgb, rgb_to_hex, BeatGridMarker, StudioCuePoint,
};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default)]
pub struct SeratoTrackInfo {
    pub crates: Vec<String>,
    pub has_serato_geob_cues: bool,
}

pub struct SeratoInspector {
    pub serato_dir: Option<PathBuf>,
}

impl SeratoInspector {
    pub fn new<P: AsRef<Path>>(serato_dir: Option<P>) -> Self {
        Self {
            serato_dir: serato_dir.map(|p| p.as_ref().to_path_buf()),
        }
    }

    /// Lee todos los archivos .crate de la carpeta _Serato_/Subcrates
    pub fn scan_crates(&self) -> HashMap<String, Vec<String>> {
        let mut track_crates: HashMap<String, Vec<String>> = HashMap::new();
        let Some(serato_path) = &self.serato_dir else {
            return track_crates;
        };

        let subcrates_path = serato_path.join("Subcrates");
        if !subcrates_path.is_dir() {
            return track_crates;
        }

        for entry in WalkDir::new(subcrates_path).into_iter().flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("crate") {
                let crate_name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".to_string());

                if let Ok(tracks) = parse_serato_crate(path) {
                    for track_path in tracks {
                        let filename = Path::new(&track_path)
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default();

                        track_crates
                            .entry(track_path.clone())
                            .or_default()
                            .push(crate_name.clone());

                        if !filename.is_empty() {
                            track_crates
                                .entry(filename)
                                .or_default()
                                .push(crate_name.clone());
                        }
                    }
                }
            }
        }

        track_crates
    }
}

/// Parsea un archivo binario `.crate` de Serato desde disco para extraer las rutas de pistas
pub fn parse_serato_crate(crate_path: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut file = File::open(crate_path)?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;
    Ok(parse_serato_crate_bytes(&buffer))
}

/// Parsea bytes de `.crate` (o TLV de Serato) y devuelve rutas relativas normalizadas.
pub fn parse_serato_crate_bytes(buffer: &[u8]) -> Vec<String> {
    let mut tracks = Vec::new();
    let mut cursor = 0;
    while cursor + 8 <= buffer.len() {
        let tag = &buffer[cursor..cursor + 4];
        let len = u32::from_be_bytes([
            buffer[cursor + 4],
            buffer[cursor + 5],
            buffer[cursor + 6],
            buffer[cursor + 7],
        ]) as usize;
        cursor += 8;

        if tag == b"otrk" {
            let end = (cursor + len).min(buffer.len());
            let inner_bytes = &buffer[cursor..end];
            if let Some(track_path) = extract_ptrk(inner_bytes) {
                tracks.push(crate::utils::ensure_usb_relative_path(&track_path));
            }
            cursor = end;
        } else {
            cursor = (cursor + len).min(buffer.len());
        }
    }
    tracks
}

/// Extrae la cadena UTF-16 BE del sub-bloque ptrk
fn extract_ptrk(bytes: &[u8]) -> Option<String> {
    let mut i = 0;
    while i + 8 <= bytes.len() {
        let sub_tag = &bytes[i..i + 4];
        let sub_len = u32::from_be_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
        i += 8;

        if sub_tag == b"ptrk" {
            let end = (i + sub_len).min(bytes.len());
            let str_bytes = &bytes[i..end];
            // Serato escribe la ruta en UTF-16 Big Endian
            let u16_chars: Vec<u16> = str_bytes
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .filter(|&c| c != 0) // quitar null terminator
                .collect();

            if let Ok(decoded) = String::from_utf16(&u16_chars) {
                return Some(decoded.replace('\\', "/"));
            }
        }
        i = (i + sub_len).min(bytes.len());
    }
    None
}

// ============================================================================
// Playlist Studio: Serato Crate & database V2 Writer + Full Parser
// ============================================================================

#[derive(Debug, Clone)]
pub struct SeratoDbTrack {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub bitrate_kbps: Option<u32>,
    pub duration_sec: Option<f64>,
    pub file_size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ParsedSeratoDb {
    pub tracks: Vec<SeratoDbTrack>,
}

#[derive(Debug, Clone)]
pub struct SeratoBuildTrack {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub bitrate_kbps: Option<u32>,
    pub duration_sec: Option<f64>,
    pub file_size: Option<u64>,
}

fn encode_utf16_be(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect()
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&u16s).trim_matches('\0').to_string()
}

fn push_serato_tlv(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
}

fn push_serato_text(out: &mut Vec<u8>, tag: &[u8; 4], value: &str) {
    let encoded = encode_utf16_be(value);
    push_serato_tlv(out, tag, &encoded);
}

const SERATO_CRATE_VRSN: &str = "1.0/Serato ScratchLive Crate";
const SERATO_DB_VRSN: &str = "2.0/Serato ScratchLive Database";

/// Construye un archivo binario `.crate` de Serato compatible con `_Serato_/Subcrates/`.
pub fn build_serato_crate(usb_paths: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    push_serato_text(&mut out, b"vrsn", SERATO_CRATE_VRSN);

    for raw in usb_paths {
        let rel = crate::utils::ensure_usb_relative_path(raw);
        let mut otrk_body = Vec::new();
        push_serato_text(&mut otrk_body, b"ptrk", &rel);
        push_serato_tlv(&mut out, b"otrk", &otrk_body);
    }

    out
}

/// Parsea `_Serato_/database V2` devolviendo las pistas con su ruta relativa y metadatos.
pub fn parse_serato_database_v2(bytes: &[u8]) -> ParsedSeratoDb {
    let mut tracks = Vec::new();
    let mut cursor = 0usize;

    while cursor + 8 <= bytes.len() {
        let tag = &bytes[cursor..cursor + 4];
        let len = u32::from_be_bytes([
            bytes[cursor + 4],
            bytes[cursor + 5],
            bytes[cursor + 6],
            bytes[cursor + 7],
        ]) as usize;
        cursor += 8;
        let end = (cursor + len).min(bytes.len());

        if tag == b"otrk" {
            let inner = &bytes[cursor..end];
            let mut sub = 0usize;
            let mut usb_path = String::new();
            let mut title = String::new();
            let mut artist = String::new();
            let mut album: Option<String> = None;
            let mut genre: Option<String> = None;
            let mut bpm: Option<f64> = None;
            let mut musical_key: Option<String> = None;
            let mut bitrate_kbps: Option<u32> = None;
            let mut duration_sec: Option<f64> = None;
            let mut file_size: Option<u64> = None;

            while sub + 8 <= inner.len() {
                let stag = &inner[sub..sub + 4];
                let slen = u32::from_be_bytes([
                    inner[sub + 4],
                    inner[sub + 5],
                    inner[sub + 6],
                    inner[sub + 7],
                ]) as usize;
                sub += 8;
                let send = (sub + slen).min(inner.len());
                let payload = &inner[sub..send];

                match stag {
                    b"pfil" | b"ptrk" => {
                        if usb_path.is_empty() {
                            usb_path = crate::utils::ensure_usb_relative_path(&decode_utf16_be(payload));
                        }
                    }
                    b"tsng" => title = decode_utf16_be(payload),
                    b"tart" => artist = decode_utf16_be(payload),
                    b"talb" => {
                        let s = decode_utf16_be(payload);
                        if !s.is_empty() {
                            album = Some(s);
                        }
                    }
                    b"tgen" => {
                        let s = decode_utf16_be(payload);
                        if !s.is_empty() {
                            genre = Some(s);
                        }
                    }
                    b"tbpm" => {
                        let s = decode_utf16_be(payload);
                        if let Ok(v) = s.trim().parse::<f64>() {
                            if v > 0.0 {
                                bpm = Some(v);
                            }
                        }
                    }
                    b"tkey" => {
                        let s = decode_utf16_be(payload);
                        if !s.is_empty() {
                            musical_key = Some(s);
                        }
                    }
                    b"usiz" if payload.len() >= 4 => {
                        file_size = Some(u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as u64);
                    }
                    b"ubit" if payload.len() >= 4 => {
                        bitrate_kbps = Some(u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]));
                    }
                    b"utme" if payload.len() >= 4 => {
                        let sec = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                        if sec > 0 {
                            duration_sec = Some(sec as f64);
                        }
                    }
                    _ => {}
                }
                sub = send;
            }

            if !usb_path.is_empty() {
                let fallback_title = usb_path.rsplit('/').next().unwrap_or("Track").to_string();
                tracks.push(SeratoDbTrack {
                    usb_path,
                    title: if title.is_empty() { fallback_title } else { title },
                    artist: if artist.is_empty() {
                        "Unknown Artist".to_string()
                    } else {
                        artist
                    },
                    album,
                    genre,
                    bpm,
                    musical_key,
                    bitrate_kbps,
                    duration_sec,
                    file_size,
                });
            }
        }
        cursor = end;
    }

    ParsedSeratoDb { tracks }
}

/// Construye `_Serato_/database V2` fusionando pistas existentes (si las hay) y nuevas pistas.
pub fn build_serato_database_v2(
    tracks: &[SeratoBuildTrack],
    existing: Option<&ParsedSeratoDb>,
) -> Vec<u8> {
    let mut by_path: std::collections::HashMap<String, SeratoBuildTrack> = std::collections::HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    if let Some(ex) = existing {
        for t in &ex.tracks {
            let rel = crate::utils::ensure_usb_relative_path(&t.usb_path);
            let k = rel.to_ascii_lowercase();
            if seen.insert(k.clone()) {
                order.push(k.clone());
            }
            by_path.insert(
                k,
                SeratoBuildTrack {
                    usb_path: rel,
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: t.album.clone(),
                    genre: t.genre.clone(),
                    bpm: t.bpm,
                    musical_key: t.musical_key.clone(),
                    bitrate_kbps: t.bitrate_kbps,
                    duration_sec: t.duration_sec,
                    file_size: t.file_size,
                },
            );
        }
    }

    for t in tracks {
        let rel = crate::utils::ensure_usb_relative_path(&t.usb_path);
        let k = rel.to_ascii_lowercase();
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        let mut copy = t.clone();
        copy.usb_path = rel;
        by_path.insert(k, copy);
    }

    let mut out = Vec::new();
    push_serato_text(&mut out, b"vrsn", SERATO_DB_VRSN);

    for k in &order {
        let Some(t) = by_path.get(k) else {
            continue;
        };
        let mut inner = Vec::new();
        let ext = t
            .usb_path
            .rsplit('.')
            .next()
            .unwrap_or("mp3")
            .to_ascii_uppercase();
        push_serato_text(&mut inner, b"ttyp", &ext);
        push_serato_text(&mut inner, b"pfil", &t.usb_path);
        push_serato_text(&mut inner, b"tsng", &t.title);
        push_serato_text(&mut inner, b"tart", &t.artist);
        if let Some(alb) = &t.album {
            push_serato_text(&mut inner, b"talb", alb);
        }
        if let Some(gen) = &t.genre {
            push_serato_text(&mut inner, b"tgen", gen);
        }
        if let Some(bpm) = t.bpm.filter(|b| *b > 0.0) {
            push_serato_text(&mut inner, b"tbpm", &format!("{:.0}", bpm.round()));
        }
        if let Some(key) = &t.musical_key {
            push_serato_text(&mut inner, b"tkey", key);
        }
        if let Some(sz) = t.file_size {
            push_serato_tlv(&mut inner, b"usiz", &(sz.min(u32::MAX as u64) as u32).to_be_bytes());
        }
        if let Some(br) = t.bitrate_kbps {
            push_serato_tlv(&mut inner, b"ubit", &br.to_be_bytes());
        }
        if let Some(dur) = t.duration_sec.filter(|d| *d > 0.0) {
            push_serato_tlv(&mut inner, b"utme", &(dur.round() as u32).to_be_bytes());
        }
        push_serato_tlv(&mut out, b"otrk", &inner);
    }

    out
}

fn serato_encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(triple >> 18) & 0x3f] as char);
        out.push(TABLE[(triple >> 12) & 0x3f] as char);
        out.push(if chunk.len() > 1 { TABLE[(triple >> 6) & 0x3f] as char } else { 'A' });
        out.push(if chunk.len() > 2 { TABLE[triple & 0x3f] as char } else { 'A' });
    }
    out
}

fn serato_decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    for chunk in clean.chunks(4) {
        let a = val(chunk[0])?;
        let b = chunk.get(1).copied().and_then(val).unwrap_or(0);
        let c = chunk.get(2).copied().and_then(val);
        let d = chunk.get(3).copied().and_then(val);
        out.push((a << 2) | (b >> 4));
        if let Some(cv) = c {
            out.push((b << 4) | (cv >> 2));
            if let Some(dv) = d {
                out.push((cv << 6) | dv);
            }
        }
    }
    Some(out)
}

fn serato32_encode(plain: [u8; 3]) -> [u8; 4] {
    let [a, b, c] = plain;
    let z = c & 0x7F;
    let y = ((c >> 7) | (b << 1)) & 0x7F;
    let x = ((b >> 6) | (a << 2)) & 0x7F;
    let w = a >> 5;
    [w, x, y, z]
}

fn serato32_decode(enc: [u8; 4]) -> [u8; 3] {
    let [w, x, y, z] = enc;
    let c = (z & 0x7F) | ((y & 0x01) << 7);
    let b = ((y & 0x7F) >> 1) | ((x & 0x03) << 6);
    let a = ((x & 0x7F) >> 2) | ((w & 0x07) << 5);
    [a, b, c]
}

/// Builds the binary payload for an ID3v2 `GEOB` frame with descriptor `Serato Markers2`.
pub fn build_serato_markers2_payload(cues: &[StudioCuePoint]) -> Vec<u8> {
    let mut sorted: Vec<StudioCuePoint> = cues
        .iter()
        .filter(|c| c.slot <= 7 && c.position_sec.is_finite() && c.position_sec >= 0.0)
        .cloned()
        .collect();
    sorted.sort_by_key(|c| c.slot);
    sorted.dedup_by_key(|c| c.slot);

    let mut inner = vec![0x01u8, 0x01u8];
    // Standard COLOR entry (white track row)
    inner.extend_from_slice(b"COLOR\0");
    inner.extend_from_slice(&4u32.to_be_bytes());
    inner.extend_from_slice(&[0x00, 0xff, 0xff, 0xff]);

    for cue in &sorted {
        let time_ms = (cue.position_sec * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32;
        let color_hex = if cue.color.trim().is_empty() {
            default_cue_color_hex(cue.slot)
        } else {
            cue.color.as_str()
        };
        let (r, g, b) = parse_hex_rgb(color_hex);
        let label = if cue.name.trim().is_empty() {
            format!("Cue {}", cue.slot + 1)
        } else {
            cue.name.trim().to_string()
        };

        let mut entry = Vec::with_capacity(14 + label.len());
        entry.push(0x00);
        entry.push(cue.slot);
        entry.extend_from_slice(&time_ms.to_be_bytes());
        entry.push(0x00);
        entry.extend_from_slice(&[r, g, b]);
        entry.extend_from_slice(&[0x00, 0x00]);
        entry.extend_from_slice(label.as_bytes());
        entry.push(0x00);

        inner.extend_from_slice(b"CUE\0");
        inner.extend_from_slice(&(entry.len() as u32).to_be_bytes());
        inner.extend_from_slice(&entry);
    }

    let b64 = serato_encode_base64(&inner);
    let mut wrapped = Vec::with_capacity(2 + b64.len() + 16);
    wrapped.extend_from_slice(&[0x01, 0x01]);
    for (idx, byte) in b64.as_bytes().iter().enumerate() {
        if idx > 0 && idx % 72 == 0 {
            wrapped.push(b'\n');
        }
        wrapped.push(*byte);
    }
    if wrapped.len() < 470 {
        wrapped.resize(470, 0x00);
    }
    wrapped
}

/// Parses hot cues from a `Serato Markers2` `GEOB` frame payload.
pub fn parse_serato_markers2_payload(data: &[u8]) -> Vec<StudioCuePoint> {
    if data.len() < 4 || data[0] != 0x01 || data[1] != 0x01 {
        return Vec::new();
    }
    let b64_end = data[2..]
        .iter()
        .position(|&b| b == 0)
        .map(|p| 2 + p)
        .unwrap_or(data.len());
    let Some(inner) = serato_decode_base64(&data[2..b64_end]) else {
        return Vec::new();
    };
    if inner.len() < 2 || inner[0] != 0x01 || inner[1] != 0x01 {
        return Vec::new();
    }

    let mut cues = Vec::new();
    let mut off = 2usize;
    while off < inner.len() {
        let Some(nul_rel) = inner[off..].iter().position(|&b| b == 0) else {
            break;
        };
        if nul_rel == 0 {
            break;
        }
        let kind = String::from_utf8_lossy(&inner[off..off + nul_rel]).to_string();
        off += nul_rel + 1;
        if off + 4 > inner.len() {
            break;
        }
        let len = u32::from_be_bytes([inner[off], inner[off + 1], inner[off + 2], inner[off + 3]]) as usize;
        off += 4;
        if len == 0 || off + len > inner.len() {
            break;
        }
        let payload = &inner[off..off + len];
        off += len;

        if kind == "CUE" && payload.len() >= 13 {
            let slot = payload[1];
            if slot <= 7 {
                let pos_ms = u32::from_be_bytes([payload[2], payload[3], payload[4], payload[5]]);
                let r = payload[7];
                let g = payload[8];
                let b = payload[9];
                let name_slice = &payload[12..];
                let name_end = name_slice.iter().position(|&x| x == 0).unwrap_or(name_slice.len());
                let name = String::from_utf8_lossy(&name_slice[..name_end]).trim().to_string();
                let color = if r == 0 && g == 0 && b == 0 {
                    default_cue_color_hex(slot).to_string()
                } else {
                    rgb_to_hex(r, g, b)
                };
                cues.push(StudioCuePoint {
                    slot,
                    position_sec: pos_ms as f64 / 1000.0,
                    name,
                    color,
                });
            }
        }
    }
    cues.sort_by_key(|c| c.slot);
    cues.dedup_by_key(|c| c.slot);
    cues
}

/// Builds legacy `Serato Markers_` payload (5 cue slots + 9 loop slots) for broad Serato compatibility.
pub fn build_serato_markers_v1_payload(cues: &[StudioCuePoint]) -> Vec<u8> {
    let mut by_slot: HashMap<u8, &StudioCuePoint> = HashMap::new();
    for cue in cues {
        if cue.slot <= 7 && cue.position_sec.is_finite() && cue.position_sec >= 0.0 {
            by_slot.entry(cue.slot).or_insert(cue);
        }
    }

    let mut out = Vec::with_capacity(2 + 4 + 14 * 22 + 4);
    out.extend_from_slice(&[0x02, 0x05]);
    out.extend_from_slice(&14u32.to_be_bytes());
    for idx in 0..14u8 {
        if idx < 5 {
            if let Some(cue) = by_slot.get(&idx) {
                let ms = (cue.position_sec * 1000.0).round().clamp(0.0, 0x00FF_FFFF as f64) as u32;
                let ms_bytes = ms.to_be_bytes();
                let color_hex = if cue.color.trim().is_empty() {
                    default_cue_color_hex(cue.slot)
                } else {
                    cue.color.as_str()
                };
                let (r, g, b) = parse_hex_rgb(color_hex);
                out.push(0x00); // start set
                out.extend_from_slice(&serato32_encode([ms_bytes[1], ms_bytes[2], ms_bytes[3]]));
                out.push(0x7F); // end unset
                out.extend_from_slice(&[0x7F, 0x7F, 0x7F, 0x7F]);
                out.extend_from_slice(&[0u8; 6]);
                out.extend_from_slice(&serato32_encode([r, g, b]));
                out.push(1); // CUE
                out.push(0); // unlocked
                continue;
            }
        }
        // Empty entry (22 bytes)
        out.push(0x7F);
        out.extend_from_slice(&[0x7F, 0x7F, 0x7F, 0x7F]);
        out.push(0x7F);
        out.extend_from_slice(&[0x7F, 0x7F, 0x7F, 0x7F]);
        out.extend_from_slice(&[0u8; 6]);
        out.extend_from_slice(&[0u8; 4]);
        out.push(if idx < 5 { 0 } else { 3 });
        out.push(0);
    }
    // Track color trailer
    out.extend_from_slice(&[0x00, 0x7f, 0x7f, 0x7f]);
    out
}

/// Fallback parser for legacy `Serato Markers_` payload (slots 0..4).
pub fn parse_serato_markers_v1_payload(data: &[u8]) -> Vec<StudioCuePoint> {
    if data.len() < 6 || data[0] != 0x02 || data[1] != 0x05 {
        return Vec::new();
    }
    let count = u32::from_be_bytes([data[2], data[3], data[4], data[5]]) as usize;
    let mut cues = Vec::new();
    for idx in 0..count.min(8) {
        let base = 6 + idx * 22;
        if base + 22 > data.len() {
            break;
        }
        let e = &data[base..base + 22];
        if e[0] == 0x00 && e[20] == 1 {
            let ms_raw = serato32_decode([e[1], e[2], e[3], e[4]]);
            let pos_ms = u32::from_be_bytes([0, ms_raw[0], ms_raw[1], ms_raw[2]]);
            let [r, g, b] = serato32_decode([e[16], e[17], e[18], e[19]]);
            let slot = idx as u8;
            cues.push(StudioCuePoint {
                slot,
                position_sec: pos_ms as f64 / 1000.0,
                name: format!("Cue {}", slot + 1),
                color: if r == 0 && g == 0 && b == 0 {
                    default_cue_color_hex(slot).to_string()
                } else {
                    rgb_to_hex(r, g, b)
                },
            });
        }
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serato_crate_and_db_v2_roundtrip() {
        let crate_bytes = build_serato_crate(&[
            "Music/Track 1.mp3".into(),
            "Music/Español/Café.flac".into(),
        ]);
        let parsed_paths = parse_serato_crate_bytes(&crate_bytes);
        assert_eq!(
            parsed_paths,
            vec!["Music/Track 1.mp3", "Music/Español/Café.flac"]
        );

        let db_bytes = build_serato_database_v2(
            &[SeratoBuildTrack {
                usb_path: "Music/Track 1.mp3".into(),
                title: "Track 1".into(),
                artist: "Artist A".into(),
                album: Some("EP".into()),
                genre: Some("Techno".into()),
                bpm: Some(134.0),
                musical_key: Some("10A".into()),
                bitrate_kbps: Some(320),
                duration_sec: Some(312.0),
                file_size: Some(12_000_000),
            }],
            None,
        );
        let parsed_db = parse_serato_database_v2(&db_bytes);
        assert_eq!(parsed_db.tracks.len(), 1);
        assert_eq!(parsed_db.tracks[0].title, "Track 1");
        assert_eq!(parsed_db.tracks[0].bpm, Some(134.0));
        assert_eq!(parsed_db.tracks[0].musical_key.as_deref(), Some("10A"));

        let cues = vec![
            StudioCuePoint {
                slot: 0,
                position_sec: 15.25,
                name: "Intro Beat".into(),
                color: "#e8590c".into(),
            },
            StudioCuePoint {
                slot: 6,
                position_sec: 120.75,
                name: "Drop".into(),
                color: "#0c8599".into(),
            },
        ];
        let m2 = build_serato_markers2_payload(&cues);
        let parsed_m2 = parse_serato_markers2_payload(&m2);
        assert_eq!(parsed_m2.len(), 2);
        assert_eq!(parsed_m2[0].name, "Intro Beat");
        assert_eq!(parsed_m2[0].color, "#e8590c");
        assert!((parsed_m2[0].position_sec - 15.25).abs() < 0.002);
        assert_eq!(parsed_m2[1].slot, 6);
        assert_eq!(parsed_m2[1].name, "Drop");

        let m1 = build_serato_markers_v1_payload(&cues);
        let parsed_m1 = parse_serato_markers_v1_payload(&m1);
        assert_eq!(parsed_m1.len(), 1);
        assert_eq!(parsed_m1[0].slot, 0);
        assert!((parsed_m1[0].position_sec - 15.25).abs() < 0.002);

        // Serato BeatGrid GEOB payload test (header 0x01 0x00, count=2, non-terminal + terminal, footer 0x00)
        let mut bg = Vec::new();
        bg.extend_from_slice(&[0x01, 0x00]);
        bg.extend_from_slice(&2u32.to_be_bytes());
        // Marker 0: 0.250s, 32 beats until marker 1 (at 128 BPM => 15.000s => marker 1 at 15.250s)
        bg.extend_from_slice(&0.250f32.to_be_bytes());
        bg.extend_from_slice(&32u32.to_be_bytes());
        // Marker 1 (terminal): 15.250s, BPM 126.0
        bg.extend_from_slice(&15.250f32.to_be_bytes());
        bg.extend_from_slice(&126.0f32.to_be_bytes());
        bg.push(0x00);

        let parsed_bg = parse_serato_beatgrid_payload(&bg);
        assert_eq!(parsed_bg.len(), 2);
        assert!((parsed_bg[0].position_sec - 0.250).abs() < 1e-4);
        assert!((parsed_bg[0].bpm - 128.0).abs() < 0.02);
        assert_eq!(parsed_bg[0].beat_number, 1);
        assert!((parsed_bg[1].position_sec - 15.250).abs() < 1e-4);
        assert!((parsed_bg[1].bpm - 126.0).abs() < 0.02);
        assert_eq!(parsed_bg[1].beat_number, 1);

        let rebuilt_bg = build_serato_beatgrid_payload(&parsed_bg, Some(128.0));
        let roundtrip_bg = parse_serato_beatgrid_payload(&rebuilt_bg);
        assert_eq!(roundtrip_bg.len(), 2);
        assert!((roundtrip_bg[0].position_sec - 0.250).abs() < 1e-4);
        assert!((roundtrip_bg[0].bpm - 128.0).abs() < 0.02);
        assert!((roundtrip_bg[1].position_sec - 15.250).abs() < 1e-4);
        assert!((roundtrip_bg[1].bpm - 126.0).abs() < 0.02);
    }
}

/// Encodes `BeatGridMarker` anchors into a Serato `GEOB` (`Serato BeatGrid`) binary payload.
pub fn build_serato_beatgrid_payload(
    markers: &[BeatGridMarker],
    fallback_bpm: Option<f64>,
) -> Vec<u8> {
    if markers.is_empty() {
        return Vec::new();
    }
    let mut clean: Vec<BeatGridMarker> = markers
        .iter()
        .filter(|m| m.position_sec.is_finite() && m.position_sec >= 0.0)
        .cloned()
        .collect();
    if clean.is_empty() {
        return Vec::new();
    }
    clean.sort_by(|a, b| a.position_sec.partial_cmp(&b.position_sec).unwrap_or(std::cmp::Ordering::Equal));
    clean.dedup_by(|a, b| (a.position_sec - b.position_sec).abs() < 0.002);

    let default_bpm = clean
        .iter()
        .map(|m| m.bpm)
        .find(|b| (20.0..=300.0).contains(b))
        .or_else(|| fallback_bpm.filter(|b| (20.0..=300.0).contains(b)))
        .unwrap_or(120.0);

    // Build sparse anchor list (keep tempo changes or first+last anchor so GEOB stays compact)
    let mut anchors: Vec<(f32, f64)> = Vec::new();
    anchors.push((
        clean[0].position_sec as f32,
        if (20.0..=300.0).contains(&clean[0].bpm) { clean[0].bpm } else { default_bpm },
    ));
    for m in clean.iter().skip(1) {
        let mbpm = if (20.0..=300.0).contains(&m.bpm) { m.bpm } else { default_bpm };
        let prev_bpm = anchors.last().map(|x| x.1).unwrap_or(default_bpm);
        if (mbpm - prev_bpm).abs() > 0.05 && m.position_sec as f32 > anchors.last().unwrap().0 + 0.2 {
            anchors.push((m.position_sec as f32, mbpm));
        }
    }

    let num_markers = anchors.len() as u32;
    let mut out = Vec::with_capacity(7 + anchors.len() * 8);
    out.extend_from_slice(&[0x01, 0x00]);
    out.extend_from_slice(&num_markers.to_be_bytes());
    for i in 0..anchors.len() {
        let (pos, bpm) = anchors[i];
        out.extend_from_slice(&pos.to_be_bytes());
        if i + 1 < anchors.len() {
            let next_pos = anchors[i + 1].0;
            let beats = (((next_pos - pos) as f64) * bpm / 60.0).round().max(1.0) as u32;
            out.extend_from_slice(&beats.to_be_bytes());
        } else {
            out.extend_from_slice(&(bpm as f32).to_be_bytes());
        }
    }
    out.push(0x00);
    out
}

/// Parses Serato `GEOB` (`Serato BeatGrid`) binary payload into `BeatGridMarker` anchors.
pub fn parse_serato_beatgrid_payload(data: &[u8]) -> Vec<BeatGridMarker> {
    if data.len() < 6 || data[0] != 0x01 || data[1] != 0x00 {
        return Vec::new();
    }
    let num_markers = u32::from_be_bytes([data[2], data[3], data[4], data[5]]) as usize;
    if num_markers == 0 || num_markers > 10_000 || 6 + num_markers * 8 > data.len() {
        return Vec::new();
    }

    let mut markers = Vec::with_capacity(num_markers);
    let mut cumulative_beats: u64 = 0;

    for i in 0..num_markers {
        let off = 6 + i * 8;
        let mut pos_sec = f32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
            as f64;
        if !pos_sec.is_finite() {
            return Vec::new();
        }
        let (bpm, delta_beats) = if i + 1 < num_markers {
            let beats_till_next =
                u32::from_be_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]]);
            let next_off = off + 8;
            let next_pos = f32::from_be_bytes([
                data[next_off],
                data[next_off + 1],
                data[next_off + 2],
                data[next_off + 3],
            ]) as f64;
            let dt = next_pos - pos_sec;
            let b = if beats_till_next > 0 && next_pos.is_finite() && dt > 0.001 {
                let raw_bpm = 60.0 * beats_till_next as f64 / dt;
                if (20.0..=300.0).contains(&raw_bpm) {
                    (raw_bpm * 100.0).round() / 100.0
                } else {
                    0.0
                }
            } else {
                0.0
            };
            (b, beats_till_next as u64)
        } else {
            let raw_bpm =
                f32::from_be_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]])
                    as f64;
            let b = if raw_bpm.is_finite() && (20.0..=300.0).contains(&raw_bpm) {
                (raw_bpm * 100.0).round() / 100.0
            } else {
                0.0
            };
            (b, 0)
        };

        let mut beat_idx = cumulative_beats;
        if pos_sec < 0.0 && bpm > 0.0 {
            let spb = 60.0 / bpm;
            let k = (-pos_sec / spb).ceil() as u64;
            let shifted = pos_sec + k as f64 * spb;
            let next_limit = if i + 1 < num_markers {
                let next_off = off + 8;
                f32::from_be_bytes([
                    data[next_off],
                    data[next_off + 1],
                    data[next_off + 2],
                    data[next_off + 3],
                ]) as f64
            } else {
                f64::INFINITY
            };
            if shifted < next_limit {
                pos_sec = shifted.max(0.0);
                beat_idx += k;
            } else {
                cumulative_beats = cumulative_beats.saturating_add(delta_beats);
                continue;
            }
        }
        if pos_sec >= 0.0 {
            markers.push(BeatGridMarker {
                position_sec: pos_sec,
                bpm,
                beat_number: ((beat_idx % 4) + 1) as u8,
            });
        }
        cumulative_beats = cumulative_beats.saturating_add(delta_beats);
    }

    markers
}
