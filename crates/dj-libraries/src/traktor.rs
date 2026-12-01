//! Traktor Pro `collection.nml` parser and writer (`NML VERSION="19"`).

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::types::{default_cue_color_hex, ConflictStrategy, StudioCuePoint};
use crate::utils::{ensure_usb_relative_path, normalize_path_separators};

#[derive(Debug, Clone)]
pub struct TraktorEntry {
    pub primary_key: String,
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate: Option<u32>,
    pub comment: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
    pub extra_children: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TraktorPlaylist {
    pub name: String,
    pub folder_path: String,
    pub uuid: Option<String>,
    pub track_keys: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedTraktorNml {
    pub entries: Vec<TraktorEntry>,
    pub playlists: Vec<TraktorPlaylist>,
    pub raw_xml: String,
}

#[derive(Debug, Clone)]
pub struct TraktorBuildTrack {
    pub usb_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub comment: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
}

/// Converts Traktor `/:dir/:file` primary key or `<LOCATION DIR="/:dir/:" FILE="name"/>`
/// into a normalized relative USB path.
pub fn traktor_primary_key_to_usb_path(primary_key: &str) -> String {
    let cleaned = primary_key
        .replace("/:", "/")
        .replace(":/", "/")
        .replace('\\', "/");
    ensure_usb_relative_path(&cleaned)
}

/// Converts a relative USB path (`Contents/Track.mp3`) into `(dir, file)` where `dir`
/// uses Traktor's `/:dir/:` segment format.
pub fn usb_path_to_traktor_key(usb_path: &str) -> (String, String, String) {
    let rel = ensure_usb_relative_path(usb_path);
    let mut parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
    let file = parts.pop().unwrap_or("track.mp3").to_string();
    let traktor_dir = if parts.is_empty() {
        "/:".to_string()
    } else {
        format!("/:{}/:", parts.join("/:"))
    };
    let primary_key = format!("{traktor_dir}{file}");
    (traktor_dir, file, primary_key)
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

pub fn parse_traktor_nml(xml_content: &str) -> ParsedTraktorNml {
    let mut reader = Reader::from_reader(Cursor::new(xml_content.as_bytes()));
    reader.config_mut().trim_text(true);

    let mut entries = Vec::new();
    let mut playlists = Vec::new();

    let mut current_entry: Option<TraktorEntry> = None;
    let mut playlist_stack: Vec<TraktorPlaylist> = Vec::new();
    let mut node_kind_stack: Vec<bool> = Vec::new(); // true = folder, false = playlist
    let mut folder_stack: Vec<String> = Vec::new();
    let mut in_playlist_element = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_uppercase();
                let attrs = attr_map(e);
                match name.as_str() {
                    "ENTRY" if !in_playlist_element => {
                        let title = attrs.get("TITLE").cloned().unwrap_or_default();
                        let artist = attrs.get("ARTIST").cloned().unwrap_or_default();
                        current_entry = Some(TraktorEntry {
                            primary_key: String::new(),
                            usb_path: String::new(),
                            title,
                            artist,
                            album: None,
                            genre: None,
                            bpm: None,
                            musical_key: None,
                            duration_sec: None,
                            bitrate: None,
                            comment: None,
                            cue_points: Vec::new(),
                            extra_children: Vec::new(),
                        });
                    }
                    "NODE" => {
                        let node_type = attrs.get("TYPE").map(|s| s.to_ascii_uppercase());
                        if node_type.as_deref() == Some("PLAYLIST") {
                            let pl_name = attrs
                                .get("NAME")
                                .cloned()
                                .unwrap_or_else(|| "Traktor Playlist".to_string());
                            let folder_path = folder_stack
                                .iter()
                                .filter(|f| f.as_str() != "$ROOT")
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(" / ");
                            node_kind_stack.push(false);
                            playlist_stack.push(TraktorPlaylist {
                                name: pl_name,
                                folder_path,
                                uuid: None,
                                track_keys: Vec::new(),
                            });
                        } else {
                            let fname = attrs.get("NAME").cloned().unwrap_or_default();
                            node_kind_stack.push(true);
                            folder_stack.push(fname);
                        }
                    }
                    "PLAYLIST" => {
                        in_playlist_element = true;
                        if let Some(pl) = playlist_stack.last_mut() {
                            if pl.uuid.is_none() {
                                pl.uuid = attrs.get("UUID").cloned();
                            }
                        }
                    }
                    _ => handle_traktor_leaf_attrs(
                        &name,
                        &attrs,
                        &mut current_entry,
                        &mut playlist_stack,
                        in_playlist_element,
                    ),
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_uppercase();
                let attrs = attr_map(e);
                handle_traktor_leaf_attrs(
                    &name,
                    &attrs,
                    &mut current_entry,
                    &mut playlist_stack,
                    in_playlist_element,
                );
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_uppercase();
                match name.as_str() {
                    "ENTRY" if !in_playlist_element => {
                        if let Some(mut entry) = current_entry.take() {
                            if !entry.usb_path.is_empty() || !entry.title.is_empty() {
                                if entry.title.is_empty() {
                                    entry.title = entry
                                        .usb_path
                                        .rsplit('/')
                                        .next()
                                        .unwrap_or("Unknown")
                                        .to_string();
                                }
                                entries.push(entry);
                            }
                        }
                    }
                    "PLAYLIST" => {
                        in_playlist_element = false;
                    }
                    "NODE" => {
                        if let Some(is_folder) = node_kind_stack.pop() {
                            if is_folder {
                                folder_stack.pop();
                            } else if let Some(pl) = playlist_stack.pop() {
                                if !pl.track_keys.is_empty() || !pl.name.is_empty() {
                                    playlists.push(pl);
                                }
                            }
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

    ParsedTraktorNml {
        entries,
        playlists,
        raw_xml: xml_content.to_string(),
    }
}

fn handle_traktor_leaf_attrs(
    tag: &str,
    attrs: &HashMap<String, String>,
    current_entry: &mut Option<TraktorEntry>,
    playlist_stack: &mut [TraktorPlaylist],
    in_playlist_element: bool,
) {
    if in_playlist_element && tag == "PRIMARYKEY" {
        if let Some(key) = attrs.get("KEY") {
            let clean_key = normalize_path_separators(key);
            if let Some(pl) = playlist_stack.last_mut() {
                pl.track_keys.push(clean_key);
            }
        }
        return;
    }

    let Some(entry) = current_entry.as_mut() else {
        return;
    };

    match tag {
        "LOCATION" => {
            let dir = attrs.get("DIR").map(|s| s.as_str()).unwrap_or("");
            let file = attrs.get("FILE").map(|s| s.as_str()).unwrap_or("");
            let combined = format!("{dir}{file}");
            entry.primary_key = normalize_path_separators(&combined);
            entry.usb_path = traktor_primary_key_to_usb_path(&combined);
        }
        "ALBUM" => {
            if let Some(t) = attrs.get("TITLE").filter(|s| !s.is_empty()) {
                entry.album = Some(t.clone());
            }
        }
        "INFO" => {
            if let Some(g) = attrs.get("GENRE").filter(|s| !s.is_empty()) {
                entry.genre = Some(g.clone());
            }
            if let Some(k) = attrs.get("KEY").filter(|s| !s.is_empty()) {
                entry.musical_key = Some(k.clone());
            }
            if let Some(c) = attrs.get("COMMENT").filter(|s| !s.is_empty()) {
                entry.comment = Some(c.clone());
            }
            if let Some(p) = attrs.get("PLAYTIME").and_then(|s| s.parse::<f64>().ok()) {
                entry.duration_sec = Some(p);
            }
            if let Some(br) = attrs.get("BITRATE").and_then(|s| s.parse::<u32>().ok()) {
                entry.bitrate = Some(br);
            }
        }
        "TEMPO" => {
            if let Some(bpm) = attrs.get("BPM").and_then(|s| s.parse::<f64>().ok()) {
                entry.bpm = Some((bpm * 100.0).round() / 100.0);
            }
        }
        "CUE_V2" => {
            if let Some(cue) = parse_traktor_cue_v2(&attrs) {
                if let Some(existing) = entry.cue_points.iter_mut().find(|c| c.slot == cue.slot) {
                    *existing = cue;
                } else {
                    entry.cue_points.push(cue);
                    entry.cue_points.sort_by_key(|c| c.slot);
                }
            } else {
                push_traktor_extra_child(tag, &attrs, &mut entry.extra_children);
            }
        }
        "LOUDNESS" | "MUSICAL_KEY" => {
            push_traktor_extra_child(tag, &attrs, &mut entry.extra_children);
        }
        _ => {}
    }
}

fn parse_traktor_cue_v2(attrs: &HashMap<String, String>) -> Option<StudioCuePoint> {
    let cue_type = attrs.get("TYPE").map(|s| s.as_str()).unwrap_or("0");
    if cue_type != "0" {
        return None;
    }
    let hotcue: i32 = attrs.get("HOTCUE")?.parse().ok()?;
    if !(0..=7).contains(&hotcue) {
        return None;
    }
    let start_ms: f64 = attrs.get("START")?.parse().ok()?;
    if !start_ms.is_finite() || start_ms < 0.0 {
        return None;
    }
    let slot = hotcue as u8;
    let name = attrs.get("NAME").cloned().unwrap_or_default();
    Some(StudioCuePoint {
        slot,
        position_sec: start_ms / 1000.0,
        name,
        color: default_cue_color_hex(slot).to_string(),
    })
}

fn push_traktor_extra_child(
    tag: &str,
    attrs: &HashMap<String, String>,
    extra_children: &mut Vec<String>,
) {
    let mut keys: Vec<&String> = attrs.keys().collect();
    keys.sort();
    let mut attr_str = String::new();
    for k in keys {
        if let Some(v) = attrs.get(k) {
            attr_str.push_str(&format!(" {}=\"{}\"", k, esc_attr(v)));
        }
    }
    extra_children.push(format!("      <{tag}{attr_str}/>\n"));
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn build_traktor_nml(
    playlist_title: &str,
    tracks: &[TraktorBuildTrack],
    existing: Option<&ParsedTraktorNml>,
    mode: ConflictStrategy,
) -> String {
    let mut entries_by_key: HashMap<String, TraktorEntry> = HashMap::new();
    let mut entry_order: Vec<String> = Vec::new();
    let mut existing_playlists: Vec<TraktorPlaylist> = Vec::new();

    if let Some(ex) = existing {
        for e in &ex.entries {
            let key = if e.primary_key.is_empty() {
                usb_path_to_traktor_key(&e.usb_path).2
            } else {
                e.primary_key.clone()
            };
            let lookup = key.to_ascii_lowercase();
            if !entries_by_key.contains_key(&lookup) {
                entry_order.push(lookup.clone());
            }
            entries_by_key.insert(lookup, e.clone());
        }
        existing_playlists = ex.playlists.clone();
    }

    let mut target_keys = Vec::with_capacity(tracks.len());
    for t in tracks {
        let (_, _, pk) = usb_path_to_traktor_key(&t.usb_path);
        let lookup = pk.to_ascii_lowercase();
        if !entries_by_key.contains_key(&lookup) {
            entry_order.push(lookup.clone());
        }
        let previous = entries_by_key.get(&lookup);
        let preserved_children = previous
            .map(|old| old.extra_children.clone())
            .unwrap_or_default();
        let effective_cues = if !t.cue_points.is_empty() {
            t.cue_points.clone()
        } else {
            previous.map(|old| old.cue_points.clone()).unwrap_or_default()
        };
        entries_by_key.insert(
            lookup,
            TraktorEntry {
                primary_key: pk.clone(),
                usb_path: ensure_usb_relative_path(&t.usb_path),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                genre: t.genre.clone(),
                bpm: t.bpm,
                musical_key: t.musical_key.clone(),
                duration_sec: t.duration_sec,
                bitrate: t.bitrate_kbps,
                comment: t.comment.clone(),
                cue_points: effective_cues,
                extra_children: preserved_children,
            },
        );
        target_keys.push(pk);
    }

    let mut final_title = playlist_title.trim().to_string();
    if final_title.is_empty() {
        final_title = "Setlist".to_string();
    }

    if mode == ConflictStrategy::Rename {
        let existing_names: HashSet<String> = existing_playlists
            .iter()
            .map(|p| p.name.to_ascii_lowercase())
            .collect();
        let mut idx = 2usize;
        let base = final_title.clone();
        while existing_names.contains(&final_title.to_ascii_lowercase()) {
            final_title = format!("{base} ({idx})");
            idx += 1;
        }
    }

    let matched_pos = existing_playlists
        .iter()
        .position(|p| p.folder_path.is_empty() && p.name.eq_ignore_ascii_case(&final_title))
        .or_else(|| {
            existing_playlists
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(&final_title))
        });

    if let Some(idx) = matched_pos {
        if mode == ConflictStrategy::Merge {
            let mut merged = existing_playlists[idx].track_keys.clone();
            let mut seen: HashSet<String> =
                merged.iter().map(|k| k.to_ascii_lowercase()).collect();
            for k in &target_keys {
                if seen.insert(k.to_ascii_lowercase()) {
                    merged.push(k.clone());
                }
            }
            existing_playlists[idx].track_keys = merged;
        } else {
            existing_playlists[idx].track_keys = target_keys;
        }
    } else {
        existing_playlists.push(TraktorPlaylist {
            name: final_title,
            folder_path: String::new(),
            uuid: Some(crate::utils::generate_uuid_v4()),
            track_keys: target_keys,
        });
    }

    let mut entries_xml = String::new();
    for key in &entry_order {
        let Some(e) = entries_by_key.get(key) else {
            continue;
        };
        let (dir, file, _) = usb_path_to_traktor_key(&e.usb_path);
        let title = if e.title.is_empty() {
            file.as_str()
        } else {
            e.title.as_str()
        };
        let artist = if e.artist.is_empty() {
            "Unknown Artist"
        } else {
            e.artist.as_str()
        };
        let mut inner = format!(
            "      <LOCATION DIR=\"{}\" FILE=\"{}\" VOLUME=\"USB\" VOLUMEID=\"USB\"/>\n",
            esc_attr(&dir),
            esc_attr(&file)
        );
        if let Some(album) = &e.album {
            inner.push_str(&format!("      <ALBUM TITLE=\"{}\"/>\n", esc_attr(album)));
        }
        let genre_attr = e
            .genre
            .as_deref()
            .map(|g| format!(" GENRE=\"{}\"", esc_attr(g)))
            .unwrap_or_default();
        let playtime = e.duration_sec.map(|d| d.round() as u64).unwrap_or(0);
        let key_attr = e
            .musical_key
            .as_deref()
            .map(|k| format!(" KEY=\"{}\"", esc_attr(k)))
            .unwrap_or_default();
        let bitrate_attr = e
            .bitrate
            .map(|b| format!(" BITRATE=\"{b}\""))
            .unwrap_or_default();
        let comment_attr = e
            .comment
            .as_deref()
            .map(|c| format!(" COMMENT=\"{}\"", esc_attr(c)))
            .unwrap_or_default();
        inner.push_str(&format!(
            "      <INFO{genre_attr} PLAYTIME=\"{playtime}\"{key_attr}{bitrate_attr}{comment_attr}/>\n"
        ));
        if let Some(bpm) = e.bpm.filter(|b| *b > 0.0) {
            inner.push_str(&format!(
                "      <TEMPO BPM=\"{:.6}\" BPM_QUALITY=\"100.000000\"/>\n",
                bpm
            ));
        }
        let mut sorted_cues = e.cue_points.clone();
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
            inner.push_str(&format!(
                "      <CUE_V2 NAME=\"{}\" DISPL_ORDER=\"0\" TYPE=\"0\" START=\"{:.6}\" LEN=\"0.000000\" HOTCUE=\"{}\"/>\n",
                esc_attr(&name),
                cue.position_sec * 1000.0,
                cue.slot
            ));
        }
        for extra in &e.extra_children {
            inner.push_str(extra);
        }
        entries_xml.push_str(&format!(
            "    <ENTRY TITLE=\"{}\" ARTIST=\"{}\">\n{}    </ENTRY>\n",
            esc_attr(title),
            esc_attr(artist),
            inner
        ));
    }

    let mut folder_groups: Vec<String> = Vec::new();
    let mut by_folder: HashMap<String, Vec<TraktorPlaylist>> = HashMap::new();
    for pl in existing_playlists {
        if !by_folder.contains_key(&pl.folder_path) {
            folder_groups.push(pl.folder_path.clone());
        }
        by_folder.entry(pl.folder_path.clone()).or_default().push(pl);
    }

    let mut root_subnodes = 0usize;
    let mut playlists_xml = String::new();
    for fp in folder_groups {
        let pls = by_folder.remove(&fp).unwrap_or_default();
        if fp.is_empty() {
            for pl in pls {
                root_subnodes += 1;
                let mut items = String::new();
                for key in &pl.track_keys {
                    items.push_str(&format!(
                        "          <ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"/></ENTRY>\n",
                        esc_attr(key)
                    ));
                }
                let uuid = pl
                    .uuid
                    .clone()
                    .unwrap_or_else(crate::utils::generate_uuid_v4);
                playlists_xml.push_str(&format!(
                    "      <NODE TYPE=\"PLAYLIST\" NAME=\"{}\">\n        <PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\" UUID=\"{}\">\n{}        </PLAYLIST>\n      </NODE>\n",
                    esc_attr(&pl.name),
                    pl.track_keys.len(),
                    esc_attr(&uuid),
                    items
                ));
            }
        } else {
            root_subnodes += 1;
            let segments: Vec<&str> = fp.split(" / ").filter(|s| !s.is_empty()).collect();
            for (depth, seg) in segments.iter().enumerate() {
                let indent = "  ".repeat(3 + depth * 2);
                let sub_count = if depth == segments.len() - 1 { pls.len() } else { 1 };
                playlists_xml.push_str(&format!(
                    "{indent}<NODE TYPE=\"FOLDER\" NAME=\"{}\">\n{indent}  <SUBNODES COUNT=\"{sub_count}\">\n",
                    esc_attr(seg)
                ));
            }
            let pl_indent = "  ".repeat(3 + segments.len() * 2);
            for pl in pls {
                let mut items = String::new();
                for key in &pl.track_keys {
                    items.push_str(&format!(
                        "{pl_indent}    <ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"/></ENTRY>\n",
                        esc_attr(key)
                    ));
                }
                let uuid = pl
                    .uuid
                    .clone()
                    .unwrap_or_else(crate::utils::generate_uuid_v4);
                playlists_xml.push_str(&format!(
                    "{pl_indent}<NODE TYPE=\"PLAYLIST\" NAME=\"{}\">\n{pl_indent}  <PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\" UUID=\"{}\">\n{}{pl_indent}  </PLAYLIST>\n{pl_indent}</NODE>\n",
                    esc_attr(&pl.name),
                    pl.track_keys.len(),
                    esc_attr(&uuid),
                    items
                ));
            }
            for depth in (0..segments.len()).rev() {
                let indent = "  ".repeat(3 + depth * 2);
                playlists_xml.push_str(&format!("{indent}  </SUBNODES>\n{indent}</NODE>\n"));
            }
        }
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<NML VERSION=\"19\">\n  <HEAD COMPANY=\"Native Instruments\" PROGRAM=\"Traktor\"/>\n  <MUSICFOLDERS/>\n  <COLLECTION ENTRIES=\"{}\">\n{}  </COLLECTION>\n  <PLAYLISTS>\n    <NODE TYPE=\"FOLDER\" NAME=\"$ROOT\">\n      <SUBNODES COUNT=\"{}\">\n{}      </SUBNODES>\n    </NODE>\n  </PLAYLISTS>\n</NML>\n",
        entry_order.len(),
        entries_xml,
        root_subnodes,
        playlists_xml
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_traktor_nml_roundtrip_and_merge() {
        let xml = build_traktor_nml(
            "Tech House",
            &[TraktorBuildTrack {
                usb_path: "Music/Track One.mp3".into(),
                title: "Track One".into(),
                artist: "DJ A".into(),
                album: Some("Club Vol 1".into()),
                genre: Some("Tech House".into()),
                bpm: Some(126.5),
                musical_key: Some("8A".into()),
                duration_sec: Some(245.0),
                bitrate_kbps: Some(320),
                comment: None,
                cue_points: vec![StudioCuePoint {
                    slot: 1,
                    position_sec: 42.5,
                    name: "Bassline".into(),
                    color: "#0b7285".into(),
                }],
            }],
            None,
            ConflictStrategy::Update,
        );

        let parsed = parse_traktor_nml(&xml);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].usb_path, "Music/Track One.mp3");
        assert_eq!(parsed.entries[0].bpm, Some(126.5));
        assert_eq!(parsed.entries[0].cue_points.len(), 1);
        assert_eq!(parsed.entries[0].cue_points[0].slot, 1);
        assert!((parsed.entries[0].cue_points[0].position_sec - 42.5).abs() < 0.001);
        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.playlists[0].name, "Tech House");
        assert_eq!(parsed.playlists[0].track_keys.len(), 1);

        let merged_xml = build_traktor_nml(
            "Tech House",
            &[TraktorBuildTrack {
                usb_path: "Music/Track Two.flac".into(),
                title: "Track Two".into(),
                artist: "DJ B".into(),
                album: None,
                genre: None,
                bpm: Some(128.0),
                musical_key: Some("9A".into()),
                duration_sec: Some(300.0),
                bitrate_kbps: None,
                comment: None,
                cue_points: Vec::new(),
            }],
            Some(&parsed),
            ConflictStrategy::Merge,
        );
        let parsed2 = parse_traktor_nml(&merged_xml);
        assert_eq!(parsed2.entries.len(), 2);
        assert_eq!(parsed2.playlists[0].track_keys.len(), 2);

        // Regression: preserve folder hierarchy & CUE_V2 cues
        let folder_nml = r#"<?xml version="1.0" encoding="UTF-8"?>
<NML VERSION="19">
  <COLLECTION ENTRIES="1">
    <ENTRY TITLE="Track One" ARTIST="DJ A">
      <LOCATION DIR="/:Music/:" FILE="Track One.mp3" VOLUME="USB" VOLUMEID="USB"/>
      <INFO PLAYTIME="245"/>
      <CUE_V2 NAME="Drop" DISPL_ORDER="0" TYPE="0" START="12000.0" LEN="0.0" HOTCUE="0"/>
    </ENTRY>
  </COLLECTION>
  <PLAYLISTS>
    <NODE TYPE="FOLDER" NAME="$ROOT">
      <SUBNODES COUNT="1">
        <NODE TYPE="FOLDER" NAME="Techno">
          <SUBNODES COUNT="1">
            <NODE TYPE="PLAYLIST" NAME="Warehouse">
              <PLAYLIST ENTRIES="1" TYPE="LIST" UUID="abc">
                <ENTRY><PRIMARYKEY TYPE="TRACK" KEY="/:Music/:Track One.mp3"/></ENTRY>
              </PLAYLIST>
            </NODE>
          </SUBNODES>
        </NODE>
      </SUBNODES>
    </NODE>
  </PLAYLISTS>
</NML>"#;
        let ex = parse_traktor_nml(folder_nml);
        assert_eq!(ex.playlists[0].folder_path, "Techno");
        let rebuilt = build_traktor_nml("Opener", &[], Some(&ex), ConflictStrategy::Update);
        let re_parsed = parse_traktor_nml(&rebuilt);
        let wh = re_parsed.playlists.iter().find(|p| p.name == "Warehouse").unwrap();
        assert_eq!(wh.folder_path, "Techno");
        assert!(rebuilt.contains("<CUE_V2"));
    }
}
