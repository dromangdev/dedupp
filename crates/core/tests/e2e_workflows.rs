use dedupp_core::preflight::{
    apply_preflight_tag_fixes, convert_preflight_tracks_to_cdj_wav, reaudit_preflight_tracks,
    remove_usb_junk_files, run_cabina_preflight, CabinaHardwareProfile, PreflightOptions,
    PreflightTagFix,
};
use dedupp_core::studio::{
    analyze_studio_export_with_options, execute_studio_export,
    execute_studio_export_cancellable_with_options, scan_usb_studio,
};
use dedupp_core::{
    group_duplicates, DecisionEngine, DedupeCriterion, EliminationMode, SafeActionExecutor, Scanner,
    UiLang,
};
use dj_libraries::engine_dj::{
    parse_engine_mdb, upsert_engine_playlist_mdb, EngineDjDatabase, EngineTrackInsertInput,
};
use dj_libraries::rekordbox_anlz::{compute_rekordbox_anlz_dir, parse_rekordbox_anlz_cues};
use dj_libraries::rekordbox_pdb_codec::parse_rekordbox_pdb;
use dj_libraries::rekordbox_xml::parse_rekordbox_xml;
use dj_libraries::types::{
    AudioSourceKind, BeatGridMarker, ConflictStrategy, DjSoftwareId, StudioCuePoint, StudioTrack,
    TransferCuesMode,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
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

fn write_wav_pcm_16(path: &Path, sr: u32, seconds: f32) {
    let n = (sr as f32 * seconds) as usize;
    let data_bytes = (n * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let sample = (0.35 * (TAU * 220.0 * t).sin() * 32767.0) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, wav).unwrap();
}

fn write_wav_pcm_24(path: &Path, sr: u32, seconds: f32) {
    let n = (sr as f32 * seconds) as usize;
    let data_bytes = (n * 3) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 3).to_le_bytes());
    wav.extend_from_slice(&3u16.to_le_bytes());
    wav.extend_from_slice(&24u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let s = (0.35 * (TAU * 220.0 * t).sin() * 8_388_607.0) as i32;
        let b = s.to_le_bytes();
        wav.extend_from_slice(&b[0..3]);
    }
    fs::write(path, wav).unwrap();
}

fn write_wav_float_32(path: &Path, sr: u32, seconds: f32) {
    let n = (sr as f32 * seconds) as usize;
    let data_bytes = (n * 4) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&3u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&32u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let sample = 0.4 * (TAU * 440.0 * t).sin();
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, wav).unwrap();
}

#[test]
fn e2e_scanner_dedupe_quarantine_and_engine_relink_leaves_zero_red_tracks() {
    let usb = temp_test_dir("dedupp_e2e_quarantine_engine");
    let folder_a = usb.join("FolderA");
    let folder_b = usb.join("FolderB");
    fs::create_dir_all(&folder_a).unwrap();
    fs::create_dir_all(&folder_b).unwrap();

    // Same filename in two different folders; FolderA has higher sample rate/bit depth (24-bit/48kHz)
    let keep_wav = folder_a.join("Club Tune.wav");
    let drop_wav = folder_b.join("Club Tune.wav");
    write_wav_pcm_24(&keep_wav, 48_000, 2.0);
    write_wav_pcm_16(&drop_wav, 44_100, 2.0);

    // Apply matching DJ tags so grouping is deterministic
    let fix_res = apply_preflight_tag_fixes(&[
        PreflightTagFix {
            path: keep_wav.clone(),
            artist: Some("Carlita".into()),
            title: Some("Club Tune".into()),
        },
        PreflightTagFix {
            path: drop_wav.clone(),
            artist: Some("Carlita".into()),
            title: Some("Club Tune".into()),
        },
    ]);
    assert_eq!(fix_res.fixed_count, 2);

    // Put ONLY the discarded duplicate inside Engine DJ m.db playlist "Mainstage"
    let db_path = usb.join("Engine Library").join("Database2").join("m.db");
    upsert_engine_playlist_mdb(
        &db_path,
        "Mainstage",
        ConflictStrategy::Update,
        &[EngineTrackInsertInput {
            usb_path: "FolderB/Club Tune.wav".into(),
            title: "Club Tune".into(),
            artist: "Carlita".into(),
            album: None,
            genre: None,
            bpm: Some(126.0),
            musical_key: Some("8A".into()),
            duration_sec: Some(2.0),
            bitrate_kbps: Some(705),
            file_size: Some(fs::metadata(&drop_wav).unwrap().len()),
            year: Some(2025),
            comment: None,
            sample_rate: Some(44_100),
            cue_points: vec![StudioCuePoint {
                slot: 0,
                position_sec: 0.5,
                name: "Cue 1".into(),
                color: "#e8590c".into(),
            }],
            beat_grid: vec![],
            clear_cues_when_empty: false,
        }],
        "Engine Library/Database2",
    )
    .unwrap();

    // 1. Scan USB & group duplicates
    let (tracks, libs) = Scanner::new(&usb).scan(None, |_| {});
    assert!(libs.has_engine_dj);
    assert_eq!(tracks.len(), 2);

    let groups = group_duplicates(tracks, 2.0);
    assert_eq!(groups.len(), 1);

    // 2. Decide keeping highest fidelity (keep=FolderA/24bit, discard=FolderB/16bit)
    let engine = DecisionEngine::with_lang(DedupeCriterion::HighestQuality, false, UiLang::Es);
    let dec = engine.decide(&groups[0]).expect("decision must exist");
    assert_eq!(dec.keep.path, keep_wav);
    assert_eq!(dec.discard.len(), 1);
    assert_eq!(dec.discard[0].track.path, drop_wav);

    // 3. Quarantine duplicate
    let exec_res = SafeActionExecutor::new(&usb, false)
        .execute_with_progress(&[dec.clone()], EliminationMode::Quarantine, |_| {})
        .expect("quarantine must succeed");
    assert_eq!(exec_res.total_moved, 1);
    assert!(keep_wav.is_file());
    assert!(!drop_wav.exists());

    // 4. Relink Engine DJ & verify zero red tracks and playlist updated to FolderA
    let engine_db = EngineDjDatabase::find_in_root(&usb).unwrap();
    let pairs = vec![(dec.keep.path.clone(), dec.discard[0].track.path.clone())];
    let relink_res = engine_db.relink_and_purge_duplicates(&pairs).unwrap();
    assert!(relink_res.relinked_playlists_count >= 1);
    assert!(engine_db.scan_missing_tracks().unwrap().is_empty());

    let parsed = parse_engine_mdb(&db_path, "Engine Library/Database2", None).unwrap();
    assert_eq!(parsed.playlists[0].track_ids.len(), 1);
    assert_eq!(parsed.tracks[0].usb_path, "FolderA/Club Tune.wav");
    assert_eq!(parsed.tracks[0].cue_points.len(), 1);

    let _ = fs::remove_dir_all(&usb);
}

#[test]
fn e2e_studio_export_cleans_rb7_sqlite_and_passes_preflight() {
    let root = temp_test_dir("dedupp_e2e_studio_rb_preflight");
    let src = root.join("src");
    let usb = root.join("usb");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(usb.join("PIONEER").join("rekordbox")).unwrap();

    // Plant stale Rekordbox 7 Device Library Plus SQLite files that must be cleared on PDB export
    let stale_files = [
        "exportLibrary.db",
        "exportLibrary.db-wal",
        "exportLibrary.db-shm",
        "exportSyncCore.db",
    ];
    for f in &stale_files {
        fs::write(usb.join("PIONEER").join("rekordbox").join(f), b"stale rb7 sqlite").unwrap();
    }

    let wav_path = src.join("Fisher - Losing It.wav");
    write_wav_pcm_16(&wav_path, 44_100, 2.0);
    apply_preflight_tag_fixes(&[PreflightTagFix {
        path: wav_path.clone(),
        artist: Some("Fisher".into()),
        title: Some("Losing It".into()),
    }]);

    let tr = StudioTrack {
        id: "loc:losing_it".into(),
        filename: "Fisher - Losing It.wav".into(),
        local_path: Some(wav_path.display().to_string()),
        usb_relative_path: None,
        file_size: fs::metadata(&wav_path).unwrap().len(),
        title: "Losing It".into(),
        artist: "Fisher".into(),
        album: "Single".into(),
        genre: "Tech House".into(),
        bpm: 125.0,
        musical_key: "6A".into(),
        duration_sec: 2,
        bitrate: 705,
        sample_rate: 44_100,
        year: 2024,
        comment: String::new(),
        rating: 0,
        artwork_data_url: None,
        cue_points: vec![StudioCuePoint {
            slot: 0,
            position_sec: 0.4,
            name: "A IA".into(),
            color: "#e8590c".into(),
        }],
        beat_grid: vec![BeatGridMarker {
            position_sec: 0.1,
            bpm: 125.0,
            beat_number: 1,
        }],
        source_kind: AudioSourceKind::LocalFile,
        present_in_formats: Vec::new(),
    };

    let fmts = vec![DjSoftwareId::RekordboxPdb, DjSoftwareId::EngineDj];
    let strats: HashMap<DjSoftwareId, ConflictStrategy> =
        fmts.iter().map(|f| (*f, ConflictStrategy::Update)).collect();

    let res = execute_studio_export(&usb, "Club USB", &[tr], &fmts, &strats, true, |_| {})
        .expect("studio export must succeed");
    assert_eq!(res.exported_formats.len(), 2);

    // 1. Verify stale RB7 SQLite files were removed
    for f in &stale_files {
        assert!(
            !usb.join("PIONEER").join("rekordbox").join(f).exists(),
            "stale RB7 file {f} should be cleaned"
        );
    }

    // 2. Verify export.pdb analyze_path starts with /PIONEER/USBANLZ/
    let pdb = parse_rekordbox_pdb(&fs::read(usb.join("PIONEER").join("rekordbox").join("export.pdb")).unwrap()).unwrap();
    assert_eq!(pdb.tracks.len(), 1);
    assert!(pdb.tracks[0]
        .analyze_path
        .as_deref()
        .is_some_and(|p| p.starts_with("/PIONEER/USBANLZ/")));

    // 3. Verify Studio rescan preserves cues & beatgrid
    let scanned = scan_usb_studio(&usb).unwrap();
    assert_eq!(scanned.existing_tracks.len(), 1);
    assert_eq!(scanned.existing_tracks[0].cue_points.len(), 1);
    assert!(!scanned.existing_tracks[0].beat_grid.is_empty());

    // 4. Verify Pre-Flight CDJ-3000 sees zero critical issues
    let preflight = run_cabina_preflight(
        &usb,
        &PreflightOptions {
            profile: CabinaHardwareProfile::Cdj3000,
            run_acoustic: false,
            target_paths: None,
            scope_label: None,
            lang: Some("es".into()),
        },
        None,
        |_| {},
    )
    .unwrap();
    assert_eq!(preflight.critical_tracks_count, 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn e2e_preflight_repair_junk_tags_and_32bit_float_improves_score() {
    let usb = temp_test_dir("dedupp_e2e_preflight_repair");
    let wav_32f = usb.join("Daft Punk - One More Time.wav");
    let junk = usb.join("._Daft Punk - One More Time.wav");
    write_wav_float_32(&wav_32f, 96_000, 1.5);
    fs::write(&junk, b"macOS AppleDouble").unwrap();

    let opts = PreflightOptions {
        profile: CabinaHardwareProfile::Cdj2000Nxs2,
        run_acoustic: false,
        target_paths: None,
        scope_label: None,
        lang: Some("en".into()),
    };
    let initial = run_cabina_preflight(&usb, &opts, None, |_| {}).unwrap();
    assert_eq!(initial.critical_tracks_count, 1);
    assert_eq!(initial.db_health.junk_files_count, 1);
    assert!(initial.readiness_score < 100);

    // Clean junk, convert 32-bit/96kHz -> 24-bit/48kHz WAV, fix suggested tags, re-audit
    assert_eq!(remove_usb_junk_files(&[junk.clone()]).removed_count, 1);
    let conv = convert_preflight_tracks_to_cdj_wav(
        &usb,
        std::slice::from_ref(&wav_32f),
        48_000,
        |_, _, _| {},
    );
    assert_eq!(conv.converted_count, 1);
    let fix = apply_preflight_tag_fixes(&[PreflightTagFix {
        path: wav_32f.clone(),
        artist: Some("Daft Punk".into()),
        title: Some("One More Time".into()),
    }]);
    assert_eq!(fix.fixed_count, 1);

    let reaudit = reaudit_preflight_tracks(
        &usb,
        CabinaHardwareProfile::Cdj2000Nxs2,
        false,
        Some("en"),
        std::slice::from_ref(&wav_32f),
    )
    .unwrap();
    assert_eq!(reaudit.len(), 1);
    assert!(reaudit[0].decode_ok);
    assert!(!reaudit[0].can_convert_cdj_wav);
    assert!(!reaudit[0]
        .issues
        .iter()
        .any(|i| i.code == "UNSUPPORTED_SAMPLE_RATE" || i.code == "CORRUPT_DECODE"));

    let _ = fs::remove_dir_all(&usb);
}

#[test]
fn e2e_localization_es_en_fr_consistency() {
    let dir = temp_test_dir("dedupp_e2e_langs");
    let hi = dir.join("Track_Hi.wav");
    let lo = dir.join("Track_Lo.wav");
    write_wav_pcm_24(&hi, 48_000, 1.5);
    write_wav_pcm_16(&lo, 44_100, 1.5);
    apply_preflight_tag_fixes(&[
        PreflightTagFix {
            path: hi.clone(),
            artist: Some("Artist".into()),
            title: Some("Track".into()),
        },
        PreflightTagFix {
            path: lo.clone(),
            artist: Some("Artist".into()),
            title: Some("Track".into()),
        },
    ]);

    let (tracks, _) = Scanner::new(&dir).scan(None, |_| {});
    let groups = group_duplicates(tracks, 2.0);
    assert_eq!(groups.len(), 1);

    let mut summaries = Vec::new();
    for lang in [UiLang::Es, UiLang::En, UiLang::Fr] {
        let dec = DecisionEngine::with_lang(DedupeCriterion::HighestQuality, false, lang)
            .decide(&groups[0])
            .unwrap();
        assert!(!dec.summary_reason.trim().is_empty());
        assert!(!dec.summary_reason.contains('{'));
        summaries.push(dec.summary_reason);
    }
    assert_ne!(summaries[0], summaries[1]);
    assert_ne!(summaries[1], summaries[2]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_studio_export_normalizes_rekordbox_diacritics_for_copied_files_and_metadata() {
    let root = temp_test_dir("dedupp_e2e_rb_diacritics");
    let local_dir = root.join("local");
    let usb = root.join("usb");
    fs::create_dir_all(&local_dir).unwrap();
    fs::create_dir_all(&usb).unwrap();

    // Includes both NFC precomposed and macOS NFD decomposed diacritics
    let src_filename = "Cafe\u{0301} & Ñoño - Canción Ünique.wav";
    let src_wav = local_dir.join(src_filename);
    write_wav_pcm_16(&src_wav, 44_100, 1.5);
    let src_size = fs::metadata(&src_wav).unwrap().len();

    let tr = StudioTrack {
        id: "tr_diacritics".into(),
        title: "Canción Ünique".into(),
        artist: "Café & Ñoño".into(),
        album: "Edición Crème".into(),
        genre: "Electrónica".into(),
        filename: src_filename.into(),
        local_path: Some(src_wav.display().to_string()),
        usb_relative_path: None,
        file_size: src_size,
        duration_sec: 2,
        bpm: 124.0,
        musical_key: "8A".into(),
        bitrate: 705,
        sample_rate: 44_100,
        year: 2024,
        comment: "Álbum España".into(),
        rating: 0,
        artwork_data_url: None,
        cue_points: vec![StudioCuePoint {
            slot: 0,
            position_sec: 0.4,
            name: "Subidón Ñ".into(),
            color: "#e8590c".into(),
        }],
        beat_grid: vec![BeatGridMarker {
            position_sec: 0.1,
            bpm: 124.0,
            beat_number: 1,
        }],
        source_kind: AudioSourceKind::LocalFile,
        present_in_formats: Vec::new(),
    };

    let fmts = vec![
        DjSoftwareId::RekordboxPdb,
        DjSoftwareId::RekordboxXml,
        DjSoftwareId::EngineDj,
    ];
    let strats: HashMap<DjSoftwareId, ConflictStrategy> =
        fmts.iter().map(|f| (*f, ConflictStrategy::Update)).collect();

    let res = execute_studio_export_cancellable_with_options(
        &usb,
        "Sesión Verano — Málaga",
        &[tr.clone()],
        &fmts,
        &strats,
        false,
        TransferCuesMode::IncludeAll,
        true,
        None,
        |_| {},
    )
    .expect("diacritics-normalized export must succeed");
    assert_eq!(res.exported_formats.len(), 3);
    assert_eq!(res.copied_audio_files, 1);

    // 1. Copied file and artist folder on USB must be ASCII without diacritics
    let expected_rel = "Contents/Cafe & Nono/Cafe & Nono - Cancion Unique.wav";
    assert!(
        usb.join(expected_rel).is_file(),
        "expected normalized audio file at {expected_rel}"
    );
    assert!(expected_rel.is_ascii());

    // 2. Rekordbox export.pdb + ANLZ must have normalized playlist title, track metadata & cue names
    let pdb = parse_rekordbox_pdb(
        &fs::read(usb.join("PIONEER").join("rekordbox").join("export.pdb")).unwrap(),
    )
    .unwrap();
    assert_eq!(pdb.playlists.len(), 1);
    assert_eq!(pdb.playlists[0].name, "Sesion Verano - Malaga");
    assert_eq!(pdb.tracks.len(), 1);
    assert_eq!(pdb.tracks[0].usb_path, expected_rel);
    assert_eq!(pdb.tracks[0].title, "Cancion Unique");
    assert_eq!(pdb.tracks[0].artist, "Cafe & Nono");

    let anlz_dir = compute_rekordbox_anlz_dir(expected_rel);
    let dat_cues = parse_rekordbox_anlz_cues(
        &fs::read(usb.join(&anlz_dir).join("ANLZ0000.DAT")).unwrap(),
    );
    assert_eq!(dat_cues.len(), 1);
    let ext_cues = parse_rekordbox_anlz_cues(
        &fs::read(usb.join(&anlz_dir).join("ANLZ0000.EXT")).unwrap(),
    );
    assert_eq!(ext_cues.len(), 1);
    assert_eq!(ext_cues[0].name, "Subidon N");

    // 3. Rekordbox XML must also have normalized metadata, playlist & cues
    let rb_xml = parse_rekordbox_xml(&fs::read_to_string(usb.join("rekordbox.xml")).unwrap());
    assert_eq!(rb_xml.playlists.len(), 1);
    assert_eq!(rb_xml.playlists[0].name, "Sesion Verano - Malaga");
    assert_eq!(rb_xml.tracks.len(), 1);
    assert_eq!(rb_xml.tracks[0].usb_path, expected_rel);
    assert_eq!(rb_xml.tracks[0].title, "Cancion Unique");
    assert_eq!(rb_xml.tracks[0].artist, "Cafe & Nono");
    assert_eq!(rb_xml.tracks[0].album.as_deref(), Some("Edicion Creme"));
    assert_eq!(rb_xml.tracks[0].genre.as_deref(), Some("Electronica"));
    assert_eq!(rb_xml.tracks[0].comment.as_deref(), Some("Album Espana"));
    assert_eq!(rb_xml.tracks[0].cue_points[0].name, "Subidon N");

    // 4. Engine DJ keeps rich UTF-8 title/playlist while linking to the exact normalized USB file
    let eng = parse_engine_mdb(
        &usb.join("Engine Library/Database2/m.db"),
        "Engine Library/Database2",
        None,
    )
    .unwrap();
    assert_eq!(eng.playlists[0].title, "Sesión Verano — Málaga");
    assert_eq!(eng.tracks[0].title, "Canción Ünique");
    assert_eq!(eng.tracks[0].usb_path, expected_rel);

    // 5. Conflict analyzer with normalize=true recognizes existing normalized Rekordbox playlist
    let reports = analyze_studio_export_with_options(
        &usb,
        "Sesión Verano — Málaga",
        &[tr],
        &fmts,
        true,
    )
    .unwrap();
    assert!(reports.iter().all(|r| r.existing_playlist.is_some()));

    let _ = fs::remove_dir_all(&root);
}
