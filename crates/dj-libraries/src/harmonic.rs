use crate::types::StudioTrack;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CamelotInfo {
    pub code: String,
    pub hue: u16,
    pub numeric_order: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HarmonicMatchKind {
    Exact,
    Adjacent,
    Relative,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarmonicMatchResult {
    pub compatible: bool,
    pub kind: HarmonicMatchKind,
    pub bpm_delta_pct: f64,
    pub score: u8,
}

#[derive(Debug, Clone, Copy)]
struct ParsedCamelot {
    code: &'static str,
    num: u8,
    mode: char,
    hue: u16,
    numeric_order: u16,
}

const ENGINE_KEY_TO_CAMELOT: [&str; 24] = [
    "8B",  // 0: C
    "8A",  // 1: Am
    "9B",  // 2: G
    "9A",  // 3: Em
    "10B", // 4: D
    "10A", // 5: Bm
    "11B", // 6: A
    "11A", // 7: F#m
    "12B", // 8: E
    "12A", // 9: C#m
    "1B",  // 10: B
    "1A",  // 11: Abm / G#m
    "2B",  // 12: F# / Gb
    "2A",  // 13: Ebm / D#m
    "3B",  // 14: Db / C#
    "3A",  // 15: Bbm / A#m
    "4B",  // 16: Ab / G#
    "4A",  // 17: Fm
    "5B",  // 18: Eb / D#
    "5A",  // 19: Cm
    "6B",  // 20: Bb / A#
    "6A",  // 21: Gm
    "7B",  // 22: F
    "7A",  // 23: Dm
];

pub fn engine_key_to_camelot(key_index: Option<i64>, is_analyzed: Option<bool>) -> String {
    let Some(idx) = key_index else {
        return String::new();
    };
    if !(0..=23).contains(&idx) {
        return String::new();
    }
    if is_analyzed == Some(false) && idx == 0 {
        return String::new();
    }
    ENGINE_KEY_TO_CAMELOT[idx as usize].to_string()
}

fn normalize_key_token(raw_key: Option<&str>) -> Option<String> {
    let raw = raw_key?;
    let mut clean = raw
        .replace('♯', "#")
        .replace('♭', "b")
        .trim()
        .to_uppercase();
    clean.retain(|c| !matches!(c, ' ' | '_' | '-' | '\t'));
    if clean.is_empty() {
        return None;
    }

    if let Some(stem) = clean.strip_suffix("MINOR") {
        clean = format!("{stem}M");
    } else if let Some(stem) = clean.strip_suffix("MIN") {
        clean = format!("{stem}M");
    } else if let Some(stem) = clean.strip_suffix("MAJOR") {
        clean = stem.to_string();
    } else if let Some(stem) = clean.strip_suffix("MAJ") {
        clean = stem.to_string();
    }

    if clean.starts_with('0') && clean.len() >= 3 {
        let stripped = clean.trim_start_matches('0');
        if !stripped.is_empty() && stripped.as_bytes()[0].is_ascii_digit() {
            clean = stripped.to_string();
        }
    }

    Some(clean)
}

pub fn camelot_to_engine_key(raw_key: Option<&str>) -> Option<i64> {
    let clean = normalize_key_token(raw_key)?;

    let idx = match clean.as_str() {
        "8B" | "1D" | "C" | "B#" => 0,
        "8A" | "1M" | "AM" => 1,
        "9B" | "2D" | "G" => 2,
        "9A" | "2M" | "EM" => 3,
        "10B" | "3D" | "D" => 4,
        "10A" | "3M" | "BM" => 5,
        "11B" | "4D" | "A" => 6,
        "11A" | "4M" | "F#M" | "GBM" | "FSM" => 7,
        "12B" | "5D" | "E" | "FB" => 8,
        "12A" | "5M" | "C#M" | "DBM" | "CSM" => 9,
        "1B" | "6D" | "B" | "CB" => 10,
        "1A" | "6M" | "G#M" | "ABM" | "GSM" => 11,
        "2B" | "7D" | "F#" | "GB" | "FS" => 12,
        "2A" | "7M" | "D#M" | "EBM" | "DSM" => 13,
        "3B" | "8D" | "C#" | "DB" | "CS" => 14,
        "3A" | "8M" | "A#M" | "BBM" | "ASM" => 15,
        "4B" | "9D" | "G#" | "AB" | "GS" => 16,
        "4A" | "9M" | "FM" => 17,
        "5B" | "10D" | "D#" | "EB" | "DS" => 18,
        "5A" | "10M" | "CM" => 19,
        "6B" | "11D" | "A#" | "BB" | "AS" => 20,
        "6A" | "11M" | "GM" => 21,
        "7B" | "12D" | "F" | "E#" => 22,
        "7A" | "12M" | "DM" => 23,
        _ => return None,
    };
    Some(idx)
}

fn parse_camelot(raw_key: Option<&str>) -> Option<ParsedCamelot> {
    let clean = normalize_key_token(raw_key)?;

    let (code, num, mode) = match clean.as_str() {
        "1A" | "6M" | "ABM" | "G#M" | "GSM" => ("1A", 1, 'A'),
        "2A" | "7M" | "EBM" | "D#M" | "DSM" => ("2A", 2, 'A'),
        "3A" | "8M" | "BBM" | "A#M" | "ASM" => ("3A", 3, 'A'),
        "4A" | "9M" | "FM" => ("4A", 4, 'A'),
        "5A" | "10M" | "CM" => ("5A", 5, 'A'),
        "6A" | "11M" | "GM" => ("6A", 6, 'A'),
        "7A" | "12M" | "DM" => ("7A", 7, 'A'),
        "8A" | "1M" | "AM" => ("8A", 8, 'A'),
        "9A" | "2M" | "EM" => ("9A", 9, 'A'),
        "10A" | "3M" | "BM" => ("10A", 10, 'A'),
        "11A" | "4M" | "F#M" | "GBM" | "FSM" => ("11A", 11, 'A'),
        "12A" | "5M" | "C#M" | "DBM" | "CSM" => ("12A", 12, 'A'),
        "1B" | "6D" | "B" | "CB" => ("1B", 1, 'B'),
        "2B" | "7D" | "FS" | "F#" | "GB" => ("2B", 2, 'B'),
        "3B" | "8D" | "DB" | "C#" | "CS" => ("3B", 3, 'B'),
        "4B" | "9D" | "AB" | "G#" | "GS" => ("4B", 4, 'B'),
        "5B" | "10D" | "EB" | "D#" | "DS" => ("5B", 5, 'B'),
        "6B" | "11D" | "BB" | "A#" | "AS" => ("6B", 6, 'B'),
        "7B" | "12D" | "F" | "E#" => ("7B", 7, 'B'),
        "8B" | "1D" | "C" | "B#" => ("8B", 8, 'B'),
        "9B" | "2D" | "G" => ("9B", 9, 'B'),
        "10B" | "3D" | "D" => ("10B", 10, 'B'),
        "11B" | "4D" | "A" => ("11B", 11, 'B'),
        "12B" | "5D" | "E" | "FB" => ("12B", 12, 'B'),
        _ => return None,
    };

    let hue = ((num as u16 - 1) * 30 + if mode == 'B' { 12 } else { 0 }) % 360;
    let numeric_order = (num as u16) * 2 + if mode == 'B' { 1 } else { 0 };
    Some(ParsedCamelot {
        code,
        num,
        mode,
        hue,
        numeric_order,
    })
}

pub fn get_camelot_info(raw_key: Option<&str>) -> Option<CamelotInfo> {
    let parsed = parse_camelot(raw_key)?;
    Some(CamelotInfo {
        code: parsed.code.to_string(),
        hue: parsed.hue,
        numeric_order: parsed.numeric_order,
    })
}

pub fn sort_tracks_harmonically(tracks: &[StudioTrack]) -> Vec<StudioTrack> {
    let mut out = tracks.to_vec();
    out.sort_by(|a, b| {
        let ka = get_camelot_info(Some(&a.musical_key));
        let kb = get_camelot_info(Some(&b.musical_key));
        match (ka, kb) {
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (Some(ia), Some(ib)) if ia.numeric_order != ib.numeric_order => {
                return ia.numeric_order.cmp(&ib.numeric_order);
            }
            _ => {}
        }
        let ba = if a.bpm > 0.0 { a.bpm } else { f64::INFINITY };
        let bb = if b.bpm > 0.0 { b.bpm } else { f64::INFINITY };
        if (ba - bb).abs() > f64::EPSILON {
            return ba.partial_cmp(&bb).unwrap_or(Ordering::Equal);
        }
        a.title.to_lowercase().cmp(&b.title.to_lowercase())
    });
    out
}

const BPM_TOLERANCE_PCT: f64 = 6.0;
const TEMPO_RATIOS: [f64; 3] = [1.0, 2.0, 0.5];

pub fn is_harmonic_match(anchor: &StudioTrack, candidate: &StudioTrack) -> HarmonicMatchResult {
    let ka = parse_camelot(Some(&anchor.musical_key));
    let kb = parse_camelot(Some(&candidate.musical_key));

    let kind = match (ka, kb) {
        (Some(a), Some(b)) => {
            let diff = a.num.abs_diff(b.num);
            if a.num == b.num && a.mode == b.mode {
                HarmonicMatchKind::Exact
            } else if (diff == 1 || diff == 11) && a.mode == b.mode {
                HarmonicMatchKind::Adjacent
            } else if a.num == b.num && a.mode != b.mode {
                HarmonicMatchKind::Relative
            } else {
                HarmonicMatchKind::None
            }
        }
        _ => HarmonicMatchKind::None,
    };

    let mut bpm_delta_pct = 0.0;
    let mut bpm_ok = true;
    let mut best_ratio = 1.0;

    if anchor.bpm > 0.0 && candidate.bpm > 0.0 {
        let mut min_delta = f64::INFINITY;
        for ratio in TEMPO_RATIOS {
            let eff = candidate.bpm * ratio;
            let delta = ((eff - anchor.bpm) / anchor.bpm).abs() * 100.0;
            if delta < min_delta {
                min_delta = delta;
                best_ratio = ratio;
            }
        }
        bpm_delta_pct = (min_delta * 100.0).round() / 100.0;
        bpm_ok = min_delta <= BPM_TOLERANCE_PCT + 1e-6;
    }

    let compatible = kind != HarmonicMatchKind::None && bpm_ok;
    if !compatible {
        return HarmonicMatchResult {
            compatible: false,
            kind,
            bpm_delta_pct,
            score: 0,
        };
    }

    let base_score = match kind {
        HarmonicMatchKind::Exact => 100.0,
        HarmonicMatchKind::Adjacent => 86.0,
        HarmonicMatchKind::Relative => 80.0,
        HarmonicMatchKind::None => 0.0,
    };
    let ratio_penalty = if (best_ratio - 1.0).abs() < f64::EPSILON {
        0.0
    } else {
        4.0
    };
    let missing_bpm_penalty = if anchor.bpm > 0.0 && candidate.bpm > 0.0 {
        0.0
    } else {
        8.0
    };
    let delta_penalty = bpm_delta_pct * 3.0;
    let score = (base_score - ratio_penalty - missing_bpm_penalty - delta_penalty)
        .round()
        .clamp(1.0, 100.0) as u8;

    HarmonicMatchResult {
        compatible: true,
        kind,
        bpm_delta_pct,
        score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_normalization_consistency() {
        assert_eq!(camelot_to_engine_key(Some("08min")), Some(15)); // Open Key 8m -> 3A
        assert_eq!(get_camelot_info(Some("08min")).unwrap().code, "3A");
        assert_eq!(camelot_to_engine_key(Some("A min")), Some(1));
        assert_eq!(get_camelot_info(Some("A min")).unwrap().code, "8A");
        assert_eq!(get_camelot_info(Some("08_A")).unwrap().code, "8A");
        assert_eq!(get_camelot_info(Some("C#m")).unwrap().code, "12A");
        assert_eq!(get_camelot_info(Some("Db")).unwrap().code, "3B");
    }
}
