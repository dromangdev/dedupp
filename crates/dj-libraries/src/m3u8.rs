//! Universal M3U8 playlist & VirtualDJ XML (`database.xml`) codecs.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::types::{default_cue_color_hex, StudioCuePoint};
use crate::utils::{ensure_usb_relative_path, normalize_path_separators};

#[derive(Debug, Clone)]
pub struct M3u8Track {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub duration_sec: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ParsedM3u8 {
    pub tracks: Vec<M3u8Track>,
}

pub fn parse_m3u8(content: &str) -> ParsedM3u8 {
    parse_m3u8_inner(content, true)
}

pub fn parse_m3u8_raw_paths(content: &str) -> ParsedM3u8 {
    parse_m3u8_inner(content, false)
}

fn parse_m3u8_inner(content: &str, normalize_for_usb: bool) -> ParsedM3u8 {
    let lines: Vec<String> = content
        .replace("\r\n", "\n")
        .split('\n')
        .map(|l| l.trim().to_string())
        .collect();
    let mut tracks = Vec::new();
    let mut pending_duration: Option<f64> = None;
    let mut pending_artist = String::new();
    let mut pending_title = String::new();

    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF:") {
            let rest = line.trim_start_matches("#EXTINF:");
            let (dur_str, label) = match rest.split_once(',') {
                Some((d, l)) => (d.trim(), l.trim()),
                None => (rest.trim(), ""),
            };
            if let Ok(d) = dur_str.parse::<f64>() {
                if d > 0.0 {
                    pending_duration = Some(d);
                }
            }
            if let Some((artist, title)) = label.split_once(" - ") {
                pending_artist = artist.trim().to_string();
                pending_title = title.trim().to_string();
            } else {
                pending_artist.clear();
                pending_title = label.to_string();
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let path = if normalize_for_usb {
            ensure_usb_relative_path(&line)
        } else {
            normalize_path_separators(&line)
        };
        let fallback_title = path.rsplit('/').next().unwrap_or("Track").to_string();
        tracks.push(M3u8Track {
            path,
            title: if pending_title.is_empty() {
                fallback_title
            } else {
                pending_title.clone()
            },
            artist: if pending_artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                pending_artist.clone()
            },
            duration_sec: pending_duration,
        });
        pending_duration = None;
        pending_artist.clear();
        pending_title.clear();
    }

    ParsedM3u8 { tracks }
}

pub fn build_m3u8(tracks: &[M3u8Track], m3u_folder_depth: usize) -> String {
    let prefix = "../".repeat(m3u_folder_depth);
    let mut lines = vec!["#EXTM3U".to_string()];
    for t in tracks {
        let dur = t
            .duration_sec
            .map(|d| d.round() as i64)
            .filter(|d| *d > 0)
            .unwrap_or(-1);
        let artist = if t.artist.is_empty() {
            "Unknown Artist"
        } else {
            &t.artist
        };
        let title = if t.title.is_empty() {
            "Track"
        } else {
            &t.title
        };
        let rel = ensure_usb_relative_path(&t.path);
        lines.push(format!("#EXTINF:{dur},{artist} - {title}"));
        lines.push(format!("{prefix}{rel}"));
    }
    format!("{}\n", lines.join("\n"))
}

// ============================================================================
// VirtualDJ database.xml
// ============================================================================

#[derive(Debug, Clone)]
pub struct VirtualDjTrack {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub file_size: Option<u64>,
    pub cue_points: Vec<StudioCuePoint>,
}

#[derive(Debug, Clone)]
pub struct VirtualDjPlaylist {
    pub name: String,
    pub track_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedVirtualDjXml {
    pub songs: Vec<VirtualDjTrack>,
    pub playlists: Vec<VirtualDjPlaylist>,
    pub extra_song_children: HashMap<String, Vec<String>>,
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

fn normalize_vdj_usb_path(raw: &str) -> String {
    let mut s = normalize_path_separators(raw);
    if let Some(stripped) = s.strip_prefix("./") {
        s = stripped.to_string();
    }
    ensure_usb_relative_path(&s)
}

pub fn parse_virtualdj_database_xml(xml_content: &str) -> ParsedVirtualDjXml {
    let mut reader = Reader::from_reader(Cursor::new(xml_content.as_bytes()));
    reader.config_mut().trim_text(true);

    let mut songs = Vec::new();
    let mut playlists = Vec::new();
    let mut extra_song_children: HashMap<String, Vec<String>> = HashMap::new();
    let mut current_song: Option<VirtualDjTrack> = None;
    let mut current_song_extras: Vec<String> = Vec::new();
    let mut current_playlist: Option<VirtualDjPlaylist> = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = attr_map(e);
                match tag.as_str() {
                    "Song" if current_playlist.is_none() => {
                        let fp = attrs.get("FilePath").map(|s| s.as_str()).unwrap_or("");
                        let usb_path = normalize_vdj_usb_path(fp);
                        let file_size = attrs.get("FileSize").and_then(|s| s.parse::<u64>().ok());
                        let fallback_title = usb_path
                            .rsplit('/')
                            .next()
                            .unwrap_or("Track")
                            .to_string();
                        current_song_extras.clear();
                        current_song = Some(VirtualDjTrack {
                            usb_path,
                            title: fallback_title,
                            artist: "Unknown Artist".to_string(),
                            genre: None,
                            bpm: None,
                            musical_key: None,
                            duration_sec: None,
                            file_size,
                            cue_points: Vec::new(),
                        });
                    }
                    "Playlist" | "PlayList" => {
                        let name = attrs
                            .get("Name")
                            .cloned()
                            .unwrap_or_else(|| "Playlist".to_string());
                        current_playlist = Some(VirtualDjPlaylist {
                            name,
                            track_paths: Vec::new(),
                        });
                    }
                    _ => apply_vdj_child_tag(&tag, &attrs, &mut current_song, &mut current_playlist, &mut current_song_extras),
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = attr_map(e);
                if tag == "Song" && current_playlist.is_some() {
                    if let Some(fp) = attrs.get("FilePath").filter(|s| !s.is_empty()) {
                        if let Some(pl) = current_playlist.as_mut() {
                            pl.track_paths.push(normalize_vdj_usb_path(fp));
                        }
                    }
                } else if tag == "Song" {
                    let fp = attrs.get("FilePath").map(|s| s.as_str()).unwrap_or("");
                    let usb_path = normalize_vdj_usb_path(fp);
                    if !usb_path.is_empty() {
                        songs.push(VirtualDjTrack {
                            title: usb_path.rsplit('/').next().unwrap_or("Track").to_string(),
                            usb_path,
                            artist: "Unknown Artist".to_string(),
                            genre: None,
                            bpm: None,
                            musical_key: None,
                            duration_sec: None,
                            file_size: attrs.get("FileSize").and_then(|s| s.parse::<u64>().ok()),
                            cue_points: Vec::new(),
                        });
                    }
                } else {
                    apply_vdj_child_tag(&tag, &attrs, &mut current_song, &mut current_playlist, &mut current_song_extras);
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match tag.as_str() {
                    "Song" if current_playlist.is_none() => {
                        if let Some(song) = current_song.take() {
                            if !song.usb_path.is_empty() {
                                if !current_song_extras.is_empty() {
                                    extra_song_children.insert(
                                        song.usb_path.to_ascii_lowercase(),
                                        std::mem::take(&mut current_song_extras),
                                    );
                                }
                                songs.push(song);
                            }
                        }
                        current_song_extras.clear();
                    }
                    "Playlist" | "PlayList" => {
                        if let Some(pl) = current_playlist.take() {
                            playlists.push(pl);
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

    ParsedVirtualDjXml {
        songs,
        playlists,
        extra_song_children,
    }
}

fn format_empty_xml_tag(tag: &str, attrs: &HashMap<String, String>) -> String {
    let mut keys: Vec<&String> = attrs.keys().collect();
    keys.sort();
    let mut attr_str = String::new();
    for k in keys {
        if let Some(v) = attrs.get(k) {
            attr_str.push_str(&format!(" {}=\"{}\"", k, esc_attr(v)));
        }
    }
    format!("    <{tag}{attr_str}/>\n")
}

fn apply_vdj_child_tag(
    tag: &str,
    attrs: &HashMap<String, String>,
    current_song: &mut Option<VirtualDjTrack>,
    current_playlist: &mut Option<VirtualDjPlaylist>,
    current_song_extras: &mut Vec<String>,
) {
    if let Some(pl) = current_playlist.as_mut() {
        if tag == "Song" || tag == "Track" {
            if let Some(fp) = attrs.get("FilePath").filter(|s| !s.is_empty()) {
                pl.track_paths.push(normalize_vdj_usb_path(fp));
            }
        }
        return;
    }

    let Some(song) = current_song.as_mut() else {
        return;
    };

    match tag {
        "Tags" => {
            if let Some(t) = attrs.get("Title").filter(|s| !s.is_empty()) {
                song.title = t.clone();
            }
            if let Some(a) = attrs.get("Author").filter(|s| !s.is_empty()) {
                song.artist = a.clone();
            }
            if let Some(g) = attrs.get("Genre").filter(|s| !s.is_empty()) {
                song.genre = Some(g.clone());
            }
            if let Some(k) = attrs.get("Key").filter(|s| !s.is_empty()) {
                song.musical_key = Some(k.clone());
            }
            if let Some(b) = attrs.get("Bpm").and_then(|s| s.parse::<f64>().ok()) {
                if b > 0.0 {
                    song.bpm = Some((b * 100.0).round() / 100.0);
                }
            }
        }
        "Infos" => {
            if let Some(len) = attrs.get("SongLength").and_then(|s| s.parse::<f64>().ok()) {
                if len > 0.0 {
                    song.duration_sec = Some(len);
                }
            }
        }
        "Scan" => {
            // VirtualDJ stores seconds-per-beat in Scan/@Bpm
            if let Some(spb) = attrs.get("Bpm").and_then(|s| s.parse::<f64>().ok()) {
                if spb > 0.0 {
                    song.bpm = Some(((60.0 / spb) * 100.0).round() / 100.0);
                }
            }
        }
        "Poi" => {
            if let Some(cue) = parse_vdj_hotcue(attrs) {
                if let Some(existing) = song.cue_points.iter_mut().find(|c| c.slot == cue.slot) {
                    *existing = cue;
                } else {
                    song.cue_points.push(cue);
                    song.cue_points.sort_by_key(|c| c.slot);
                }
            } else {
                current_song_extras.push(format_empty_xml_tag(tag, attrs));
            }
        }
        "Comment" | "Link" => {
            current_song_extras.push(format_empty_xml_tag(tag, attrs));
        }
        _ => {}
    }
}

fn parse_vdj_hotcue(attrs: &HashMap<String, String>) -> Option<StudioCuePoint> {
    let cue_type = attrs.get("Type").map(|s| s.as_str()).unwrap_or("cue");
    if !cue_type.eq_ignore_ascii_case("cue") {
        return None;
    }
    let num: i32 = attrs.get("Num")?.parse().ok()?;
    if !(1..=8).contains(&num) {
        return None;
    }
    let pos: f64 = attrs.get("Pos")?.parse().ok()?;
    if !pos.is_finite() || pos < 0.0 {
        return None;
    }
    let slot = (num - 1) as u8;
    let name = attrs.get("Name").cloned().unwrap_or_default();
    let color = attrs
        .get("Point")
        .or_else(|| attrs.get("Color"))
        .filter(|s| s.starts_with('#') && s.len() >= 7)
        .map(|s| s[..7].to_string())
        .unwrap_or_else(|| default_cue_color_hex(slot).to_string());
    Some(StudioCuePoint {
        slot,
        position_sec: pos,
        name,
        color,
    })
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn build_virtualdj_database_xml(
    tracks: &[VirtualDjTrack],
    existing: Option<&ParsedVirtualDjXml>,
) -> String {
    let mut by_path: HashMap<String, VirtualDjTrack> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Some(ex) = existing {
        for s in &ex.songs {
            let p = ensure_usb_relative_path(&s.usb_path);
            let k = p.to_ascii_lowercase();
            if seen.insert(k.clone()) {
                order.push(k.clone());
            }
            by_path.insert(k, s.clone());
        }
    }

    for t in tracks {
        let p = ensure_usb_relative_path(&t.usb_path);
        let k = p.to_ascii_lowercase();
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        let mut merged = t.clone();
        if merged.cue_points.is_empty() {
            if let Some(old) = by_path.get(&k) {
                merged.cue_points = old.cue_points.clone();
            }
        }
        by_path.insert(k, merged);
    }

    let mut songs_xml = String::new();
    for key in &order {
        let Some(t) = by_path.get(key) else {
            continue;
        };
        let rel = ensure_usb_relative_path(&t.usb_path);
        let file_size_attr = t
            .file_size
            .map(|sz| format!(" FileSize=\"{sz}\""))
            .unwrap_or_default();
        let genre_attr = t
            .genre
            .as_deref()
            .map(|g| format!(" Genre=\"{}\"", esc_attr(g)))
            .unwrap_or_default();
        let bpm_tag_attr = t
            .bpm
            .filter(|b| *b > 0.0)
            .map(|b| format!(" Bpm=\"{:.2}\"", b))
            .unwrap_or_default();
        let key_attr = t
            .musical_key
            .as_deref()
            .map(|k| format!(" Key=\"{}\"", esc_attr(k)))
            .unwrap_or_default();
        let len_attr = t
            .duration_sec
            .filter(|d| *d > 0.0)
            .map(|d| format!(" SongLength=\"{:.3}\"", d))
            .unwrap_or_default();
        let scan_line = t
            .bpm
            .filter(|b| *b > 0.0)
            .map(|b| {
                let spb = 60.0 / b;
                format!(
                    "    <Scan Version=\"801\" Bpm=\"{spb:.6}\" AltBpm=\"{spb:.6}\" Volume=\"1.000000\"/>\n"
                )
            })
            .unwrap_or_default();

        let mut extra_lines: String = existing
            .and_then(|ex| ex.extra_song_children.get(key))
            .map(|items| items.join(""))
            .unwrap_or_default();
        let mut sorted_cues = t.cue_points.clone();
        sorted_cues.sort_by_key(|c| c.slot);
        for cue in &sorted_cues {
            if cue.slot > 7 || !cue.position_sec.is_finite() || cue.position_sec < 0.0 {
                continue;
            }
            let name = if cue.name.trim().is_empty() {
                format!("Cue {}", cue.slot + 1)
            } else {
                cue.name.trim().to_string()
            };
            let color = if cue.color.trim().is_empty() {
                default_cue_color_hex(cue.slot)
            } else {
                cue.color.as_str()
            };
            extra_lines.push_str(&format!(
                "    <Poi Name=\"{}\" Pos=\"{:.3}\" Type=\"cue\" Num=\"{}\" Point=\"{}\"/>\n",
                esc_attr(&name),
                cue.position_sec,
                cue.slot + 1,
                esc_attr(color)
            ));
        }

        songs_xml.push_str(&format!(
            "  <Song FilePath=\"{}\"{}>\n    <Tags Author=\"{}\" Title=\"{}\"{}{}{}/>\n    <Infos{}/>\n{}{}  </Song>\n",
            esc_attr(&format!("./{rel}")),
            file_size_attr,
            esc_attr(if t.artist.is_empty() { "Unknown Artist" } else { &t.artist }),
            esc_attr(if t.title.is_empty() { "Track" } else { &t.title }),
            genre_attr,
            bpm_tag_attr,
            key_attr,
            len_attr,
            scan_line,
            extra_lines
        ));
    }

    let mut playlists_xml = String::new();
    if let Some(ex) = existing {
        for pl in &ex.playlists {
            let mut items = String::new();
            for tp in &pl.track_paths {
                let rel = ensure_usb_relative_path(tp);
                items.push_str(&format!("    <Song FilePath=\"{}\"/>\n", esc_attr(&format!("./{rel}"))));
            }
            playlists_xml.push_str(&format!(
                "  <Playlist Name=\"{}\">\n{}  </Playlist>\n",
                esc_attr(&pl.name),
                items
            ));
        }
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VirtualDJ_Database Version=\"8.5\">\n{songs_xml}{playlists_xml}</VirtualDJ_Database>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_m3u8_roundtrip() {
        let m3u = build_m3u8(
            &[M3u8Track {
                path: "Music/Deep/Tune.mp3".into(),
                title: "Tune".into(),
                artist: "Producer".into(),
                duration_sec: Some(212.0),
            }],
            1,
        );
        assert!(m3u.contains("../Music/Deep/Tune.mp3"));
        let parsed = parse_m3u8(&m3u);
        assert_eq!(parsed.tracks.len(), 1);
        assert_eq!(parsed.tracks[0].path, "Music/Deep/Tune.mp3");
        assert_eq!(parsed.tracks[0].artist, "Producer");
        assert_eq!(parsed.tracks[0].title, "Tune");
        assert_eq!(parsed.tracks[0].duration_sec, Some(212.0));
    }

    #[test]
    fn test_virtualdj_xml_roundtrip() {
        let xml = build_virtualdj_database_xml(
            &[VirtualDjTrack {
                usb_path: "Music/Track.wav".into(),
                title: "Track".into(),
                artist: "Artist X".into(),
                genre: Some("House".into()),
                bpm: Some(125.0),
                musical_key: Some("4A".into()),
                duration_sec: Some(310.0),
                file_size: Some(45_000_000),
                cue_points: vec![StudioCuePoint {
                    slot: 2,
                    position_sec: 96.5,
                    name: "Break".into(),
                    color: "#2b8a3e".into(),
                }],
            }],
            None,
        );
        let parsed = parse_virtualdj_database_xml(&xml);
        assert_eq!(parsed.songs.len(), 1);
        assert_eq!(parsed.songs[0].usb_path, "Music/Track.wav");
        assert_eq!(parsed.songs[0].bpm, Some(125.0));
        assert_eq!(parsed.songs[0].musical_key.as_deref(), Some("4A"));
        assert_eq!(parsed.songs[0].cue_points.len(), 1);
        assert_eq!(parsed.songs[0].cue_points[0].slot, 2);
        assert!((parsed.songs[0].cue_points[0].position_sec - 96.5).abs() < 0.01);

        // Regression: preserve existing playlists and <Poi> cue points on rebuild
        let existing_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<VirtualDJ_Database Version="8.5">
  <Song FilePath="./Music/Track.wav" FileSize="45000000">
    <Tags Author="Artist X" Title="Track" Bpm="125.00" Key="4A"/>
    <Infos SongLength="310.000"/>
    <Poi Name="Drop" Pos="64.5" Type="cue"/>
  </Song>
  <Playlist Name="Saved VDJ Set">
    <Song FilePath="./Music/Track.wav"/>
  </Playlist>
</VirtualDJ_Database>"#;
        let parsed_ex = parse_virtualdj_database_xml(existing_xml);
        let rebuilt = build_virtualdj_database_xml(&[], Some(&parsed_ex));
        let parsed_rebuilt = parse_virtualdj_database_xml(&rebuilt);
        assert_eq!(parsed_rebuilt.playlists.len(), 1);
        assert_eq!(parsed_rebuilt.playlists[0].name, "Saved VDJ Set");
        assert!(rebuilt.contains("<Poi "));
    }
}
