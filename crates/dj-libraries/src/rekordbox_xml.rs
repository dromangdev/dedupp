//! Rekordbox XML (`rekordbox.xml`) parser and writer.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::types::{
    default_cue_color_hex, parse_hex_rgb, rgb_to_hex, BeatGridMarker, ConflictStrategy,
    StudioCuePoint,
};
use crate::utils::{ensure_usb_relative_path, normalize_path_separators};

#[derive(Debug, Clone)]
pub struct RekordboxXmlTrack {
    pub track_id: String,
    pub usb_path: String,
    pub location: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub file_size: Option<u64>,
    pub year: Option<u16>,
    pub comment: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
    pub beat_grid: Vec<BeatGridMarker>,
}

#[derive(Debug, Clone)]
pub struct RekordboxXmlPlaylist {
    pub name: String,
    pub folder_path: String,
    pub track_ids: Vec<String>,
    pub track_usb_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedRekordboxXml {
    pub tracks: Vec<RekordboxXmlTrack>,
    pub playlists: Vec<RekordboxXmlPlaylist>,
    pub track_children_by_id: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct RekordboxXmlBuildTrack {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub file_size: Option<u64>,
    pub year: Option<u16>,
    pub comment: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
    pub beat_grid: Vec<BeatGridMarker>,
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode_uri_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.as_bytes() {
        match *byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')'
            | b'/' => out.push(*byte as char),
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

/// Decodes a `file://localhost/...` or `file:///...` Location attribute into an OS filesystem
/// or relative path without stripping Windows drive letters (`C:/...`) or leading `/` on Unix.
pub fn location_to_fs_path(raw: &str) -> String {
    let decoded = percent_decode_utf8(raw.trim());
    let cleaned = normalize_path_separators(&decoded);
    let stripped = if let Some(rest) = cleaned.strip_prefix("file://localhost") {
        rest
    } else if let Some(rest) = cleaned.strip_prefix("file://") {
        rest
    } else {
        cleaned.as_str()
    };
    let bytes = stripped.as_bytes();
    // Convert "/C:/..." URI form to "C:/..." for Windows local paths
    if bytes.len() >= 4
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
        && bytes[3] == b'/'
    {
        stripped[1..].to_string()
    } else {
        stripped.to_string()
    }
}

pub fn location_to_usb_path(raw: &str) -> String {
    let decoded = percent_decode_utf8(raw.trim());
    let mut cleaned = normalize_path_separators(&decoded);
    for prefix in ["file://localhost/", "file:///"] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            cleaned = rest.to_string();
            break;
        }
    }
    // Strip optional Windows drive letter ("E:/...") or macOS "/Volumes/<Name>/..."
    let bytes = cleaned.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/' {
        cleaned = cleaned[3..].to_string();
    } else if let Some(rest) = cleaned.strip_prefix("Volumes/") {
        if let Some((_, after)) = rest.split_once('/') {
            cleaned = after.to_string();
        }
    } else if let Some(rest) = cleaned.strip_prefix("/Volumes/") {
        if let Some((_, after)) = rest.split_once('/') {
            cleaned = after.to_string();
        }
    }
    ensure_usb_relative_path(&cleaned)
}

pub fn usb_path_to_rekordbox_location(usb_path: &str) -> String {
    let rel = ensure_usb_relative_path(usb_path);
    format!("file://localhost/{}", percent_encode_uri_path(&rel))
}

fn attr_map(e: &quick_xml::events::BytesStart<'_>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
        if let Ok(val) = attr.unescape_value() {
            out.insert(key, val.into_owned());
        }
    }
    out
}

#[derive(Debug, Clone)]
enum NodeFrame {
    Folder(String),
    Playlist {
        name: String,
        folder_path: String,
        key_type_location: bool,
        keys: Vec<String>,
    },
}

pub fn parse_rekordbox_xml(xml_content: &str) -> ParsedRekordboxXml {
    let mut reader = Reader::from_reader(Cursor::new(xml_content.as_bytes()));
    reader.config_mut().trim_text(true);

    let mut tracks = Vec::new();
    let mut playlists = Vec::new();
    let mut track_children_by_id: HashMap<String, Vec<String>> = HashMap::new();
    let mut current_track_id: Option<String> = None;
    let mut current_track_children: Vec<String> = Vec::new();
    let mut in_collection = false;
    let mut in_playlists = false;
    let mut stack: Vec<NodeFrame> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = attr_map(e);
                match tag.as_str() {
                    "COLLECTION" => in_collection = true,
                    "PLAYLISTS" => in_playlists = true,
                    "TRACK" if in_collection => {
                        let tr = track_from_attrs(&attrs);
                        current_track_id = Some(tr.track_id.clone());
                        current_track_children.clear();
                        tracks.push(tr);
                    }
                    _ if in_collection && current_track_id.is_some() => {
                        handle_rb_track_child(
                            &tag,
                            &attrs,
                            tracks.last_mut(),
                            &mut current_track_children,
                        );
                    }
                    "NODE" if in_playlists => {
                        let node_type = attrs.get("Type").map(|s| s.as_str()).unwrap_or("0");
                        let name = attrs
                            .get("Name")
                            .cloned()
                            .unwrap_or_else(|| "Playlist".to_string());
                        if node_type == "1" {
                            let folder_path = stack
                                .iter()
                                .filter_map(|f| match f {
                                    NodeFrame::Folder(n) if n != "ROOT" => Some(n.as_str()),
                                    _ => None,
                                })
                                .collect::<Vec<_>>()
                                .join(" / ");
                            let key_type_location =
                                attrs.get("KeyType").map(|s| s == "1").unwrap_or(false);
                            stack.push(NodeFrame::Playlist {
                                name,
                                folder_path,
                                key_type_location,
                                keys: Vec::new(),
                            });
                        } else {
                            stack.push(NodeFrame::Folder(name));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = attr_map(e);
                if tag == "TRACK" && in_collection {
                    tracks.push(track_from_attrs(&attrs));
                } else if in_collection && current_track_id.is_some() {
                    handle_rb_track_child(
                        &tag,
                        &attrs,
                        tracks.last_mut(),
                        &mut current_track_children,
                    );
                } else if tag == "TRACK" && in_playlists {
                    if let Some(key) = attrs.get("Key").filter(|s| !s.is_empty()) {
                        if let Some(NodeFrame::Playlist { keys, .. }) = stack.last_mut() {
                            keys.push(key.clone());
                        }
                    }
                } else if tag == "NODE" && in_playlists {
                    if attrs.get("Type").map(|s| s.as_str()) == Some("1") {
                        let name = attrs
                            .get("Name")
                            .cloned()
                            .unwrap_or_else(|| "Playlist".to_string());
                        let folder_path = stack
                            .iter()
                            .filter_map(|f| match f {
                                NodeFrame::Folder(n) if n != "ROOT" => Some(n.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join(" / ");
                        playlists.push(RekordboxXmlPlaylist {
                            name,
                            folder_path,
                            track_ids: Vec::new(),
                            track_usb_paths: Vec::new(),
                        });
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match tag.as_str() {
                    "COLLECTION" => in_collection = false,
                    "PLAYLISTS" => in_playlists = false,
                    "TRACK" if in_collection => {
                        if let Some(tid) = current_track_id.take() {
                            if !current_track_children.is_empty() {
                                track_children_by_id
                                    .insert(tid, std::mem::take(&mut current_track_children));
                            }
                        }
                        current_track_children.clear();
                    }
                    "NODE" if in_playlists => {
                        match stack.pop() {
                            Some(NodeFrame::Playlist {
                                name,
                                folder_path,
                                key_type_location,
                                keys,
                            }) => {
                                let by_id: HashMap<&str, &RekordboxXmlTrack> = tracks
                                    .iter()
                                    .map(|t| (t.track_id.as_str(), t))
                                    .collect();
                                let by_loc: HashMap<String, &RekordboxXmlTrack> = tracks
                                    .iter()
                                    .map(|t| (t.usb_path.to_ascii_lowercase(), t))
                                    .collect();

                                let mut resolved_ids = Vec::with_capacity(keys.len());
                                let mut resolved_paths = Vec::with_capacity(keys.len());
                                for k in keys {
                                    if key_type_location {
                                        let p = location_to_usb_path(&k);
                                        if let Some(t) = by_loc.get(&p.to_ascii_lowercase()) {
                                            resolved_ids.push(t.track_id.clone());
                                            resolved_paths.push(t.usb_path.clone());
                                        } else {
                                            resolved_paths.push(p);
                                        }
                                    } else if let Some(t) = by_id.get(k.as_str()) {
                                        resolved_ids.push(t.track_id.clone());
                                        resolved_paths.push(t.usb_path.clone());
                                    }
                                }
                                playlists.push(RekordboxXmlPlaylist {
                                    name,
                                    folder_path,
                                    track_ids: resolved_ids,
                                    track_usb_paths: resolved_paths,
                                });
                            }
                            Some(NodeFrame::Folder(_)) | None => {}
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    ParsedRekordboxXml {
        tracks,
        playlists,
        track_children_by_id,
    }
}

fn handle_rb_track_child(
    tag: &str,
    attrs: &HashMap<String, String>,
    current_track: Option<&mut RekordboxXmlTrack>,
    current_track_children: &mut Vec<String>,
) {
    if tag == "POSITION_MARK" {
        if let Some(cue) = parse_rb_hotcue(attrs) {
            if let Some(tr) = current_track {
                upsert_rb_cue(&mut tr.cue_points, cue);
            }
            // Handled via structured cue_points so build_rekordbox_xml won't duplicate it
            return;
        }
    } else if tag == "TEMPO" {
        if let Some(marker) = parse_rb_tempo(attrs) {
            if let Some(tr) = current_track {
                tr.beat_grid.push(marker);
            }
        }
    }
    current_track_children.push(format_empty_rb_child(tag, attrs));
}

fn parse_rb_tempo(attrs: &HashMap<String, String>) -> Option<BeatGridMarker> {
    let position_sec: f64 = attrs.get("Inizio")?.parse().ok()?;
    if !position_sec.is_finite() || position_sec < 0.0 {
        return None;
    }
    let bpm: f64 = attrs.get("Bpm")?.parse().ok()?;
    if !bpm.is_finite() || !(20.0..=300.0).contains(&bpm) {
        return None;
    }
    let beat_number = attrs
        .get("Battito")
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|&b| (1..=8).contains(&b))
        .unwrap_or(1);
    Some(BeatGridMarker {
        position_sec,
        bpm,
        beat_number,
    })
}

fn parse_rb_hotcue(attrs: &HashMap<String, String>) -> Option<StudioCuePoint> {
    let cue_type = attrs.get("Type").map(|s| s.as_str()).unwrap_or("0");
    if cue_type != "0" {
        return None;
    }
    let num: i32 = attrs.get("Num")?.parse().ok()?;
    if !(0..=7).contains(&num) {
        return None;
    }
    let pos: f64 = attrs.get("Start")?.parse().ok()?;
    if !pos.is_finite() || pos < 0.0 {
        return None;
    }
    let slot = num as u8;
    let name = attrs.get("Name").cloned().unwrap_or_default();
    let color = match (
        attrs.get("Red").and_then(|s| s.parse::<u8>().ok()),
        attrs.get("Green").and_then(|s| s.parse::<u8>().ok()),
        attrs.get("Blue").and_then(|s| s.parse::<u8>().ok()),
    ) {
        (Some(r), Some(g), Some(b)) => rgb_to_hex(r, g, b),
        _ => default_cue_color_hex(slot).to_string(),
    };
    Some(StudioCuePoint {
        slot,
        position_sec: pos,
        name,
        color,
    })
}

fn upsert_rb_cue(list: &mut Vec<StudioCuePoint>, cue: StudioCuePoint) {
    if let Some(existing) = list.iter_mut().find(|c| c.slot == cue.slot) {
        *existing = cue;
    } else {
        list.push(cue);
        list.sort_by_key(|c| c.slot);
    }
}

fn format_empty_rb_child(tag: &str, attrs: &HashMap<String, String>) -> String {
    let mut keys: Vec<&String> = attrs.keys().collect();
    keys.sort();
    let mut attr_str = String::new();
    for k in keys {
        if let Some(v) = attrs.get(k) {
            attr_str.push_str(&format!(" {}=\"{}\"", k, esc_attr(v)));
        }
    }
    format!("      <{tag}{attr_str}/>\n")
}

fn track_from_attrs(attrs: &HashMap<String, String>) -> RekordboxXmlTrack {
    let location = attrs.get("Location").cloned().unwrap_or_default();
    let usb_path = location_to_usb_path(&location);
    let fallback_title = usb_path
        .rsplit('/')
        .next()
        .unwrap_or("Track")
        .to_string();
    RekordboxXmlTrack {
        track_id: attrs.get("TrackID").cloned().unwrap_or_default(),
        usb_path,
        location,
        title: attrs
            .get("Name")
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or(fallback_title),
        artist: attrs
            .get("Artist")
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "Unknown Artist".to_string()),
        album: attrs.get("Album").filter(|s| !s.is_empty()).cloned(),
        genre: attrs.get("Genre").filter(|s| !s.is_empty()).cloned(),
        bpm: attrs
            .get("AverageBpm")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|b| *b > 0.0),
        musical_key: attrs.get("Tonality").filter(|s| !s.is_empty()).cloned(),
        duration_sec: attrs
            .get("TotalTime")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|d| *d > 0.0),
        bitrate_kbps: attrs.get("BitRate").and_then(|s| s.parse::<u32>().ok()),
        sample_rate: attrs.get("SampleRate").and_then(|s| s.parse::<u32>().ok()),
        file_size: attrs.get("Size").and_then(|s| s.parse::<u64>().ok()),
        year: attrs.get("Year").and_then(|s| s.parse::<u16>().ok()),
        comment: attrs.get("Comments").filter(|s| !s.is_empty()).cloned(),
        cue_points: Vec::new(),
        beat_grid: Vec::new(),
    }
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn build_rekordbox_xml(
    playlist_title: &str,
    tracks: &[RekordboxXmlBuildTrack],
    existing: Option<&ParsedRekordboxXml>,
    mode: ConflictStrategy,
) -> String {
    let mut track_list: Vec<RekordboxXmlTrack> = Vec::new();
    let mut idx_by_path: HashMap<String, usize> = HashMap::new();
    let mut next_id: u32 = 1;

    if let Some(ex) = existing {
        for t in &ex.tracks {
            if let Ok(n) = t.track_id.parse::<u32>() {
                next_id = next_id.max(n + 1);
            }
            let tid = if t.track_id.is_empty() {
                let id = next_id.to_string();
                next_id += 1;
                id
            } else {
                t.track_id.clone()
            };
            let list_idx = track_list.len();
            idx_by_path.insert(t.usb_path.to_ascii_lowercase(), list_idx);
            let mut copy = t.clone();
            copy.track_id = tid;
            track_list.push(copy);
        }
    }

    let mut target_ids: Vec<String> = Vec::with_capacity(tracks.len());
    for t in tracks {
        let usb = ensure_usb_relative_path(&t.usb_path);
        let key = usb.to_ascii_lowercase();
        let tid = if let Some(&list_idx) = idx_by_path.get(&key) {
            let slot = &mut track_list[list_idx];
            if !t.title.trim().is_empty() {
                slot.title = t.title.clone();
            }
            if !t.artist.trim().is_empty() && t.artist != "Unknown Artist" {
                slot.artist = t.artist.clone();
            }
            if t.album.is_some() {
                slot.album = t.album.clone();
            }
            if t.genre.is_some() {
                slot.genre = t.genre.clone();
            }
            if t.bpm.is_some() {
                slot.bpm = t.bpm;
            }
            if t.musical_key.is_some() {
                slot.musical_key = t.musical_key.clone();
            }
            if t.duration_sec.is_some() {
                slot.duration_sec = t.duration_sec;
            }
            if t.bitrate_kbps.is_some() {
                slot.bitrate_kbps = t.bitrate_kbps;
            }
            if t.sample_rate.is_some() {
                slot.sample_rate = t.sample_rate;
            }
            if t.file_size.is_some() {
                slot.file_size = t.file_size;
            }
            if t.year.is_some() {
                slot.year = t.year;
            }
            if t.comment.is_some() {
                slot.comment = t.comment.clone();
            }
            if !t.cue_points.is_empty() {
                slot.cue_points = t.cue_points.clone();
            }
            if slot.beat_grid.is_empty() && !t.beat_grid.is_empty() {
                slot.beat_grid = t.beat_grid.clone();
            }
            slot.track_id.clone()
        } else {
            let id = next_id.to_string();
            next_id += 1;
            let list_idx = track_list.len();
            idx_by_path.insert(key, list_idx);
            track_list.push(RekordboxXmlTrack {
                track_id: id.clone(),
                usb_path: usb.clone(),
                location: usb_path_to_rekordbox_location(&usb),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                genre: t.genre.clone(),
                bpm: t.bpm,
                musical_key: t.musical_key.clone(),
                duration_sec: t.duration_sec,
                bitrate_kbps: t.bitrate_kbps,
                sample_rate: t.sample_rate,
                file_size: t.file_size,
                year: t.year,
                comment: t.comment.clone(),
                cue_points: t.cue_points.clone(),
                beat_grid: t.beat_grid.clone(),
            });
            id
        };
        target_ids.push(tid);
    }

    // (folder_path, name, track_ids)
    let mut playlists: Vec<(String, String, Vec<String>)> = existing
        .map(|ex| {
            ex.playlists
                .iter()
                .map(|p| (p.folder_path.clone(), p.name.clone(), p.track_ids.clone()))
                .collect()
        })
        .unwrap_or_default();

    let mut final_title = playlist_title.trim().to_string();
    if final_title.is_empty() {
        final_title = "Setlist".to_string();
    }

    if mode == ConflictStrategy::Rename {
        let names: HashSet<String> = playlists
            .iter()
            .map(|(_, n, _)| n.to_ascii_lowercase())
            .collect();
        let base = final_title.clone();
        let mut idx = 2usize;
        while names.contains(&final_title.to_ascii_lowercase()) {
            final_title = format!("{base} ({idx})");
            idx += 1;
        }
    }

    let matched_pos = playlists
        .iter()
        .position(|(fp, n, _)| fp.is_empty() && n.eq_ignore_ascii_case(&final_title))
        .or_else(|| {
            playlists
                .iter()
                .position(|(_, n, _)| n.eq_ignore_ascii_case(&final_title))
        });

    if let Some(pos) = matched_pos {
        if mode == ConflictStrategy::Merge {
            let mut merged = playlists[pos].2.clone();
            let mut seen: HashSet<String> = merged.iter().cloned().collect();
            for tid in &target_ids {
                if seen.insert(tid.clone()) {
                    merged.push(tid.clone());
                }
            }
            playlists[pos].2 = merged;
        } else {
            playlists[pos].2 = target_ids;
        }
    } else {
        playlists.push((String::new(), final_title, target_ids));
    }

    let mut tracks_xml = String::new();
    for t in &track_list {
        let ext = t
            .usb_path
            .rsplit('.')
            .next()
            .unwrap_or("mp3")
            .to_ascii_uppercase();
        let kind = match ext.as_str() {
            "WAV" => "WAV File",
            "FLAC" => "FLAC File",
            "AIFF" | "AIF" => "AIFF File",
            "M4A" | "MP4" => "M4A File",
            _ => "MP3 File",
        };
        let loc = if t.location.is_empty() {
            usb_path_to_rekordbox_location(&t.usb_path)
        } else {
            t.location.clone()
        };
        let total_time = t.duration_sec.map(|d| d.round() as u64).unwrap_or(0);
        let bpm_str = t
            .bpm
            .filter(|b| *b > 0.0)
            .map(|b| format!("{b:.2}"))
            .unwrap_or_else(|| "0.00".into());
        let sr = t.sample_rate.unwrap_or(44100);
        let br = t.bitrate_kbps.unwrap_or(320);
        let sz = t.file_size.unwrap_or(0);
        let children = existing.and_then(|ex| ex.track_children_by_id.get(&t.track_id));
        let mut inner_children = String::new();
        if let Some(kids) = children {
            for kid in kids {
                inner_children.push_str(kid);
            }
        }
        if !inner_children.contains("<TEMPO") && !t.beat_grid.is_empty() {
            let fallback_bpm = t.bpm.filter(|b| *b > 0.0).unwrap_or(120.0);
            for (idx_m, m) in t.beat_grid.iter().enumerate() {
                if idx_m > 0 && idx_m % 16 != 0 && m.bpm <= 0.0 {
                    continue;
                }
                let mbpm = if (20.0..=300.0).contains(&m.bpm) {
                    m.bpm
                } else {
                    fallback_bpm
                };
                let battito = if (1..=8).contains(&m.beat_number) {
                    m.beat_number
                } else {
                    1
                };
                inner_children.push_str(&format!(
                    "      <TEMPO Inizio=\"{:.3}\" Bpm=\"{:.2}\" Metro=\"4/4\" Battito=\"{}\"/>\n",
                    m.position_sec.max(0.0),
                    mbpm,
                    battito
                ));
            }
        }
        let mut sorted_cues = t.cue_points.clone();
        sorted_cues.sort_by_key(|c| c.slot);
        for cue in &sorted_cues {
            if cue.slot > 7 || !cue.position_sec.is_finite() || cue.position_sec < 0.0 {
                continue;
            }
            let color_hex = if cue.color.trim().is_empty() {
                default_cue_color_hex(cue.slot)
            } else {
                cue.color.as_str()
            };
            let (r, g, b) = parse_hex_rgb(color_hex);
            let name = if cue.name.trim().is_empty() {
                format!("Cue {}", cue.slot + 1)
            } else {
                cue.name.trim().to_string()
            };
            inner_children.push_str(&format!(
                "      <POSITION_MARK Name=\"{}\" Type=\"0\" Start=\"{:.3}\" Num=\"{}\" Red=\"{r}\" Green=\"{g}\" Blue=\"{b}\"/>\n",
                esc_attr(&name),
                cue.position_sec,
                cue.slot
            ));
        }

        if !inner_children.is_empty() {
            tracks_xml.push_str(&format!(
                "    <TRACK TrackID=\"{}\" Name=\"{}\" Artist=\"{}\" Album=\"{}\" Genre=\"{}\" Kind=\"{}\" Size=\"{}\" TotalTime=\"{}\" Year=\"{}\" AverageBpm=\"{}\" BitRate=\"{}\" SampleRate=\"{}\" Comments=\"{}\" Tonality=\"{}\" Location=\"{}\">\n{}    </TRACK>\n",
                esc_attr(&t.track_id),
                esc_attr(&t.title),
                esc_attr(&t.artist),
                esc_attr(t.album.as_deref().unwrap_or("")),
                esc_attr(t.genre.as_deref().unwrap_or("")),
                kind,
                sz,
                total_time,
                t.year.unwrap_or(0),
                bpm_str,
                br,
                sr,
                esc_attr(t.comment.as_deref().unwrap_or("")),
                esc_attr(t.musical_key.as_deref().unwrap_or("")),
                esc_attr(&loc),
                inner_children
            ));
        } else {
            tracks_xml.push_str(&format!(
                "    <TRACK TrackID=\"{}\" Name=\"{}\" Artist=\"{}\" Album=\"{}\" Genre=\"{}\" Kind=\"{}\" Size=\"{}\" TotalTime=\"{}\" Year=\"{}\" AverageBpm=\"{}\" BitRate=\"{}\" SampleRate=\"{}\" Comments=\"{}\" Tonality=\"{}\" Location=\"{}\"/>\n",
                esc_attr(&t.track_id),
                esc_attr(&t.title),
                esc_attr(&t.artist),
                esc_attr(t.album.as_deref().unwrap_or("")),
                esc_attr(t.genre.as_deref().unwrap_or("")),
                kind,
                sz,
                total_time,
                t.year.unwrap_or(0),
                bpm_str,
                br,
                sr,
                esc_attr(t.comment.as_deref().unwrap_or("")),
                esc_attr(t.musical_key.as_deref().unwrap_or("")),
                esc_attr(&loc)
            ));
        }
    }

    let mut folder_groups: Vec<String> = Vec::new();
    let mut by_folder: HashMap<String, Vec<(String, Vec<String>)>> = HashMap::new();
    for (fp, name, ids) in playlists {
        if !by_folder.contains_key(&fp) {
            folder_groups.push(fp.clone());
        }
        by_folder.entry(fp).or_default().push((name, ids));
    }

    let mut nodes_xml = String::new();
    let mut root_count = 0usize;
    for fp in folder_groups {
        let items = by_folder.remove(&fp).unwrap_or_default();
        if fp.is_empty() {
            for (name, ids) in items {
                root_count += 1;
                nodes_xml.push_str(&format!(
                    "      <NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n",
                    esc_attr(&name),
                    ids.len()
                ));
                for tid in ids {
                    nodes_xml.push_str(&format!("        <TRACK Key=\"{}\"/>\n", esc_attr(&tid)));
                }
                nodes_xml.push_str("      </NODE>\n");
            }
        } else {
            root_count += 1;
            let segments: Vec<&str> = fp.split(" / ").filter(|s| !s.is_empty()).collect();
            for (depth, seg) in segments.iter().enumerate() {
                let indent = "  ".repeat(3 + depth);
                let count = if depth == segments.len() - 1 { items.len() } else { 1 };
                nodes_xml.push_str(&format!(
                    "{indent}<NODE Type=\"0\" Name=\"{}\" Count=\"{count}\">\n",
                    esc_attr(seg)
                ));
            }
            let pl_indent = "  ".repeat(3 + segments.len());
            for (name, ids) in items {
                nodes_xml.push_str(&format!(
                    "{pl_indent}<NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n",
                    esc_attr(&name),
                    ids.len()
                ));
                for tid in ids {
                    nodes_xml.push_str(&format!("{pl_indent}  <TRACK Key=\"{}\"/>\n", esc_attr(&tid)));
                }
                nodes_xml.push_str(&format!("{pl_indent}</NODE>\n"));
            }
            for depth in (0..segments.len()).rev() {
                let indent = "  ".repeat(3 + depth);
                nodes_xml.push_str(&format!("{indent}</NODE>\n"));
            }
        }
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DJ_PLAYLISTS Version=\"1.0.0\">\n  <PRODUCT Name=\"rekordbox\" Version=\"6.8.0\" Company=\"AlphaTheta\"/>\n  <COLLECTION Entries=\"{}\">\n{}  </COLLECTION>\n  <PLAYLISTS>\n    <NODE Type=\"0\" Name=\"ROOT\" Count=\"{}\">\n{}    </NODE>\n  </PLAYLISTS>\n</DJ_PLAYLISTS>\n",
        track_list.len(),
        tracks_xml,
        root_count,
        nodes_xml
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rekordbox_xml_roundtrip() {
        let xml = build_rekordbox_xml(
            "Sunset Mix",
            &[RekordboxXmlBuildTrack {
                usb_path: "Contents/DJ/Cafe del Mar.mp3".into(),
                title: "Cafe del Mar".into(),
                artist: "Energy 52".into(),
                album: Some("Classic".into()),
                genre: Some("Trance".into()),
                bpm: Some(132.0),
                musical_key: Some("6A".into()),
                duration_sec: Some(410.0),
                bitrate_kbps: Some(320),
                sample_rate: Some(44100),
                file_size: Some(12_345_678),
                year: Some(1993),
                comment: Some("Original".into()),
                cue_points: vec![StudioCuePoint {
                    slot: 0,
                    position_sec: 16.25,
                    name: "Intro".into(),
                    color: "#e8590c".into(),
                }],
                beat_grid: Vec::new(),
            }],
            None,
            ConflictStrategy::Update,
        );

        let parsed = parse_rekordbox_xml(&xml);
        assert_eq!(parsed.tracks.len(), 1);
        assert_eq!(parsed.tracks[0].usb_path, "Contents/DJ/Cafe del Mar.mp3");
        assert_eq!(parsed.tracks[0].cue_points.len(), 1);
        assert_eq!(parsed.tracks[0].cue_points[0].slot, 0);
        assert!((parsed.tracks[0].cue_points[0].position_sec - 16.25).abs() < 0.002);
        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.playlists[0].name, "Sunset Mix");
        assert_eq!(
            parsed.playlists[0].track_usb_paths,
            vec!["Contents/DJ/Cafe del Mar.mp3"]
        );

        // Regression: preserve folder hierarchy and POSITION_MARK/TEMPO children
        let nested_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<DJ_PLAYLISTS Version="1.0.0">
  <COLLECTION Entries="1">
    <TRACK TrackID="7" Name="Cafe del Mar" Artist="Energy 52" Location="file://localhost/Contents/DJ/Cafe%20del%20Mar.mp3">
      <TEMPO Inizio="0.100" Bpm="132.00" Metro="4/4" Battito="1"/>
      <POSITION_MARK Name="Intro" Type="0" Start="0.100" Num="0"/>
    </TRACK>
  </COLLECTION>
  <PLAYLISTS>
    <NODE Type="0" Name="ROOT" Count="1">
      <NODE Type="0" Name="Club" Count="1">
        <NODE Name="Warmup" Type="1" KeyType="0" Entries="1">
          <TRACK Key="7"/>
        </NODE>
      </NODE>
    </NODE>
  </PLAYLISTS>
</DJ_PLAYLISTS>"#;
        let ex = parse_rekordbox_xml(nested_xml);
        assert_eq!(ex.tracks[0].beat_grid.len(), 1);
        assert!((ex.tracks[0].beat_grid[0].position_sec - 0.1).abs() < 1e-4);
        assert!((ex.tracks[0].beat_grid[0].bpm - 132.0).abs() < 1e-4);
        assert_eq!(ex.tracks[0].beat_grid[0].beat_number, 1);
        let rebuilt = build_rekordbox_xml("New Root Set", &[], Some(&ex), ConflictStrategy::Update);
        let re_parsed = parse_rekordbox_xml(&rebuilt);
        let warmup = re_parsed.playlists.iter().find(|p| p.name == "Warmup").unwrap();
        assert_eq!(warmup.folder_path, "Club");
        assert!(rebuilt.contains("<POSITION_MARK"));
        assert!(rebuilt.contains("<TEMPO"));
    }

    #[test]
    fn test_location_to_fs_path_cross_platform() {
        assert_eq!(
            location_to_fs_path("file://localhost/Users/dj/My%20Set/track.mp3"),
            "/Users/dj/My Set/track.mp3"
        );
        assert_eq!(
            location_to_fs_path("file:///home/dj/Music/track.flac"),
            "/home/dj/Music/track.flac"
        );
        assert_eq!(
            location_to_fs_path("file://localhost/C:/Users/DJ%20User/Music/track.mp3"),
            "C:/Users/DJ User/Music/track.mp3"
        );
        assert_eq!(
            location_to_fs_path("file://localhostC:\\Users\\DJ\\track.mp3"),
            "C:/Users/DJ/track.mp3"
        );
    }
}
