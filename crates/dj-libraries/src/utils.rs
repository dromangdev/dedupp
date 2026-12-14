use crate::types::{StudioTrack, StudioTrackRef};
use std::time::{SystemTime, UNIX_EPOCH};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "aif", "aiff", "flac", "m4a", "mp4", "opus", "aac", "ogg", "alac",
];

#[inline]
fn is_combining_diacritic(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    )
}

#[inline]
fn transliterate_diacritic_char(ch: char) -> Option<&'static str> {
    Some(match ch {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'Ǎ' | 'Ȁ' | 'Ȃ' => "A",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' => "a",
        'Æ' | 'Ǣ' => "AE",
        'æ' | 'ǣ' => "ae",
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'Ð' | 'Ď' | 'Đ' => "D",
        'ð' | 'ď' | 'đ' => "d",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'Ȅ' | 'Ȇ' => "E",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' => "e",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'Ǧ' => "G",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'ǧ' => "g",
        'Ĥ' | 'Ħ' => "H",
        'ĥ' | 'ħ' => "h",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'Ǐ' | 'Ȉ' | 'Ȋ' => "I",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' => "i",
        'Ĳ' => "IJ",
        'ĳ' => "ij",
        'Ĵ' => "J",
        'ĵ' => "j",
        'Ķ' | 'Ǩ' => "K",
        'ķ' | 'ǩ' => "k",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => "L",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'Ơ' | 'Ǒ' | 'Ȍ' | 'Ȏ' => "O",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ȍ' | 'ȏ' => "o",
        'Œ' => "OE",
        'œ' => "oe",
        'Ŕ' | 'Ŗ' | 'Ř' | 'Ȑ' | 'Ȓ' => "R",
        'ŕ' | 'ŗ' | 'ř' | 'ȑ' | 'ȓ' => "r",
        'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'Ș' => "S",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ẞ' => "SS",
        'Ţ' | 'Ť' | 'Ŧ' | 'Ț' => "T",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'Þ' => "TH",
        'þ' => "th",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ư' | 'Ǔ' | 'Ȕ' | 'Ȗ' => {
            "U"
        }
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ȕ' | 'ȗ' => {
            "u"
        }
        'Ŵ' => "W",
        'ŵ' => "w",
        'Ý' | 'Ÿ' | 'Ŷ' => "Y",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'Ź' | 'Ż' | 'Ž' => "Z",
        'ź' | 'ż' | 'ž' => "z",
        '\u{2018}' | '\u{2019}' | '\u{02BC}' | '\u{00B4}' | '\u{2032}' => "'",
        '\u{201C}' | '\u{201D}' | '\u{2033}' => "\"",
        '\u{2013}' | '\u{2014}' | '\u{2212}' => "-",
        '\u{00A0}' | '\u{2007}' | '\u{202F}' => " ",
        '\u{00A1}' => "!",
        '\u{00BF}' => "?",
        _ => return None,
    })
}

/// Strips combining marks and transliterates Latin diacritics into plain ASCII characters
/// for legacy and modern Pioneer Rekordbox / CDJ / XDJ hardware compatibility.
pub fn normalize_rekordbox_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if is_combining_diacritic(ch) {
            continue;
        }
        if let Some(repl) = transliterate_diacritic_char(ch) {
            out.push_str(repl);
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn sanitize_filename_with_options(name: &str, strip_diacritics: bool) -> String {
    let source = if strip_diacritics {
        normalize_rekordbox_diacritics(name)
    } else {
        name.to_string()
    };
    let mut out = String::with_capacity(source.len());
    let mut prev_space = false;
    for ch in source.chars() {
        let mapped = match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) <= 0x1f => '_',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_filename(name: &str) -> String {
    sanitize_filename_with_options(name, false)
}

pub fn sanitize_folder_segment_with_options(name: &str, strip_diacritics: bool) -> String {
    let clean = sanitize_filename_with_options(name, strip_diacritics);
    let trimmed = clean.trim_end_matches('.');
    if trimmed.is_empty() {
        "Unknown".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_folder_segment(name: &str) -> String {
    sanitize_folder_segment_with_options(name, false)
}

pub fn normalize_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut prev_space = false;
    for ch in value.trim().to_lowercase().chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

pub fn strip_extension(filename: &str) -> String {
    match filename.rfind('.') {
        Some(idx) if idx > 0 => filename[..idx].to_string(),
        _ => filename.to_string(),
    }
}

pub fn get_basename(file_path: &str) -> String {
    let normalized = file_path.replace('\\', "/");
    match normalized.rfind('/') {
        Some(idx) => normalized[idx + 1..].to_string(),
        None => normalized,
    }
}

pub fn get_extension(filename: &str) -> String {
    let base = get_basename(filename);
    match base.rfind('.') {
        Some(idx) => base[idx + 1..].to_lowercase(),
        None => String::new(),
    }
}

pub fn is_audio_filename(filename: &str) -> bool {
    let base = get_basename(filename);
    if base.is_empty() || base.starts_with("._") || base.starts_with('.') {
        return false;
    }
    let ext = get_extension(&base);
    AUDIO_EXTENSIONS.contains(&ext.as_str())
}

pub fn normalize_relative_path(p: &str) -> String {
    let replaced = p.replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if let Some(last) = out.last() {
                if *last != ".." {
                    out.pop();
                    continue;
                }
            }
            continue;
        }
        out.push(part);
    }
    out.join("/")
}

pub fn normalize_path_separators(p: &str) -> String {
    p.trim().replace('\\', "/")
}

pub fn ensure_usb_relative_path(p: &str) -> String {
    let mut cleaned = normalize_path_separators(p);
    let bytes = cleaned.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/' {
        cleaned = cleaned[3..].to_string();
    }
    normalize_relative_path(cleaned.trim_start_matches('/'))
}

pub fn resolve_path_from_base(base_dir: &str, relative_path: &str) -> String {
    let clean_rel = relative_path.replace('\\', "/");
    if let Some(stripped) = clean_rel.strip_prefix('/') {
        return normalize_relative_path(stripped);
    }
    if base_dir.is_empty() {
        return normalize_relative_path(&clean_rel);
    }
    normalize_relative_path(&format!("{base_dir}/{clean_rel}"))
}

pub fn parse_artist_title_from_filename(filename: &str) -> (String, String) {
    let base = get_basename(filename);
    let stem = strip_extension(&base).replace('_', " ");
    let stem = stem.trim();
    if let Some(sep_idx) = stem.find(" - ") {
        let artist = stem[..sep_idx].trim();
        let title = stem[sep_idx + 3..].trim();
        return (
            if artist.is_empty() {
                "Desconocido".to_string()
            } else {
                artist.to_string()
            },
            if title.is_empty() {
                stem.to_string()
            } else {
                title.to_string()
            },
        );
    }
    (
        "Desconocido".to_string(),
        if stem.is_empty() {
            filename.to_string()
        } else {
            stem.to_string()
        },
    )
}

pub fn build_track_match_key(
    filename: &str,
    file_size: Option<u64>,
    artist: Option<&str>,
    title: Option<&str>,
) -> String {
    let base = normalize_text(&get_basename(filename));
    if let Some(sz) = file_size {
        if sz > 0 {
            return format!("fn:{base}|sz:{sz}");
        }
    }
    let art = normalize_text(artist.unwrap_or(""));
    let tit = normalize_text(title.unwrap_or(""));
    if !art.is_empty() && !tit.is_empty() && art != "desconocido" && art != "unknown" {
        return format!("at:{art}::{tit}");
    }
    format!("fn:{base}")
}

pub trait TrackComparable {
    fn cmp_filename(&self) -> &str;
    fn cmp_file_size(&self) -> u64;
    fn cmp_artist(&self) -> &str;
    fn cmp_title(&self) -> &str;
    fn cmp_usb_path(&self) -> Option<&str>;
    fn cmp_duration_sec(&self) -> u32;
}

impl TrackComparable for StudioTrack {
    fn cmp_filename(&self) -> &str {
        &self.filename
    }
    fn cmp_file_size(&self) -> u64 {
        self.file_size
    }
    fn cmp_artist(&self) -> &str {
        &self.artist
    }
    fn cmp_title(&self) -> &str {
        &self.title
    }
    fn cmp_usb_path(&self) -> Option<&str> {
        self.usb_relative_path.as_deref()
    }
    fn cmp_duration_sec(&self) -> u32 {
        self.duration_sec
    }
}

impl TrackComparable for StudioTrackRef {
    fn cmp_filename(&self) -> &str {
        &self.filename
    }
    fn cmp_file_size(&self) -> u64 {
        self.file_size.unwrap_or(0)
    }
    fn cmp_artist(&self) -> &str {
        &self.artist
    }
    fn cmp_title(&self) -> &str {
        &self.title
    }
    fn cmp_usb_path(&self) -> Option<&str> {
        if self.usb_relative_path.is_empty() {
            None
        } else {
            Some(&self.usb_relative_path)
        }
    }
    fn cmp_duration_sec(&self) -> u32 {
        self.duration_sec
    }
}

pub fn tracks_are_equivalent<A: TrackComparable, B: TrackComparable>(a: &A, b: &B) -> bool {
    let path_a = a
        .cmp_usb_path()
        .map(|p| normalize_relative_path(p).to_lowercase())
        .unwrap_or_default();
    let path_b = b
        .cmp_usb_path()
        .map(|p| normalize_relative_path(p).to_lowercase())
        .unwrap_or_default();
    if !path_a.is_empty() && !path_b.is_empty() && path_a == path_b {
        return true;
    }

    let fn_a = normalize_text(&get_basename(a.cmp_filename()));
    let fn_b = normalize_text(&get_basename(b.cmp_filename()));
    let sa = a.cmp_file_size();
    let sb = b.cmp_file_size();
    if !fn_a.is_empty() && !fn_b.is_empty() && fn_a == fn_b {
        if sa > 0 && sb > 0 {
            return sa == sb;
        }
        return true;
    }

    let ext_a = get_extension(a.cmp_filename());
    let ext_b = get_extension(b.cmp_filename());
    if !ext_a.is_empty() && !ext_b.is_empty() && ext_a != ext_b {
        return false;
    }
    if sa > 0 && sb > 0 && sa != sb {
        return false;
    }
    let da = a.cmp_duration_sec();
    let db = b.cmp_duration_sec();
    if da > 0 && db > 0 && (da as i64 - db as i64).abs() > 4 {
        return false;
    }

    let art_a = normalize_text(a.cmp_artist());
    let tit_a = normalize_text(a.cmp_title());
    let art_b = normalize_text(b.cmp_artist());
    let tit_b = normalize_text(b.cmp_title());
    !art_a.is_empty()
        && !tit_a.is_empty()
        && !art_b.is_empty()
        && !tit_b.is_empty()
        && art_a != "desconocido"
        && art_a != "unknown"
        && art_a != "unknown artist"
        && art_a == art_b
        && tit_a == tit_b
}

pub fn to_track_ref(track: &StudioTrack, fallback_path: &str) -> StudioTrackRef {
    StudioTrackRef {
        match_key: build_track_match_key(
            &track.filename,
            Some(track.file_size),
            Some(&track.artist),
            Some(&track.title),
        ),
        title: track.title.clone(),
        artist: track.artist.clone(),
        filename: track.filename.clone(),
        usb_relative_path: track
            .usb_relative_path
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback_path.to_string()),
        duration_sec: track.duration_sec,
        bpm: track.bpm,
        musical_key: track.musical_key.clone(),
        file_size: if track.file_size > 0 {
            Some(track.file_size)
        } else {
            None
        },
        cue_points: track.cue_points.clone(),
        beat_grid: track.beat_grid.clone(),
    }
}

pub fn encode_utf16_le(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

pub fn decode_utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

pub fn encode_utf16_be(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

pub fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

pub fn encode_ascii(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| if (c as u32) <= 0x7f { c as u8 } else { b'?' })
        .collect()
}

pub fn generate_uuid_v4() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u128;
    let mut x = nanos ^ (pid << 64) ^ 0x9e37_79b9_7f4a_7c15_6c62_272e_07bb_0142;
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_exact_mut(8) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        chunk.copy_from_slice(&(x as u64).to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_rekordbox_diacritics_handles_nfc_and_macos_nfd() {
        assert_eq!(
            normalize_rekordbox_diacritics("Canción de Ñoño — Café Crème & Über Øresund"),
            "Cancion de Nono - Cafe Creme & Uber Oresund"
        );
        // macOS NFD decomposed combining marks (e + U+0301, n + U+0303, o + U+0308)
        assert_eq!(
            normalize_rekordbox_diacritics("Cafe\u{0301} Nin\u{0303}o Ko\u{0308}ln"),
            "Cafe Nino Koln"
        );
        assert_eq!(
            sanitize_filename_with_options("Sébastien Léger – L’Œuvre?.mp3", true),
            "Sebastien Leger - L'OEuvre_.mp3"
        );
    }
}
