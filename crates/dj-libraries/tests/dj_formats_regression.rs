use dj_libraries::engine_dj::{
    parse_engine_mdb, upsert_engine_playlist_mdb, EngineDjDatabase, EngineTrackInsertInput,
};
use dj_libraries::m3u8::{
    build_m3u8, build_virtualdj_database_xml, parse_m3u8, parse_virtualdj_database_xml, M3u8Track,
    VirtualDjTrack,
};
use dj_libraries::rekordbox::RekordboxPdbDatabase;
use dj_libraries::rekordbox_anlz::{
    build_rekordbox_anlz_dat_with_cues_and_grid, build_rekordbox_anlz_ext_with_cues,
    compute_rekordbox_anlz_dir, parse_rekordbox_anlz_beatgrid, parse_rekordbox_anlz_cues,
};
use dj_libraries::rekordbox_pdb_codec::{
    build_rekordbox_pdb, parse_rekordbox_pdb, RekordboxBuildTrack,
};
use dj_libraries::rekordbox_xml::{
    build_rekordbox_xml, parse_rekordbox_xml, RekordboxXmlBuildTrack,
};
use dj_libraries::serato::{
    build_serato_crate, build_serato_database_v2, parse_serato_crate_bytes,
    parse_serato_database_v2, SeratoBuildTrack,
};
use dj_libraries::traktor::{build_traktor_nml, parse_traktor_nml, TraktorBuildTrack};
use dj_libraries::types::{BeatGridMarker, ConflictStrategy, StudioCuePoint};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_test_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefix}_{}_{nanos}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn rekordbox_pdb_and_anlz_keep_pioneer_prefix_cues_and_grid() {
    let usb_path = "Contents/DJ/Carlita & Friends - Night's Edge.mp3";
    let anlz_dir = compute_rekordbox_anlz_dir(usb_path);
    assert!(anlz_dir.starts_with("PIONEER/USBANLZ/P"));

    let cues = vec![
        StudioCuePoint {
            slot: 0,
            position_sec: 8.5,
            name: "A IA".into(),
            color: "#0c8599".into(),
        },
        StudioCuePoint {
            slot: 1,
            position_sec: 32.0,
            name: "B Drop".into(),
            color: "#e8590c".into(),
        },
    ];
    let grid = vec![
        BeatGridMarker {
            position_sec: 0.25,
            bpm: 126.0,
            beat_number: 1,
        },
        BeatGridMarker {
            position_sec: 0.72619,
            bpm: 126.0,
            beat_number: 2,
        },
    ];

    let dat = build_rekordbox_anlz_dat_with_cues_and_grid(
        usb_path,
        Some(126.0),
        Some(240.0),
        &cues,
        &grid,
    );
    let ext = build_rekordbox_anlz_ext_with_cues(usb_path, &cues);

    let parsed_cues_dat = parse_rekordbox_anlz_cues(&dat);
    let parsed_cues_ext = parse_rekordbox_anlz_cues(&ext);
    assert_eq!(parsed_cues_dat.len(), 2);
    assert_eq!(parsed_cues_ext.len(), 2);
    assert_eq!(parsed_cues_ext[1].slot, 1);
    assert_eq!(parsed_cues_ext[1].name, "B Drop");

    let parsed_grid = parse_rekordbox_anlz_beatgrid(&dat);
    assert!(!parsed_grid.is_empty());
    assert!((parsed_grid[0].bpm - 126.0).abs() < 0.05);
    assert_eq!(parsed_grid[0].beat_number, 1);

    let pdb = build_rekordbox_pdb(
        "Sunset Warmup",
        &[RekordboxBuildTrack {
            usb_path: usb_path.into(),
            title: "Night's Edge".into(),
            artist: "Carlita & Friends".into(),
            album: Some("Ibiza".into()),
            genre: Some("House".into()),
            bpm: Some(126.0),
            musical_key: Some("8A".into()),
            duration_sec: Some(240.0),
            bitrate_kbps: Some(320),
            sample_rate: Some(44100),
            file_size: Some(9_600_000),
            year: Some(2025),
            comment: None,
            analyze_path: Some(format!("/{anlz_dir}/ANLZ0000.DAT")),
        }],
        None,
        ConflictStrategy::Update,
    );

    let parsed_pdb = parse_rekordbox_pdb(&pdb).expect("PDB must parse");
    assert_eq!(parsed_pdb.tracks.len(), 1);
    let ap = parsed_pdb.tracks[0].analyze_path.as_deref().unwrap_or("");
    assert!(
        ap.starts_with("/PIONEER/USBANLZ/") && ap.ends_with("/ANLZ0000.DAT"),
        "expected /PIONEER/USBANLZ/.../ANLZ0000.DAT, got {ap}"
    );
}

#[test]
fn rekordbox_pdb_relink_updates_playlist_entries_on_synthetic_usb() {
    let root = temp_test_dir("dedupp_reg_rb_relink");
    let pioneer_dir = root.join("PIONEER").join("rekordbox");
    fs::create_dir_all(&pioneer_dir).unwrap();
    fs::create_dir_all(root.join("Contents").join("FolderA")).unwrap();
    fs::create_dir_all(root.join("Contents").join("FolderB")).unwrap();

    let keep_file = root.join("Contents").join("FolderA").join("Winner.mp3");
    let drop_file = root.join("Contents").join("FolderB").join("Duplicate.mp3");
    fs::write(&keep_file, b"winner audio bytes").unwrap();

    let pdb_bytes = build_rekordbox_pdb(
        "Main Set",
        &[
            RekordboxBuildTrack {
                usb_path: "Contents/FolderA/Winner.mp3".into(),
                title: "Same Song".into(),
                artist: "Artist".into(),
                album: None,
                genre: None,
                bpm: Some(125.0),
                musical_key: Some("5A".into()),
                duration_sec: Some(200.0),
                bitrate_kbps: Some(320),
                sample_rate: Some(44100),
                file_size: Some(18),
                year: Some(2025),
                comment: None,
                analyze_path: None,
            },
            RekordboxBuildTrack {
                usb_path: "Contents/FolderB/Duplicate.mp3".into(),
                title: "Same Song".into(),
                artist: "Artist".into(),
                album: None,
                genre: None,
                bpm: Some(125.0),
                musical_key: Some("5A".into()),
                duration_sec: Some(200.0),
                bitrate_kbps: Some(192),
                sample_rate: Some(44100),
                file_size: Some(10),
                year: Some(2025),
                comment: None,
                analyze_path: None,
            },
        ],
        None,
        ConflictStrategy::Update,
    );
    let pdb_path = pioneer_dir.join("export.pdb");
    fs::write(&pdb_path, &pdb_bytes).unwrap();

    // Put ONLY Duplicate in Playlist 1 so Winner replaces Duplicate cleanly
    let mut pdb_db = RekordboxPdbDatabase::find_in_drive(&root).expect("should find export.pdb");
    assert_eq!(pdb_db.get_missing_tracks().unwrap().len(), 1);

    let res = pdb_db
        .relink_and_purge_duplicates(&[(keep_file.clone(), drop_file.clone())])
        .expect("relink PDB must succeed");
    assert_eq!(res.relinked_playlists_count, 1);

    // Purge duplicate references pointing to Winner if Playlist 1 still had both, or verify Winner is present
    let after = parse_rekordbox_pdb(&fs::read(&pdb_path).unwrap()).unwrap();
    let keep_id = after
        .tracks
        .iter()
        .find(|t| t.file_path.contains("Winner.mp3"))
        .unwrap()
        .id;
    assert!(after.playlists[0].track_ids.contains(&keep_id));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn engine_dj_relink_with_full_3_0_2_schema_preserves_order_and_cleans_duplicates() {
    let root = temp_test_dir("dedupp_reg_eng_schema");
    let db_path = root.join("Engine Library").join("Database2").join("m.db");
    fs::create_dir_all(root.join("FolderA")).unwrap();
    fs::create_dir_all(root.join("FolderB")).unwrap();
    fs::create_dir_all(root.join("FolderC")).unwrap();

    let keep_same = root.join("FolderA").join("SharedName.mp3");
    let drop_same = root.join("FolderB").join("SharedName.mp3");
    let keep_new = root.join("FolderC").join("FreshFlac.flac");
    let drop_old = root.join("FolderB").join("LegacyCopy.mp3");
    let other_track = root.join("FolderA").join("AnchorTrack.mp3");

    fs::write(&keep_same, b"winner same").unwrap();
    fs::write(&keep_new, b"winner fresh flac").unwrap();
    fs::write(&other_track, b"anchor track").unwrap();

    // Create real Engine 3.0.2 m.db with full triggers & constraints via upsert_engine_playlist_mdb
    upsert_engine_playlist_mdb(
        &db_path,
        "Warmup",
        ConflictStrategy::Update,
        &[
            EngineTrackInsertInput {
                usb_path: "FolderA/SharedName.mp3".into(),
                title: "Shared Song".into(),
                artist: "DJ A".into(),
                album: None,
                genre: None,
                bpm: Some(124.0),
                musical_key: Some("8A".into()),
                duration_sec: Some(210.0),
                bitrate_kbps: Some(320),
                file_size: Some(11),
                year: Some(2025),
                comment: None,
                sample_rate: Some(44100),
                cue_points: vec![],
                beat_grid: vec![],
                clear_cues_when_empty: false,
            },
            EngineTrackInsertInput {
                usb_path: "FolderB/SharedName.mp3".into(),
                title: "Shared Song".into(),
                artist: "DJ A".into(),
                album: None,
                genre: None,
                bpm: Some(124.0),
                musical_key: Some("8A".into()),
                duration_sec: Some(210.0),
                bitrate_kbps: Some(192),
                file_size: Some(10),
                year: Some(2025),
                comment: None,
                sample_rate: Some(44100),
                cue_points: vec![],
                beat_grid: vec![],
                clear_cues_when_empty: false,
            },
            EngineTrackInsertInput {
                usb_path: "FolderB/LegacyCopy.mp3".into(),
                title: "Legacy Song".into(),
                artist: "DJ B".into(),
                album: None,
                genre: None,
                bpm: Some(126.0),
                musical_key: Some("9A".into()),
                duration_sec: Some(220.0),
                bitrate_kbps: Some(192),
                file_size: Some(10),
                year: Some(2025),
                comment: None,
                sample_rate: Some(44100),
                cue_points: vec![StudioCuePoint {
                    slot: 0,
                    position_sec: 16.0,
                    name: "Intro".into(),
                    color: "#0c8599".into(),
                }],
                beat_grid: vec![],
                clear_cues_when_empty: false,
            },
            EngineTrackInsertInput {
                usb_path: "FolderA/AnchorTrack.mp3".into(),
                title: "Anchor".into(),
                artist: "DJ C".into(),
                album: None,
                genre: None,
                bpm: Some(128.0),
                musical_key: Some("10A".into()),
                duration_sec: Some(230.0),
                bitrate_kbps: Some(320),
                file_size: Some(12),
                year: Some(2025),
                comment: None,
                sample_rate: Some(44100),
                cue_points: vec![],
                beat_grid: vec![],
                clear_cues_when_empty: false,
            },
        ],
        "Engine Library/Database2",
    )
    .expect("create initial m.db");

    // Simulate Dedupp moving drop_same & drop_old off disk
    let engine_db = EngineDjDatabase::find_in_root(&root).unwrap();
    assert_eq!(engine_db.scan_missing_tracks().unwrap().len(), 2);

    let res = engine_db
        .relink_and_purge_duplicates(&[
            (keep_same.clone(), drop_same.clone()),
            (keep_new.clone(), drop_old.clone()),
        ])
        .expect("relink must succeed");
    assert_eq!(res.purged_count, 2);
    assert!(res.relinked_playlists_count >= 2);

    // Zero missing/red tracks remaining!
    assert_eq!(engine_db.scan_missing_tracks().unwrap().len(), 0);

    let parsed = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
    assert_eq!(parsed.playlists.len(), 1);
    assert_eq!(parsed.playlists[0].track_ids.len(), 3);
    let pl_paths: Vec<String> = parsed.playlists[0]
        .track_ids
        .iter()
        .filter_map(|id| parsed.tracks.iter().find(|t| t.id == *id).map(|t| t.usb_path.clone()))
        .collect();
    assert_eq!(
        pl_paths,
        vec![
            "FolderA/SharedName.mp3",
            "FolderC/FreshFlac.flac",
            "FolderA/AnchorTrack.mp3"
        ]
    );
    // Hot Cue on retargeted LegacyCopy -> FreshFlac was preserved!
    let fresh = parsed
        .tracks
        .iter()
        .find(|t| t.usb_path == "FolderC/FreshFlac.flac")
        .unwrap();
    assert_eq!(fresh.cue_points.len(), 1);
    assert_eq!(fresh.cue_points[0].name, "Intro");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn text_playlist_formats_preserve_special_chars_and_cues() {
    let cues = vec![StudioCuePoint {
        slot: 0,
        position_sec: 10.25,
        name: "Drop & Bass".into(),
        color: "#e8590c".into(),
    }];

    // Rekordbox XML
    let rb_xml = build_rekordbox_xml(
        "Night & Day",
        &[RekordboxXmlBuildTrack {
            usb_path: "Music/Café & Chill.mp3".into(),
            title: "Café & Chill".into(),
            artist: "D'Angelo & Friends".into(),
            album: Some("Soul".into()),
            genre: Some("House".into()),
            bpm: Some(122.0),
            musical_key: Some("8A".into()),
            duration_sec: Some(215.0),
            bitrate_kbps: Some(320),
            sample_rate: Some(44100),
            file_size: Some(8_000_000),
            year: Some(2024),
            comment: Some("OK".into()),
            cue_points: cues.clone(),
            beat_grid: vec![],
        }],
        None,
        ConflictStrategy::Merge,
    );
    let parsed_rb = parse_rekordbox_xml(&rb_xml);
    assert_eq!(parsed_rb.tracks.len(), 1);
    assert_eq!(parsed_rb.tracks[0].title, "Café & Chill");
    assert_eq!(parsed_rb.tracks[0].artist, "D'Angelo & Friends");
    assert_eq!(parsed_rb.tracks[0].cue_points.len(), 1);
    assert_eq!(parsed_rb.playlists.len(), 1);

    // Traktor NML
    let nml = build_traktor_nml(
        "Night & Day",
        &[TraktorBuildTrack {
            usb_path: "Music/Café & Chill.mp3".into(),
            title: "Café & Chill".into(),
            artist: "D'Angelo & Friends".into(),
            album: None,
            genre: None,
            bpm: Some(122.0),
            musical_key: Some("8A".into()),
            duration_sec: Some(215.0),
            bitrate_kbps: Some(320),
            comment: None,
            cue_points: cues.clone(),
        }],
        None,
        ConflictStrategy::Merge,
    );
    let parsed_nml = parse_traktor_nml(&nml);
    assert_eq!(parsed_nml.entries.len(), 1);
    assert_eq!(parsed_nml.entries[0].title, "Café & Chill");
    assert_eq!(parsed_nml.entries[0].cue_points.len(), 1);

    // VirtualDJ XML
    let vdj = build_virtualdj_database_xml(
        &[VirtualDjTrack {
            usb_path: "Music/Café & Chill.mp3".into(),
            title: "Café & Chill".into(),
            artist: "D'Angelo & Friends".into(),
            genre: Some("House".into()),
            bpm: Some(122.0),
            musical_key: Some("8A".into()),
            duration_sec: Some(215.0),
            file_size: Some(8_000_000),
            cue_points: cues,
        }],
        None,
    );
    let parsed_vdj = parse_virtualdj_database_xml(&vdj);
    assert_eq!(parsed_vdj.songs.len(), 1);
    assert_eq!(parsed_vdj.songs[0].title, "Café & Chill");
    assert_eq!(parsed_vdj.songs[0].cue_points.len(), 1);

    // M3U8
    let m3u = build_m3u8(
        &[M3u8Track {
            path: "Music/Café & Chill.mp3".into(),
            title: "Café & Chill".into(),
            artist: "D'Angelo & Friends".into(),
            duration_sec: Some(215.0),
        }],
        0,
    );
    let parsed_m3u = parse_m3u8(&m3u);
    assert_eq!(parsed_m3u.tracks.len(), 1);
    assert_eq!(parsed_m3u.tracks[0].title, "Café & Chill");

    // Serato .crate & database V2
    let crate_bytes = build_serato_crate(&["Music/Café & Chill.mp3".to_string()]);
    let parsed_crate = parse_serato_crate_bytes(&crate_bytes);
    assert_eq!(parsed_crate.len(), 1);
    assert_eq!(parsed_crate[0], "Music/Café & Chill.mp3");

    let db_bytes = build_serato_database_v2(
        &[SeratoBuildTrack {
            usb_path: "Music/Café & Chill.mp3".into(),
            title: "Café & Chill".into(),
            artist: "D'Angelo & Friends".into(),
            album: None,
            genre: None,
            bpm: Some(122.0),
            musical_key: Some("8A".into()),
            bitrate_kbps: Some(320),
            duration_sec: Some(215.0),
            file_size: Some(8_000_000),
        }],
        None,
    );
    let parsed_db = parse_serato_database_v2(&db_bytes);
    assert_eq!(parsed_db.tracks.len(), 1);
    assert_eq!(parsed_db.tracks[0].title, "Café & Chill");
}
