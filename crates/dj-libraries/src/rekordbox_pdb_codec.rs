//! Rekordbox DeviceSQL `export.pdb` parser & builder.
//!
//! Reads using the `rekordbox-pdb` Kaitai-derived parser and builds standalone
//! Hardware/CDJ/XDJ-compatible DeviceSQL `export.pdb` images from scratch.

use std::collections::{HashMap, HashSet};

use rekordbox_pdb::{Database, TableType};

use crate::rekordbox_anlz::compute_rekordbox_anlz_dir;
use crate::types::ConflictStrategy;
use crate::utils::ensure_usb_relative_path;

const PAGE_SIZE: usize = 4096;
const PAGE_HEADER_SIZE: usize = 0x28;
const ROW_GROUP_SIZE: usize = 0x24;

#[derive(Debug, Clone)]
pub struct RekordboxPdbTrack {
    pub id: u32,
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
    pub file_path: String,
    pub filename: String,
    pub analyze_path: Option<String>,
    pub usb_path: String,
}

#[derive(Debug, Clone)]
pub struct RekordboxPdbPlaylist {
    pub id: u32,
    pub name: String,
    pub parent_id: u32,
    pub folder_path: String,
    pub track_ids: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct RekordboxPdbFolder {
    pub id: u32,
    pub name: String,
    pub parent_id: u32,
    pub sort_order: u32,
}

#[derive(Debug, Clone)]
pub struct ParsedRekordboxPdb {
    pub tracks: Vec<RekordboxPdbTrack>,
    pub playlists: Vec<RekordboxPdbPlaylist>,
    pub folders: Vec<RekordboxPdbFolder>,
}

#[derive(Debug, Clone)]
pub struct RekordboxBuildTrack {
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
    pub analyze_path: Option<String>,
}

/// Parses an `export.pdb` binary into tracks and playlists.
pub fn parse_rekordbox_pdb(bytes: &[u8]) -> Result<ParsedRekordboxPdb, String> {
    let db = Database::from_bytes(bytes.to_vec()).map_err(|e| format!("export.pdb parse error: {e}"))?;

    let artist_map: HashMap<u32, String> = db
        .artists
        .iter()
        .map(|a| (a.id, a.name.trim().to_string()))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let genre_map: HashMap<u32, String> = db
        .genres
        .iter()
        .map(|g| (g.id, g.name.trim().to_string()))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let album_map: HashMap<u32, String> = db
        .albums
        .iter()
        .map(|a| (a.id, a.name.trim().to_string()))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let key_map: HashMap<u32, String> = db
        .keys
        .iter()
        .map(|k| (k.id, k.name.trim().to_string()))
        .filter(|(_, n)| !n.is_empty())
        .collect();

    let tracks = db
        .tracks
        .iter()
        .map(|t| {
            let file_path = t.file_path().replace('\\', "/");
            let filename = if t.filename().is_empty() {
                file_path.rsplit('/').next().unwrap_or("Track").to_string()
            } else {
                t.filename().to_string()
            };
            let usb_path = ensure_usb_relative_path(if file_path.is_empty() {
                &filename
            } else {
                &file_path
            });
            RekordboxPdbTrack {
                id: t.id,
                title: if t.title().is_empty() {
                    filename.clone()
                } else {
                    t.title().to_string()
                },
                artist: artist_map
                    .get(&t.artist_id)
                    .cloned()
                    .unwrap_or_else(|| "Unknown Artist".to_string()),
                album: album_map.get(&t.album_id).cloned(),
                genre: genre_map.get(&t.genre_id).cloned(),
                bpm: if t.tempo > 0 {
                    Some((t.tempo as f64) / 100.0)
                } else {
                    None
                },
                musical_key: key_map.get(&t.key_id).cloned(),
                duration_sec: if t.duration > 0 {
                    Some(t.duration as f64)
                } else {
                    None
                },
                bitrate_kbps: if t.bitrate > 0 { Some(t.bitrate) } else { None },
                sample_rate: if t.sample_rate > 0 {
                    Some(t.sample_rate)
                } else {
                    None
                },
                file_size: if t.file_size > 0 {
                    Some(t.file_size as u64)
                } else {
                    None
                },
                year: if t.year > 0 { Some(t.year) } else { None },
                comment: {
                    let c = t.comment().trim();
                    if c.is_empty() {
                        None
                    } else {
                        Some(c.to_string())
                    }
                },
                file_path,
                filename,
                analyze_path: {
                    let a = t.analyze_path().trim();
                    if a.is_empty() {
                        None
                    } else {
                        Some(a.to_string())
                    }
                },
                usb_path,
            }
        })
        .collect();

    let node_by_id: HashMap<u32, &rekordbox_pdb::PlaylistTreeNode> =
        db.playlist_tree.iter().map(|n| (n.id, n)).collect();

    let mut entries_by_pl: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    for e in &db.playlist_entries {
        entries_by_pl
            .entry(e.playlist_id)
            .or_default()
            .push((e.entry_index, e.track_id));
    }

    let mut folders = Vec::new();
    let mut playlists = Vec::new();
    let mut tree_nodes = db.playlist_tree.clone();
    tree_nodes.sort_by_key(|n| (n.sort_order, n.id));

    for node in tree_nodes {
        if node.is_folder {
            folders.push(RekordboxPdbFolder {
                id: node.id,
                name: node.name,
                parent_id: node.parent_id,
                sort_order: node.sort_order,
            });
            continue;
        }
        let mut chain = Vec::new();
        let mut cur_parent = node.parent_id;
        let mut guard = 0usize;
        while cur_parent != 0 && guard < 16 {
            guard += 1;
            if let Some(pnode) = node_by_id.get(&cur_parent) {
                chain.push(pnode.name.clone());
                cur_parent = pnode.parent_id;
            } else {
                break;
            }
        }
        chain.reverse();
        let folder_path = chain.join(" / ");

        let mut list = entries_by_pl.remove(&node.id).unwrap_or_default();
        list.sort_by_key(|(idx, _)| *idx);
        let track_ids: Vec<u32> = list.into_iter().map(|(_, tid)| tid).collect();

        playlists.push(RekordboxPdbPlaylist {
            id: node.id,
            name: node.name,
            parent_id: node.parent_id,
            folder_path,
            track_ids,
        });
    }

    Ok(ParsedRekordboxPdb {
        tracks,
        playlists,
        folders,
    })
}

// ============================================================================
// DeviceSQL Binary Encoder & Full Page Writer
// ============================================================================

fn encode_device_sql_string(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        let bytes = text.as_bytes();
        if bytes.len() <= 126 {
            let mut out = Vec::with_capacity(bytes.len() + 1);
            out.push(((bytes.len() + 1) * 2 + 1) as u8);
            out.extend_from_slice(bytes);
            return out;
        }
        let capped = &bytes[..bytes.len().min(32763)];
        let total = (capped.len() + 4) as u16;
        let mut out = Vec::with_capacity(total as usize);
        out.push(0x40);
        out.extend_from_slice(&total.to_le_bytes());
        out.push(0);
        out.extend_from_slice(capped);
        return out;
    }

    let mut payload: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    if payload.len() + 4 > 0x7fff {
        payload.truncate((0x7fff - 4) & !1);
    }
    let total = (payload.len() + 4) as u16;
    let mut out = Vec::with_capacity(total as usize);
    out.push(0x90);
    out.extend_from_slice(&total.to_le_bytes());
    out.push(0);
    out.extend_from_slice(&payload);
    out
}

#[inline]
fn align4(n: usize) -> usize {
    (n + 3) & !3
}

fn push_u16le(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32le(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn build_artist_row(id: u32, name: &str, index_shift: u16) -> Vec<u8> {
    let encoded = encode_device_sql_string(name);
    let mut row = Vec::with_capacity(align4(10 + encoded.len()));
    push_u16le(&mut row, 0x0060);
    push_u16le(&mut row, index_shift);
    push_u32le(&mut row, id);
    row.push(0x03);
    row.push(0x0a); // name offset = 10
    row.extend_from_slice(&encoded);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn build_genre_row(id: u32, name: &str) -> Vec<u8> {
    let encoded = encode_device_sql_string(name);
    let mut row = Vec::with_capacity(align4(4 + encoded.len()));
    push_u32le(&mut row, id);
    row.extend_from_slice(&encoded);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn build_album_row(id: u32, artist_id: u32, name: &str, index_shift: u16) -> Vec<u8> {
    let encoded = encode_device_sql_string(name);
    let mut row = Vec::with_capacity(align4(22 + encoded.len()));
    push_u16le(&mut row, 0x0080);
    push_u16le(&mut row, index_shift);
    push_u32le(&mut row, 0);
    push_u32le(&mut row, artist_id);
    push_u32le(&mut row, id);
    push_u32le(&mut row, 0);
    row.push(0x03);
    row.push(0x16); // name offset = 22
    row.extend_from_slice(&encoded);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn build_key_row(id: u32, name: &str) -> Vec<u8> {
    let encoded = encode_device_sql_string(name);
    let mut row = Vec::with_capacity(align4(8 + encoded.len()));
    push_u32le(&mut row, id);
    push_u32le(&mut row, id);
    row.extend_from_slice(&encoded);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn build_playlist_tree_row(
    id: u32,
    parent_id: u32,
    sort_order: u32,
    is_folder: bool,
    name: &str,
) -> Vec<u8> {
    let encoded = encode_device_sql_string(name);
    let mut row = Vec::with_capacity(align4(20 + encoded.len()));
    push_u32le(&mut row, parent_id);
    push_u32le(&mut row, 0);
    push_u32le(&mut row, sort_order);
    push_u32le(&mut row, id);
    push_u32le(&mut row, if is_folder { 1 } else { 0 });
    row.extend_from_slice(&encoded);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn build_playlist_entry_row(entry_index: u32, track_id: u32, playlist_id: u32) -> Vec<u8> {
    let mut row = Vec::with_capacity(12);
    push_u32le(&mut row, entry_index);
    push_u32le(&mut row, track_id);
    push_u32le(&mut row, playlist_id);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_track_row(
    id: u32,
    title: &str,
    artist_id: u32,
    album_id: u32,
    genre_id: u32,
    key_id: u32,
    bpm: f64,
    duration_sec: u16,
    bitrate_kbps: u32,
    sample_rate: u32,
    file_size: u32,
    year: u16,
    comment: &str,
    file_path: &str,
    filename: &str,
    analyze_path: &str,
    index_shift: u16,
) -> Vec<u8> {
    let strings: [&str; 21] = [
        "",               // 0 isrc
        "",               // 1 unknown1
        "",               // 2 unknown2
        "",               // 3 unknown3
        "",               // 4 unknown4
        "",               // 5 message
        "ON",             // 6 kuvo_public
        "ON",             // 7 autoload_hotcues
        "",               // 8 unknown5
        "",               // 9 unknown6
        "2025-01-01",     // 10 date_added
        "",               // 11 release_date
        "",               // 12 mix_name
        "",               // 13 unknown7
        analyze_path,     // 14 analyze_path
        "2025-01-01",     // 15 analyze_date
        comment,          // 16 comment
        title,            // 17 title
        "",               // 18 unknown8
        filename,         // 19 filename
        file_path,        // 20 file_path
    ];

    let mut string_blob = Vec::new();
    let mut offsets = [0u16; 21];
    let base_header_len = 0x88usize;
    for (idx, s) in strings.iter().enumerate() {
        offsets[idx] = (base_header_len + string_blob.len()) as u16;
        string_blob.extend_from_slice(&encode_device_sql_string(s));
    }

    let ext = filename.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let file_type: u16 = match ext.as_str() {
        "mp3" => 0x01,
        "m4a" | "mp4" => 0x04,
        "wav" => 0x0b,
        "aiff" | "aif" => 0x0c,
        "flac" => 0x05,
        _ => 0x01,
    };

    let mut row = vec![0u8; base_header_len];
    row[0x00..0x02].copy_from_slice(&0x0024u16.to_le_bytes());
    row[0x02..0x04].copy_from_slice(&index_shift.to_le_bytes());
    row[0x04..0x08].copy_from_slice(&0x0c07_0000u32.to_le_bytes()); // bitmask
    row[0x08..0x0c].copy_from_slice(&(sample_rate.max(44100)).to_le_bytes());
    row[0x0c..0x10].copy_from_slice(&0u32.to_le_bytes()); // composer_id
    row[0x10..0x14].copy_from_slice(&file_size.to_le_bytes());
    row[0x1c..0x20].copy_from_slice(&0u32.to_le_bytes()); // artwork_id
    row[0x20..0x24].copy_from_slice(&key_id.to_le_bytes());
    row[0x24..0x28].copy_from_slice(&0u32.to_le_bytes()); // original_artist_id
    row[0x28..0x2c].copy_from_slice(&0u32.to_le_bytes()); // label_id
    row[0x2c..0x30].copy_from_slice(&0u32.to_le_bytes()); // remixer_id
    row[0x30..0x34].copy_from_slice(&bitrate_kbps.to_le_bytes());
    row[0x34..0x38].copy_from_slice(&id.to_le_bytes()); // track_number
    row[0x38..0x3c].copy_from_slice(&((bpm.max(0.0) * 100.0).round() as u32).to_le_bytes());
    row[0x3c..0x40].copy_from_slice(&genre_id.to_le_bytes());
    row[0x40..0x44].copy_from_slice(&album_id.to_le_bytes());
    row[0x44..0x48].copy_from_slice(&artist_id.to_le_bytes());
    row[0x48..0x4c].copy_from_slice(&id.to_le_bytes());
    row[0x4c..0x4e].copy_from_slice(&0u16.to_le_bytes()); // disc_number
    row[0x4e..0x50].copy_from_slice(&0u16.to_le_bytes()); // play_count
    row[0x50..0x52].copy_from_slice(&year.to_le_bytes());
    row[0x52..0x54].copy_from_slice(&16u16.to_le_bytes()); // sample_depth
    row[0x54..0x56].copy_from_slice(&duration_sec.to_le_bytes());
    row[0x56..0x58].copy_from_slice(&file_type.to_le_bytes());
    row[0x58] = 0; // color_id
    row[0x59] = 0; // rating
    for (i, off) in offsets.iter().enumerate() {
        let p = 0x5e + 2 * i;
        row[p..p + 2].copy_from_slice(&off.to_le_bytes());
    }

    row.extend_from_slice(&string_blob);
    while row.len() % 4 != 0 {
        row.push(0);
    }
    row
}

fn write_page_header(
    page: &mut [u8],
    page_index: u32,
    table_type: u32,
    next_page: u32,
    sequence: u32,
    num_rows: usize,
    page_flags: u8,
    free_size: u16,
    used_size: u16,
) {
    page[0x00..0x04].copy_from_slice(&0u32.to_le_bytes());
    page[0x04..0x08].copy_from_slice(&page_index.to_le_bytes());
    page[0x08..0x0c].copy_from_slice(&table_type.to_le_bytes());
    page[0x0c..0x10].copy_from_slice(&next_page.to_le_bytes());
    page[0x10..0x14].copy_from_slice(&sequence.to_le_bytes());
    page[0x14..0x18].copy_from_slice(&0u32.to_le_bytes());
    page[0x18] = (num_rows & 0xff) as u8;
    page[0x19] = ((num_rows >> 8) & 1) as u8;
    page[0x1a] = 0;
    page[0x1b] = page_flags;
    page[0x1c..0x1e].copy_from_slice(&free_size.to_le_bytes());
    page[0x1e..0x20].copy_from_slice(&used_size.to_le_bytes());
    page[0x20..0x22].copy_from_slice(&0u16.to_le_bytes());
    page[0x22..0x24].copy_from_slice(&(num_rows as u16).to_le_bytes());
    page[0x24..0x26].copy_from_slice(&0u16.to_le_bytes());
    page[0x26..0x28].copy_from_slice(&0u16.to_le_bytes());
}

fn pack_table_pages(table_type: u32, rows: &[Vec<u8>], next_page_index: &mut u32) -> (u32, u32, Vec<Vec<u8>>) {
    let mut pages = Vec::new();
    let index_page_idx = *next_page_index;
    *next_page_index += 1;

    if rows.is_empty() {
        let mut idx_page = vec![0u8; PAGE_SIZE];
        write_page_header(
            &mut idx_page,
            index_page_idx,
            table_type,
            index_page_idx + 1,
            1,
            0,
            0x64,
            (PAGE_SIZE - PAGE_HEADER_SIZE) as u16,
            0,
        );
        pages.push(idx_page);
        return (index_page_idx, index_page_idx, pages);
    }

    // Group rows into data pages (skipping any malformed row that exceeds a single page)
    let max_single_row_bytes = PAGE_SIZE - PAGE_HEADER_SIZE - ROW_GROUP_SIZE;
    let mut data_chunks: Vec<Vec<(usize, Vec<u8>)>> = Vec::new();
    let mut cur_chunk: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut cur_heap = 0usize;

    for row in rows {
        let row_len = align4(row.len());
        if row_len > max_single_row_bytes {
            continue;
        }
        let candidate_count = cur_chunk.len() + 1;
        let num_groups = (candidate_count - 1) / 16 + 1;
        let dir_bytes = num_groups * ROW_GROUP_SIZE;
        let need_new = !cur_chunk.is_empty()
            && (candidate_count > 511
                || PAGE_HEADER_SIZE + cur_heap + row_len + dir_bytes > PAGE_SIZE);
        if need_new {
            data_chunks.push(cur_chunk);
            cur_chunk = Vec::new();
            cur_heap = 0;
        }
        cur_chunk.push((cur_heap, row.clone()));
        cur_heap += row_len;
    }
    if !cur_chunk.is_empty() {
        data_chunks.push(cur_chunk);
    }

    if data_chunks.is_empty() {
        let mut idx_page = vec![0u8; PAGE_SIZE];
        write_page_header(
            &mut idx_page,
            index_page_idx,
            table_type,
            index_page_idx + 1,
            1,
            0,
            0x64,
            (PAGE_SIZE - PAGE_HEADER_SIZE) as u16,
            0,
        );
        pages.push(idx_page);
        return (index_page_idx, index_page_idx, pages);
    }

    let first_data_page = *next_page_index;
    let last_data_page = first_data_page + (data_chunks.len() as u32) - 1;
    *next_page_index += data_chunks.len() as u32;

    let mut idx_page = vec![0u8; PAGE_SIZE];
    write_page_header(
        &mut idx_page,
        index_page_idx,
        table_type,
        first_data_page,
        1,
        0,
        0x64,
        (PAGE_SIZE - PAGE_HEADER_SIZE) as u16,
        0,
    );
    pages.push(idx_page);

    for (chunk_idx, chunk) in data_chunks.into_iter().enumerate() {
        let page_idx = first_data_page + chunk_idx as u32;
        let next_p = if page_idx == last_data_page {
            last_data_page + 1
        } else {
            page_idx + 1
        };
        let mut page = vec![0u8; PAGE_SIZE];
        let num_rows = chunk.len();
        let num_groups = (num_rows - 1) / 16 + 1;
        let dir_bytes = num_groups * ROW_GROUP_SIZE;
        let mut heap_end = PAGE_HEADER_SIZE;

        for (i, (rel_off, row_bytes)) in chunk.iter().enumerate() {
            let abs_off = PAGE_HEADER_SIZE + *rel_off;
            page[abs_off..abs_off + row_bytes.len()].copy_from_slice(row_bytes);
            heap_end = abs_off + align4(row_bytes.len());

            let group = i / 16;
            let in_grp = i % 16;
            let base = PAGE_SIZE - group * ROW_GROUP_SIZE;
            page[base - 6 - 2 * in_grp..base - 4 - 2 * in_grp]
                .copy_from_slice(&(*rel_off as u16).to_le_bytes());

            let present = u16::from_le_bytes([page[base - 4], page[base - 3]]) | (1u16 << in_grp);
            page[base - 4..base - 2].copy_from_slice(&present.to_le_bytes());
            page[base - 2..base].copy_from_slice(&present.to_le_bytes());
        }

        let used_size = (heap_end - PAGE_HEADER_SIZE) as u16;
        let free_size = (PAGE_SIZE.saturating_sub(heap_end + dir_bytes)) as u16;
        write_page_header(
            &mut page,
            page_idx,
            table_type,
            next_p,
            (chunk_idx + 2) as u32,
            num_rows,
            0x34,
            free_size,
            used_size,
        );
        pages.push(page);
    }

    (index_page_idx, last_data_page, pages)
}

/// Builds a complete standalone Rekordbox `export.pdb` file from the given playlist and
/// optional existing PDB tracks/playlists (applying `ConflictStrategy`).
pub fn build_rekordbox_pdb(
    playlist_title: &str,
    tracks: &[RekordboxBuildTrack],
    existing: Option<&ParsedRekordboxPdb>,
    mode: ConflictStrategy,
) -> Vec<u8> {
    let mut track_list: Vec<(u32, RekordboxBuildTrack)> = Vec::new();
    let mut id_by_path: HashMap<String, usize> = HashMap::new();
    let mut next_track_id: u32 = 1;

    if let Some(ex) = existing {
        for t in &ex.tracks {
            next_track_id = next_track_id.max(t.id + 1);
            let rel = ensure_usb_relative_path(&t.usb_path);
            let idx = track_list.len();
            id_by_path.insert(rel.to_ascii_lowercase(), idx);
            track_list.push((
                t.id,
                RekordboxBuildTrack {
                    usb_path: rel,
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
                    analyze_path: t.analyze_path.clone(),
                },
            ));
        }
    }

    let mut target_track_ids = Vec::with_capacity(tracks.len());
    for t in tracks {
        let rel = ensure_usb_relative_path(&t.usb_path);
        let key = rel.to_ascii_lowercase();
        let tid = if let Some(&list_idx) = id_by_path.get(&key) {
            let (existing_id, ref mut slot) = track_list[list_idx];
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
            if slot.analyze_path.is_none() && t.analyze_path.is_some() {
                slot.analyze_path = t.analyze_path.clone();
            }
            existing_id
        } else {
            let id = next_track_id;
            next_track_id += 1;
            let idx = track_list.len();
            id_by_path.insert(key, idx);
            let mut copy = t.clone();
            copy.usb_path = rel;
            track_list.push((id, copy));
            id
        };
        target_track_ids.push(tid);
    }

    // Deduplicate lookup tables
    let mut artist_ids: HashMap<String, u32> = HashMap::new();
    let mut artist_list: Vec<(u32, String)> = Vec::new();
    let mut genre_ids: HashMap<String, u32> = HashMap::new();
    let mut genre_list: Vec<(u32, String)> = Vec::new();
    let mut album_ids: HashMap<(String, u32), u32> = HashMap::new();
    let mut album_list: Vec<(u32, u32, String)> = Vec::new();
    let mut key_ids: HashMap<String, u32> = HashMap::new();
    let mut key_list: Vec<(u32, String)> = Vec::new();

    let mut track_rows = Vec::with_capacity(track_list.len());
    for (idx, (tid, t)) in track_list.iter().enumerate() {
        let artist_name = if t.artist.trim().is_empty() {
            "Unknown Artist".to_string()
        } else {
            t.artist.trim().to_string()
        };
        let aid = if let Some(id) = artist_ids.get(&artist_name) {
            *id
        } else {
            let id = artist_list.len() as u32 + 1;
            artist_ids.insert(artist_name.clone(), id);
            artist_list.push((id, artist_name.clone()));
            id
        };

        let gid = if let Some(g) = t.genre.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(id) = genre_ids.get(g) {
                *id
            } else {
                let id = genre_list.len() as u32 + 1;
                genre_ids.insert(g.to_string(), id);
                genre_list.push((id, g.to_string()));
                id
            }
        } else {
            0
        };

        let albid = if let Some(a) = t.album.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let k = (a.to_string(), aid);
            if let Some(id) = album_ids.get(&k) {
                *id
            } else {
                let id = album_list.len() as u32 + 1;
                album_ids.insert(k, id);
                album_list.push((id, aid, a.to_string()));
                id
            }
        } else {
            0
        };

        let kid = if let Some(k) = t
            .musical_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(id) = key_ids.get(k) {
                *id
            } else {
                let id = key_list.len() as u32 + 1;
                key_ids.insert(k.to_string(), id);
                key_list.push((id, k.to_string()));
                id
            }
        } else {
            0
        };

        let file_path = format!("/{}", t.usb_path.trim_start_matches('/'));
        let filename = file_path
            .rsplit('/')
            .next()
            .unwrap_or("track.mp3")
            .to_string();
        let analyze_rel = t.analyze_path.clone().unwrap_or_else(|| {
            let dir = compute_rekordbox_anlz_dir(&t.usb_path);
            let stripped = dir.trim_start_matches("PIONEER/");
            format!("/{stripped}/ANLZ0000.DAT")
        });

        track_rows.push(build_track_row(
            *tid,
            if t.title.is_empty() { &filename } else { &t.title },
            aid,
            albid,
            gid,
            kid,
            t.bpm.unwrap_or(0.0),
            t.duration_sec.map(|d| d.round() as u16).unwrap_or(0),
            t.bitrate_kbps.unwrap_or(320),
            t.sample_rate.unwrap_or(44100),
            t.file_size.unwrap_or(0).min(u32::MAX as u64) as u32,
            t.year.unwrap_or(0),
            t.comment.as_deref().unwrap_or(""),
            &file_path,
            &filename,
            &analyze_rel,
            (idx * 0x20) as u16,
        ));
    }

    // Build Playlists & preserve existing folders
    let existing_folders: Vec<RekordboxPdbFolder> = existing
        .map(|ex| ex.folders.clone())
        .unwrap_or_default();
    let mut playlists: Vec<(u32, u32, String, Vec<u32>)> = existing
        .map(|ex| {
            ex.playlists
                .iter()
                .map(|p| (p.id, p.parent_id, p.name.clone(), p.track_ids.clone()))
                .collect()
        })
        .unwrap_or_default();

    let max_folder_id = existing_folders.iter().map(|f| f.id + 1).max().unwrap_or(1);
    let max_pl_id = playlists.iter().map(|(id, _, _, _)| *id + 1).max().unwrap_or(1);
    let next_pl_id: u32 = max_folder_id.max(max_pl_id);
    let mut final_title = playlist_title.trim().to_string();
    if final_title.is_empty() {
        final_title = "Setlist".to_string();
    }
    if mode == ConflictStrategy::Rename {
        let names: HashSet<String> = playlists
            .iter()
            .map(|(_, _, n, _)| n.to_ascii_lowercase())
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
        .position(|(_, parent_id, n, _)| *parent_id == 0 && n.eq_ignore_ascii_case(&final_title))
        .or_else(|| {
            playlists
                .iter()
                .position(|(_, _, n, _)| n.eq_ignore_ascii_case(&final_title))
        });

    if let Some(pos) = matched_pos {
        if mode == ConflictStrategy::Merge {
            let mut merged = playlists[pos].3.clone();
            let mut seen: HashSet<u32> = merged.iter().copied().collect();
            for tid in &target_track_ids {
                if seen.insert(*tid) {
                    merged.push(*tid);
                }
            }
            playlists[pos].3 = merged;
        } else {
            playlists[pos].3 = target_track_ids;
        }
    } else {
        playlists.push((next_pl_id, 0, final_title, target_track_ids));
    }

    let artist_rows: Vec<Vec<u8>> = artist_list
        .iter()
        .enumerate()
        .map(|(i, (id, name))| build_artist_row(*id, name, (i * 0x20) as u16))
        .collect();
    let genre_rows: Vec<Vec<u8>> = genre_list
        .iter()
        .map(|(id, name)| build_genre_row(*id, name))
        .collect();
    let album_rows: Vec<Vec<u8>> = album_list
        .iter()
        .enumerate()
        .map(|(i, (id, aid, name))| build_album_row(*id, *aid, name, (i * 0x20) as u16))
        .collect();
    let key_rows: Vec<Vec<u8>> = key_list
        .iter()
        .map(|(id, name)| build_key_row(*id, name))
        .collect();

    let mut tree_rows = Vec::with_capacity(existing_folders.len() + playlists.len());
    for folder in &existing_folders {
        tree_rows.push(build_playlist_tree_row(
            folder.id,
            folder.parent_id,
            folder.sort_order,
            true,
            &folder.name,
        ));
    }
    let mut entry_rows = Vec::new();
    for (sort_idx, (pid, parent_id, name, tids)) in playlists.iter().enumerate() {
        tree_rows.push(build_playlist_tree_row(
            *pid,
            *parent_id,
            (existing_folders.len() + sort_idx) as u32,
            false,
            name,
        ));
        for (entry_idx, tid) in tids.iter().enumerate() {
            entry_rows.push(build_playlist_entry_row((entry_idx + 1) as u32, *tid, *pid));
        }
    }

    let table_order = [
        TableType::Tracks,
        TableType::Genres,
        TableType::Artists,
        TableType::Albums,
        TableType::Labels,
        TableType::Keys,
        TableType::Colors,
        TableType::PlaylistTree,
        TableType::PlaylistEntries,
        TableType::Unknown9,
        TableType::Unknown10,
        TableType::HistoryPlaylists,
        TableType::HistoryEntries,
        TableType::Artwork,
        TableType::Unknown14,
        TableType::Unknown15,
        TableType::Columns,
        TableType::Unknown17,
        TableType::Unknown18,
        TableType::History,
    ];

    let mut next_page_index: u32 = 1;
    let mut dir_entries: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(table_order.len());
    let mut all_pages: Vec<Vec<u8>> = Vec::new();

    for table in table_order {
        let rows: &[Vec<u8>] = match table {
            TableType::Tracks => &track_rows,
            TableType::Genres => &genre_rows,
            TableType::Artists => &artist_rows,
            TableType::Albums => &album_rows,
            TableType::Keys => &key_rows,
            TableType::PlaylistTree => &tree_rows,
            TableType::PlaylistEntries => &entry_rows,
            _ => &[],
        };
        let (first_page, last_page, mut pages) =
            pack_table_pages(table as u32, rows, &mut next_page_index);
        dir_entries.push((table as u32, 0, first_page, last_page));
        all_pages.append(&mut pages);
    }

    // Page 0: File Header
    let mut header_page = vec![0u8; PAGE_SIZE];
    header_page[0x00..0x04].copy_from_slice(&0u32.to_le_bytes());
    header_page[0x04..0x08].copy_from_slice(&(PAGE_SIZE as u32).to_le_bytes());
    header_page[0x08..0x0c].copy_from_slice(&(dir_entries.len() as u32).to_le_bytes());
    header_page[0x0c..0x10].copy_from_slice(&next_page_index.to_le_bytes());
    header_page[0x10..0x14].copy_from_slice(&1u32.to_le_bytes());
    header_page[0x14..0x18].copy_from_slice(&0u32.to_le_bytes());
    header_page[0x18..0x1c].copy_from_slice(&0u32.to_le_bytes());

    for (i, (tt, empty, first_p, last_p)) in dir_entries.into_iter().enumerate() {
        let off = 0x1c + i * 16;
        header_page[off..off + 4].copy_from_slice(&tt.to_le_bytes());
        header_page[off + 4..off + 8].copy_from_slice(&empty.to_le_bytes());
        header_page[off + 8..off + 12].copy_from_slice(&first_p.to_le_bytes());
        header_page[off + 12..off + 16].copy_from_slice(&last_p.to_le_bytes());
    }

    let mut out = Vec::with_capacity((1 + all_pages.len()) * PAGE_SIZE);
    out.extend_from_slice(&header_page);
    for p in all_pages {
        out.extend_from_slice(&p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rekordbox_pdb_roundtrip_with_kaitai_parser() {
        let pdb_bytes = build_rekordbox_pdb(
            "Peak Time",
            &[
                RekordboxBuildTrack {
                    usb_path: "Contents/DJ/Kickoff.mp3".into(),
                    title: "Kickoff".into(),
                    artist: "Carlita".into(),
                    album: Some("Club Nights".into()),
                    genre: Some("Tech House".into()),
                    bpm: Some(128.5),
                    musical_key: Some("8A".into()),
                    duration_sec: Some(235.0),
                    bitrate_kbps: Some(320),
                    sample_rate: Some(44100),
                    file_size: Some(9_400_000),
                    year: Some(2024),
                    comment: Some("Intro edit".into()),
                    analyze_path: None,
                },
                RekordboxBuildTrack {
                    usb_path: "Contents/DJ/Café del Mar.flac".into(),
                    title: "Café del Mar".into(),
                    artist: "Énergie".into(),
                    album: None,
                    genre: Some("Melodic Techno".into()),
                    bpm: Some(130.0),
                    musical_key: Some("6A".into()),
                    duration_sec: Some(380.0),
                    bitrate_kbps: Some(1411),
                    sample_rate: Some(44100),
                    file_size: Some(42_000_000),
                    year: None,
                    comment: None,
                    analyze_path: None,
                },
            ],
            None,
            ConflictStrategy::Update,
        );

        let parsed = parse_rekordbox_pdb(&pdb_bytes).expect("rekordbox_pdb must parse output");
        assert_eq!(parsed.tracks.len(), 2);
        assert_eq!(parsed.tracks[0].title, "Kickoff");
        assert_eq!(parsed.tracks[0].artist, "Carlita");
        assert_eq!(parsed.tracks[0].bpm, Some(128.5));
        assert_eq!(parsed.tracks[0].musical_key.as_deref(), Some("8A"));
        assert_eq!(parsed.tracks[1].title, "Café del Mar");
        assert_eq!(parsed.tracks[1].artist, "Énergie");
        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.playlists[0].name, "Peak Time");
        assert_eq!(parsed.playlists[0].track_ids.len(), 2);

        // Regression: updating metadata on an existing track & adding a second playlist
        let pdb_bytes_2 = build_rekordbox_pdb(
            "Opening",
            &[RekordboxBuildTrack {
                usb_path: "Contents/DJ/Kickoff.mp3".into(),
                title: "Kickoff (VIP Edit)".into(),
                artist: "Carlita".into(),
                album: Some("Club Nights".into()),
                genre: Some("Tech House".into()),
                bpm: Some(129.0),
                musical_key: Some("9A".into()),
                duration_sec: Some(235.0),
                bitrate_kbps: Some(320),
                sample_rate: Some(44100),
                file_size: Some(9_400_000),
                year: Some(2024),
                comment: Some("Updated".into()),
                analyze_path: None,
            }],
            Some(&parsed),
            ConflictStrategy::Update,
        );
        let parsed2 = parse_rekordbox_pdb(&pdb_bytes_2).expect("second pdb parse failed");
        assert_eq!(parsed2.tracks.len(), 2);
        assert_eq!(parsed2.tracks[0].title, "Kickoff (VIP Edit)");
        assert_eq!(parsed2.tracks[0].bpm, Some(129.0));
        assert_eq!(parsed2.tracks[0].musical_key.as_deref(), Some("9A"));
        assert_eq!(parsed2.playlists.len(), 2);
    }
}
