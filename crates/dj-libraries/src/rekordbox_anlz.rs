//! Rekordbox USBANLZ folder hashing and ANLZ0000.DAT / ANLZ0000.EXT generation & cue parsing.

use crate::types::{default_cue_color_hex, parse_hex_rgb, rgb_to_hex, StudioCuePoint};

/// Computes the deterministic `PIONEER/USBANLZ/Pxxx/<8-hex>/` directory path
/// for a given normalized relative USB path (e.g. `Contents/Track.mp3`).
///
/// Mirrors Pioneer's path hash (`h = ((u * 0x5bc9) -> * 0x93b5) % 200003`) used
/// by hardware CDJs/XDJs to locate waveform & beatgrid analysis files.
pub fn compute_rekordbox_anlz_dir(usb_path: &str) -> String {
    let clean = usb_path.trim().replace('\\', "/");
    let clean = clean.trim_start_matches('/');
    let full = format!("/{clean}");
    let utf16_units: Vec<u16> = full.encode_utf16().collect();

    let mut hash: u32 = 0;
    for unit in utf16_units {
        hash = hash.wrapping_mul(0x5bc9).wrapping_add(unit as u32);
        hash = hash.wrapping_mul(0x93b5).wrapping_add(unit as u32);
    }

    let h = hash % 200_003;
    let folder = (h >> 8) & 0xff;
    format!("PIONEER/USBANLZ/P{folder:03X}/{h:08x}")
}

/// Builds a valid `ANLZ0000.DAT` file (`PMAI` container with `PPTH` path,
/// `PQTZ` beatgrid, 400-byte `PWAV` preview waveform, and optional `PCOB` hot cues).
pub fn build_rekordbox_anlz_dat(
    usb_path: &str,
    bpm: Option<f64>,
    duration_sec: Option<f64>,
) -> Vec<u8> {
    build_rekordbox_anlz_dat_with_cues(usb_path, bpm, duration_sec, &[])
}

fn build_ppth_tag(usb_path: &str) -> Vec<u8> {
    let clean = usb_path.trim().replace('\\', "/");
    let clean = clean.trim_start_matches('/');
    let full = format!("/{clean}");

    let mut path_bytes: Vec<u8> = full
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    path_bytes.extend_from_slice(&[0u8, 0u8]);
    let ppth_total_len = (16 + path_bytes.len()) as u32;
    let mut ppth = vec![0u8; ppth_total_len as usize];
    ppth[0..4].copy_from_slice(b"PPTH");
    ppth[4..8].copy_from_slice(&16u32.to_be_bytes());
    ppth[8..12].copy_from_slice(&ppth_total_len.to_be_bytes());
    ppth[12..16].copy_from_slice(&(path_bytes.len() as u32).to_be_bytes());
    ppth[16..].copy_from_slice(&path_bytes);
    ppth
}

fn filter_valid_hot_cues(cues: &[StudioCuePoint]) -> Vec<StudioCuePoint> {
    let mut out: Vec<StudioCuePoint> = cues
        .iter()
        .filter(|c| c.slot <= 7 && c.position_sec.is_finite() && c.position_sec >= 0.0)
        .cloned()
        .collect();
    out.sort_by_key(|c| c.slot);
    out.dedup_by_key(|c| c.slot);
    out
}

fn build_pcob_hotcue_tag(cues: &[StudioCuePoint]) -> Vec<u8> {
    let valid = filter_valid_hot_cues(cues);
    let entry_len = 56usize;
    let total_len = 24 + valid.len() * entry_len;
    let mut out = vec![0u8; total_len];
    out[0..4].copy_from_slice(b"PCOB");
    out[4..8].copy_from_slice(&24u32.to_be_bytes());
    out[8..12].copy_from_slice(&(total_len as u32).to_be_bytes());
    out[12..16].copy_from_slice(&1u32.to_be_bytes()); // cue_list_type::hot_cues = 1
    out[16..18].copy_from_slice(&0u16.to_be_bytes());
    out[18..20].copy_from_slice(&(valid.len() as u16).to_be_bytes());
    out[20..24].copy_from_slice(&0u32.to_be_bytes()); // memory_count

    for (idx, cue) in valid.iter().enumerate() {
        let base = 24 + idx * entry_len;
        let time_ms = (cue.position_sec * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32;
        out[base..base + 4].copy_from_slice(b"PCPT");
        out[base + 4..base + 8].copy_from_slice(&28u32.to_be_bytes()); // len_header
        out[base + 8..base + 12].copy_from_slice(&(entry_len as u32).to_be_bytes());
        out[base + 12..base + 16].copy_from_slice(&((cue.slot as u32) + 1).to_be_bytes());
        out[base + 16..base + 20].copy_from_slice(&1u32.to_be_bytes()); // enabled
        out[base + 20..base + 24].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        out[base + 24..base + 26].copy_from_slice(&0xffffu16.to_be_bytes());
        out[base + 26..base + 28].copy_from_slice(&0xffffu16.to_be_bytes());
        out[base + 28] = 1; // single cue point
        out[base + 29..base + 32].copy_from_slice(&[0x00, 0x03, 0xe8]);
        out[base + 32..base + 36].copy_from_slice(&time_ms.to_be_bytes());
        out[base + 36..base + 40].copy_from_slice(&0u32.to_be_bytes());
    }
    out
}

fn build_pco2_hotcue_tag(cues: &[StudioCuePoint]) -> Vec<u8> {
    let valid = filter_valid_hot_cues(cues);
    let mut entries_bytes = Vec::new();
    for cue in &valid {
        let label = if cue.name.trim().is_empty() {
            format!("Cue {}", cue.slot + 1)
        } else {
            cue.name.trim().to_string()
        };
        let mut comment_utf16be: Vec<u8> = label
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        comment_utf16be.extend_from_slice(&[0u8, 0u8]);
        let len_comment = comment_utf16be.len();
        let entry_len = 48 + len_comment;
        let time_ms = (cue.position_sec * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32;
        let color_hex = if cue.color.trim().is_empty() {
            default_cue_color_hex(cue.slot)
        } else {
            cue.color.as_str()
        };
        let (r, g, b) = parse_hex_rgb(color_hex);

        let mut e = vec![0u8; entry_len];
        e[0..4].copy_from_slice(b"PCP2");
        e[4..8].copy_from_slice(&40u32.to_be_bytes()); // fixed header before len_comment
        e[8..12].copy_from_slice(&(entry_len as u32).to_be_bytes());
        e[12..16].copy_from_slice(&((cue.slot as u32) + 1).to_be_bytes());
        e[16] = 1; // single cue point
        e[17..20].copy_from_slice(&[0x00, 0x03, 0xe8]);
        e[20..24].copy_from_slice(&time_ms.to_be_bytes());
        e[24..28].copy_from_slice(&0u32.to_be_bytes());
        e[28] = 0;
        // 29..36 reserved zero, 36..40 loop numerator/denominator zero
        e[40..44].copy_from_slice(&(len_comment as u32).to_be_bytes());
        e[44..44 + len_comment].copy_from_slice(&comment_utf16be);
        e[44 + len_comment] = 1; // color_code
        e[45 + len_comment] = r;
        e[46 + len_comment] = g;
        e[47 + len_comment] = b;
        entries_bytes.extend_from_slice(&e);
    }

    let total_len = 20 + entries_bytes.len();
    let mut out = vec![0u8; total_len];
    out[0..4].copy_from_slice(b"PCO2");
    out[4..8].copy_from_slice(&20u32.to_be_bytes());
    out[8..12].copy_from_slice(&(total_len as u32).to_be_bytes());
    out[12..16].copy_from_slice(&1u32.to_be_bytes()); // hot cues
    out[16..18].copy_from_slice(&(valid.len() as u16).to_be_bytes());
    out[18..20].copy_from_slice(&0u16.to_be_bytes());
    out[20..].copy_from_slice(&entries_bytes);
    out
}

fn wrap_pmai_sections(sections: &[Vec<u8>]) -> Vec<u8> {
    let body_len: usize = sections.iter().map(|s| s.len()).sum();
    let file_len = 28 + body_len;
    let mut out = vec![0u8; file_len];
    out[0..4].copy_from_slice(b"PMAI");
    out[4..8].copy_from_slice(&28u32.to_be_bytes());
    out[8..12].copy_from_slice(&(file_len as u32).to_be_bytes());
    out[12..16].copy_from_slice(&1u32.to_be_bytes());
    let mut offset = 28;
    for sec in sections {
        out[offset..offset + sec.len()].copy_from_slice(sec);
        offset += sec.len();
    }
    out
}

/// Builds a full `ANLZ0000.DAT` container including `PCOB`/`PCPT` hot cue blocks.
pub fn build_rekordbox_anlz_dat_with_cues(
    usb_path: &str,
    bpm: Option<f64>,
    duration_sec: Option<f64>,
    cues: &[StudioCuePoint],
) -> Vec<u8> {
    // 1. PPTH
    let ppth = build_ppth_tag(usb_path);

    // 2. PQTZ (Beatgrid tag)
    let safe_bpm = bpm.filter(|v| *v > 0.0).unwrap_or(120.0);
    let safe_duration = duration_sec.filter(|v| *v > 0.0).unwrap_or(180.0);
    let beat_interval_ms = 60_000.0 / safe_bpm;
    let num_beats = ((safe_duration * 1000.0 / beat_interval_ms).floor() as usize).clamp(1, 10_000);
    let pqtz_total_len = (24 + num_beats * 8) as u32;
    let mut pqtz = vec![0u8; pqtz_total_len as usize];
    pqtz[0..4].copy_from_slice(b"PQTZ");
    pqtz[4..8].copy_from_slice(&24u32.to_be_bytes());
    pqtz[8..12].copy_from_slice(&pqtz_total_len.to_be_bytes());
    pqtz[16..20].copy_from_slice(&0x0008_0000u32.to_be_bytes());
    pqtz[20..24].copy_from_slice(&(num_beats as u32).to_be_bytes());
    let bpm100 = (safe_bpm * 100.0).round() as u16;
    for i in 0..num_beats {
        let off = 24 + i * 8;
        let beat = ((i % 4) + 1) as u16;
        let time_ms = (i as f64 * beat_interval_ms).round() as u32;
        pqtz[off..off + 2].copy_from_slice(&beat.to_be_bytes());
        pqtz[off + 2..off + 4].copy_from_slice(&bpm100.to_be_bytes());
        pqtz[off + 4..off + 8].copy_from_slice(&time_ms.to_be_bytes());
    }

    // 3. PWAV (400-byte preview waveform)
    let pwav_total_len = 20 + 400;
    let mut pwav = vec![0u8; pwav_total_len];
    pwav[0..4].copy_from_slice(b"PWAV");
    pwav[4..8].copy_from_slice(&20u32.to_be_bytes());
    pwav[8..12].copy_from_slice(&(pwav_total_len as u32).to_be_bytes());
    pwav[12..16].copy_from_slice(&400u32.to_be_bytes());
    for i in 0..400usize {
        let energy = ((i as f64 * 0.15).sin() * 10.0 + 16.0).round().clamp(1.0, 31.0) as u8;
        let whiteness = if i % 8 == 0 { 5u8 } else { 3u8 };
        pwav[20 + i] = ((whiteness & 0x7) << 5) | (energy & 0x1f);
    }

    let mut sections = vec![ppth, pqtz, pwav];
    if !filter_valid_hot_cues(cues).is_empty() {
        sections.push(build_pcob_hotcue_tag(cues));
    }
    wrap_pmai_sections(&sections)
}

/// Builds an `ANLZ0000.EXT` container with `PPTH` and `PCO2`/`PCP2` hot cues (labels + RGB colors).
pub fn build_rekordbox_anlz_ext_with_cues(usb_path: &str, cues: &[StudioCuePoint]) -> Vec<u8> {
    let ppth = build_ppth_tag(usb_path);
    let mut sections = vec![ppth];
    if !filter_valid_hot_cues(cues).is_empty() {
        sections.push(build_pco2_hotcue_tag(cues));
    }
    wrap_pmai_sections(&sections)
}

/// Parses hot cues from an `ANLZ0000.EXT` (`PCO2`) or `ANLZ0000.DAT` (`PCOB`) byte buffer.
pub fn parse_rekordbox_anlz_cues(bytes: &[u8]) -> Vec<StudioCuePoint> {
    if bytes.len() < 28 || &bytes[0..4] != b"PMAI" {
        return Vec::new();
    }
    let header_len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let mut off = header_len.max(28);
    let mut pco2_cues = Vec::new();
    let mut pcob_cues = Vec::new();

    while off + 12 <= bytes.len() {
        let tag = &bytes[off..off + 4];
        let sec_len = u32::from_be_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]]) as usize;
        if sec_len < 12 || off + sec_len > bytes.len() {
            break;
        }
        let sec = &bytes[off..off + sec_len];
        if tag == b"PCO2" && sec.len() >= 20 {
            let cue_type = u32::from_be_bytes([sec[12], sec[13], sec[14], sec[15]]);
            let num_cues = u16::from_be_bytes([sec[16], sec[17]]) as usize;
            if cue_type == 1 {
                let mut eoff = 20usize;
                for _ in 0..num_cues {
                    if eoff + 12 > sec.len() || &sec[eoff..eoff + 4] != b"PCP2" {
                        break;
                    }
                    let elen = u32::from_be_bytes([sec[eoff + 8], sec[eoff + 9], sec[eoff + 10], sec[eoff + 11]]) as usize;
                    if elen < 28 || eoff + elen > sec.len() {
                        break;
                    }
                    let entry = &sec[eoff..eoff + elen];
                    let hot_cue = u32::from_be_bytes([entry[12], entry[13], entry[14], entry[15]]);
                    let entry_type = entry[16];
                    let time_ms = u32::from_be_bytes([entry[20], entry[21], entry[22], entry[23]]);
                    if (1..=8).contains(&hot_cue) && entry_type == 1 {
                        let slot = (hot_cue - 1) as u8;
                        let mut name = String::new();
                        let mut color = default_cue_color_hex(slot).to_string();
                        if elen > 43 {
                            let len_comment = u32::from_be_bytes([entry[40], entry[41], entry[42], entry[43]]) as usize;
                            if 44 + len_comment <= elen {
                                let units: Vec<u16> = entry[44..44 + len_comment]
                                    .chunks_exact(2)
                                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                                    .take_while(|&u| u != 0)
                                    .collect();
                                name = String::from_utf16_lossy(&units).trim().to_string();
                                if elen - len_comment >= 48 {
                                    let r = entry[45 + len_comment];
                                    let g = entry[46 + len_comment];
                                    let b = entry[47 + len_comment];
                                    if r != 0 || g != 0 || b != 0 {
                                        color = rgb_to_hex(r, g, b);
                                    }
                                }
                            }
                        }
                        pco2_cues.push(StudioCuePoint {
                            slot,
                            position_sec: time_ms as f64 / 1000.0,
                            name,
                            color,
                        });
                    }
                    eoff += elen;
                }
            }
        } else if tag == b"PCOB" && sec.len() >= 24 {
            let cue_type = u32::from_be_bytes([sec[12], sec[13], sec[14], sec[15]]);
            let num_cues = u16::from_be_bytes([sec[18], sec[19]]) as usize;
            if cue_type == 1 {
                let mut eoff = 24usize;
                for _ in 0..num_cues {
                    if eoff + 12 > sec.len() || &sec[eoff..eoff + 4] != b"PCPT" {
                        break;
                    }
                    let elen = u32::from_be_bytes([sec[eoff + 8], sec[eoff + 9], sec[eoff + 10], sec[eoff + 11]]) as usize;
                    if elen < 36 || eoff + elen > sec.len() {
                        break;
                    }
                    let entry = &sec[eoff..eoff + elen];
                    let hot_cue = u32::from_be_bytes([entry[12], entry[13], entry[14], entry[15]]);
                    let entry_type = entry[28];
                    let time_ms = u32::from_be_bytes([entry[32], entry[33], entry[34], entry[35]]);
                    if (1..=8).contains(&hot_cue) && entry_type == 1 {
                        let slot = (hot_cue - 1) as u8;
                        pcob_cues.push(StudioCuePoint {
                            slot,
                            position_sec: time_ms as f64 / 1000.0,
                            name: format!("Cue {}", slot + 1),
                            color: default_cue_color_hex(slot).to_string(),
                        });
                    }
                    eoff += elen;
                }
            }
        }
        off += sec_len;
    }

    let mut result = if !pco2_cues.is_empty() {
        pco2_cues
    } else {
        pcob_cues
    };
    result.sort_by_key(|c| c.slot);
    result.dedup_by_key(|c| c.slot);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_anlz_dir_and_dat_header() {
        let dir = compute_rekordbox_anlz_dir("Contents/Artist/Track.mp3");
        assert!(dir.starts_with("PIONEER/USBANLZ/P"));
        let parts: Vec<&str> = dir.split('/').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[2].len(), 4);
        assert_eq!(parts[3].len(), 8);

        let dat = build_rekordbox_anlz_dat("Contents/Artist/Track.mp3", Some(128.0), Some(180.0));
        assert_eq!(&dat[0..4], b"PMAI");
        let declared_len = u32::from_be_bytes([dat[8], dat[9], dat[10], dat[11]]) as usize;
        assert_eq!(declared_len, dat.len());
    }

    #[test]
    fn test_anlz_hot_cues_dat_and_ext_roundtrip() {
        let cues = vec![
            StudioCuePoint {
                slot: 0,
                position_sec: 12.345,
                name: "Intro".into(),
                color: "#e8590c".into(),
            },
            StudioCuePoint {
                slot: 3,
                position_sec: 98.5,
                name: "Main Drop".into(),
                color: "#0b7285".into(),
            },
        ];
        let dat = build_rekordbox_anlz_dat_with_cues(
            "Contents/Artist/Track.mp3",
            Some(128.0),
            Some(210.0),
            &cues,
        );
        let parsed_dat = parse_rekordbox_anlz_cues(&dat);
        assert_eq!(parsed_dat.len(), 2);
        assert_eq!(parsed_dat[0].slot, 0);
        assert!((parsed_dat[0].position_sec - 12.345).abs() < 0.002);
        assert_eq!(parsed_dat[1].slot, 3);
        assert!((parsed_dat[1].position_sec - 98.5).abs() < 0.002);

        let ext = build_rekordbox_anlz_ext_with_cues("Contents/Artist/Track.mp3", &cues);
        let parsed_ext = parse_rekordbox_anlz_cues(&ext);
        assert_eq!(parsed_ext.len(), 2);
        assert_eq!(parsed_ext[0].name, "Intro");
        assert_eq!(parsed_ext[0].color, "#e8590c");
        assert_eq!(parsed_ext[1].name, "Main Drop");
        assert_eq!(parsed_ext[1].color, "#0b7285");
    }
}
