use chrono::{DateTime, Utc};
use dj_libraries::serato::{
    build_serato_beatgrid_payload, build_serato_markers2_payload, build_serato_markers_v1_payload,
    parse_serato_markers2_payload, parse_serato_markers_v1_payload,
};
use dj_libraries::types::{BeatGridMarker, StudioCuePoint};
use dj_libraries::TrackDjInfo;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::id3::v2::{BinaryFrame, Frame, FrameId, GeneralEncapsulatedObject, Id3v2Tag};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mpeg::MpegFile;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, TagExt};
use lofty::TextEncoding;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AudioReadError {
    #[error("Error de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("Error parseando audio con lofty: {0}")]
    Lofty(#[from] lofty::error::LoftyError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AudioFormatTier {
    LossyLow = 1,       // MP3 < 192kbps
    LossyMedium = 2,    // MP3 192-256kbps, AAC < 256
    LossyHigh = 3,      // MP3 320kbps, AAC 256-320kbps, OGG Vorbis/Opus alta calidad
    Lossless = 4,       // FLAC, ALAC, WAV, AIFF
    LosslessHiRes = 5,  // 24-bit / 96kHz+
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioMetadata {
    pub path: PathBuf,
    pub filename: String,
    pub file_size_bytes: u64,
    pub modified_time: DateTime<Utc>,
    pub extension: String,
    pub is_lossless: bool,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub bit_depth: Option<u8>,
    pub duration_seconds: f64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub quality_tier: AudioFormatTier,
    pub dj_info: TrackDjInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acoustic: Option<crate::acoustic::AcousticQualityReport>,
}

impl AudioMetadata {
    /// Lee e inspecciona un archivo de audio con lofty de forma ultra-rápida
    pub fn read_from_path<P: AsRef<Path>>(path: P) -> Result<Self, AudioReadError> {
        let path = path.as_ref();
        let metadata = fs::metadata(path)?;
        let file_size_bytes = metadata.len();
        let modified_sys = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let modified_time: DateTime<Utc> = modified_sys.into();

        let filename = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        let tagged_file = Probe::open(path)?.read()?;
        let properties = tagged_file.properties();

        let duration_seconds = properties.duration().as_secs_f64();
        let bitrate_kbps = properties.audio_bitrate().unwrap_or(0);
        let sample_rate_hz = properties.sample_rate().unwrap_or(44100);
        let bit_depth = properties.bit_depth();

        // Extracción de etiquetas principales (ID3, Vorbis, MP4, etc.)
        let tag = tagged_file
        .tag(lofty::tag::TagType::Id3v2)
        .or_else(|| tagged_file.primary_tag())
        .or_else(|| tagged_file.first_tag());
        let title = tag.and_then(|t| t.title().map(|s| s.to_string()));
        let artist = tag.and_then(|t| t.artist().map(|s| s.to_string()));
        let album = tag.and_then(|t| t.album().map(|s| s.to_string()));

        let is_lossless = matches!(
            extension.as_str(),
            "flac" | "wav" | "aif" | "aiff" | "alac"
        );

        let quality_tier = calculate_tier(is_lossless, bitrate_kbps, sample_rate_hz, bit_depth);

        Ok(Self {
            path: path.to_path_buf(),
            filename,
            file_size_bytes,
            modified_time,
            extension,
            is_lossless,
            bitrate_kbps,
            sample_rate_hz,
            bit_depth,
            duration_seconds,
            title,
            artist,
            album,
            quality_tier,
            dj_info: TrackDjInfo::default(),
            acoustic: None,
        })
    }

    /// Puntuación combinada: metadatos técnicos + ajuste por análisis acústico espectral real
    pub fn effective_quality_score(&self) -> i64 {
        let base = self.quality_score() as i64;
        if let Some(ref ac) = self.acoustic {
            base + ac.score_adjustment()
        } else {
            base
        }
    }

    /// Puntuación técnica de calidad de 0 a 10000 para ordenar con precisión
    pub fn quality_score(&self) -> u64 {
        let mut score: u64 = match self.quality_tier {
            AudioFormatTier::LosslessHiRes => 9000,
            AudioFormatTier::Lossless => 7000,
            AudioFormatTier::LossyHigh => 4000,
            AudioFormatTier::LossyMedium => 2000,
            AudioFormatTier::LossyLow => 1000,
        };

        // Añadir peso por bitrate (hasta 320+ kbps)
        score += (self.bitrate_kbps as u64).min(500);

        // Añadir peso por sample rate
        if self.sample_rate_hz >= 96000 {
            score += 400;
        } else if self.sample_rate_hz >= 48000 {
            score += 200;
        }

        // Añadir peso por bit depth
        if let Some(depth) = self.bit_depth {
            if depth >= 24 {
                score += 300;
            }
        }

        score
    }
}

fn calculate_tier(
    is_lossless: bool,
    bitrate_kbps: u32,
    sample_rate_hz: u32,
    bit_depth: Option<u8>,
) -> AudioFormatTier {
    if is_lossless {
        if sample_rate_hz >= 96000 || bit_depth.unwrap_or(16) > 16 {
            AudioFormatTier::LosslessHiRes
        } else {
            AudioFormatTier::Lossless
        }
    } else if bitrate_kbps >= 300 {
        AudioFormatTier::LossyHigh
    } else if bitrate_kbps >= 192 {
        AudioFormatTier::LossyMedium
    } else {
        AudioFormatTier::LossyLow
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtendedAudioTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub duration_sec: u32,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub year: u16,
    pub comment: Option<String>,
    pub file_size: u64,
    pub artwork_data_url: Option<String>,
    pub cue_points: Vec<StudioCuePoint>,
    pub beat_grid: Vec<dj_libraries::types::BeatGridMarker>,
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(triple >> 18) & 0x3f] as char);
        out.push(TABLE[(triple >> 12) & 0x3f] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(triple >> 6) & 0x3f] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[triple & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

pub fn read_extended_audio_tags(path: &Path, include_artwork: bool) -> ExtendedAudioTags {
    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let Ok(tagged_file) = Probe::open(path).and_then(|p| p.read()) else {
        return ExtendedAudioTags {
            file_size,
            ..Default::default()
        };
    };

    let props = tagged_file.properties();
    let duration_sec = props.duration().as_secs_f64().round() as u32;
    let bitrate_kbps = props.audio_bitrate().unwrap_or(0);
    let sample_rate_hz = props.sample_rate().unwrap_or(44100);

    let tag = tagged_file
        .tag(lofty::tag::TagType::Id3v2)
        .or_else(|| tagged_file.primary_tag())
        .or_else(|| tagged_file.first_tag());
    let title = tag
        .and_then(|t| t.title())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let artist = tag
        .and_then(|t| t.artist())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let album = tag
        .and_then(|t| t.album())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let genre = tag
        .and_then(|t| t.genre())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let comment = tag
        .and_then(|t| t.comment())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let year = tag.and_then(|t| t.year()).unwrap_or(0) as u16;

    let bpm = tag
        .and_then(|t| {
            t.get_string(&ItemKey::Bpm)
                .or_else(|| t.get_string(&ItemKey::IntegerBpm))
        })
        .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|b| *b > 20.0 && *b < 300.0)
        .map(|b| (b * 100.0).round() / 100.0);

    let musical_key = tag
        .and_then(|t| t.get_string(&ItemKey::InitialKey))
        .map(|raw| {
            let trimmed = raw.trim();
            if let Some(idx) = dj_libraries::harmonic::camelot_to_engine_key(Some(trimmed)) {
                dj_libraries::harmonic::engine_key_to_camelot(Some(idx), Some(true))
            } else {
                trimmed.to_string()
            }
        })
        .filter(|s| !s.is_empty());

    let artwork_data_url = if include_artwork {
        tag.and_then(|t| t.pictures().first()).and_then(|pic| {
            let data = pic.data();
            if data.is_empty() || data.len() > 2 * 1024 * 1024 {
                return None;
            }
            let mime = pic
                .mime_type()
                .map(|m| m.as_str())
                .filter(|m| !m.is_empty())
                .unwrap_or("image/jpeg");
            Some(format!("data:{mime};base64,{}", encode_base64(data)))
        })
    } else {
        None
    };

    let (cue_points, beat_grid) = read_serato_metadata_from_audio(path);

    ExtendedAudioTags {
        title,
        artist,
        album,
        genre,
        bpm,
        musical_key,
        duration_sec,
        bitrate_kbps,
        sample_rate_hz,
        year,
        comment,
        file_size,
        artwork_data_url,
        cue_points,
        beat_grid,
    }
}

const GEOB_FRAME_ID: FrameId<'static> = FrameId::Valid(Cow::Borrowed("GEOB"));

fn extract_id3v2_tag(path: &Path) -> Option<Id3v2Tag> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mut file = fs::File::open(path).ok()?;
    let opts = ParseOptions::default();
    match ext.as_str() {
        "mp3" => MpegFile::read_from(&mut file, opts)
            .ok()
            .and_then(|f| f.id3v2().cloned()),
        "aif" | "aiff" => AiffFile::read_from(&mut file, opts)
            .ok()
            .and_then(|f| f.id3v2().cloned()),
        "wav" => WavFile::read_from(&mut file, opts)
            .ok()
            .and_then(|f| f.id3v2().cloned()),
        _ => None,
    }
}

/// Reads Serato `GEOB` hot cues (`Serato Markers2`/`Serato Markers_`) and BeatGrid (`Serato BeatGrid`) from MP3/AIFF/WAV.
pub fn read_serato_metadata_from_audio(
    path: &Path,
) -> (Vec<StudioCuePoint>, Vec<dj_libraries::types::BeatGridMarker>) {
    let Some(tag) = extract_id3v2_tag(path) else {
        return (Vec::new(), Vec::new());
    };
    let mut markers2_cues = Vec::new();
    let mut markers1_cues = Vec::new();
    let mut beat_grid = Vec::new();

    for frame in &tag {
        if let Frame::Binary(bf) = frame {
            if bf.id().as_str() == "GEOB" {
                if let Ok(geob) = GeneralEncapsulatedObject::parse(&bf.data, bf.flags()) {
                    match geob.descriptor.as_deref() {
                        Some("Serato Markers2") => {
                            let parsed = parse_serato_markers2_payload(&geob.data);
                            if !parsed.is_empty() {
                                markers2_cues = parsed;
                            }
                        }
                        Some("Serato Markers_") => {
                            let parsed = parse_serato_markers_v1_payload(&geob.data);
                            if !parsed.is_empty() {
                                markers1_cues = parsed;
                            }
                        }
                        Some("Serato BeatGrid") => {
                            let parsed = dj_libraries::serato::parse_serato_beatgrid_payload(&geob.data);
                            if !parsed.is_empty() {
                                beat_grid = parsed;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let cues = if !markers2_cues.is_empty() {
        markers2_cues
    } else {
        markers1_cues
    };
    (cues, beat_grid)
}

/// Reads Serato `GEOB` (`Serato Markers2` or legacy `Serato Markers_`) hot cues from MP3/AIFF/WAV.
pub fn read_serato_cues_from_audio(path: &Path) -> Vec<StudioCuePoint> {
    read_serato_metadata_from_audio(path).0
}

/// Writes `Serato Markers2` & `Serato Markers_` ID3v2 `GEOB` frames to MP3/AIFF/WAV files.
/// Only call on destination/USB copies — never mutate user's local library originals.
pub fn write_serato_cues_to_audio(
    path: &Path,
    cues: &[StudioCuePoint],
) -> Result<(), AudioReadError> {
    write_serato_metadata_to_audio(path, cues, &[], None)
}

/// Writes Serato Hot Cues (`Serato Markers2`/`Serato Markers_`) and, if missing, `Serato BeatGrid` GEOB tags.
/// Only call on destination/USB copies — never mutate user's local library originals.
pub fn write_serato_metadata_to_audio(
    path: &Path,
    cues: &[StudioCuePoint],
    beat_grid: &[BeatGridMarker],
    bpm: Option<f64>,
) -> Result<(), AudioReadError> {
    if cues.is_empty() && beat_grid.is_empty() {
        return Ok(());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "mp3" | "aif" | "aiff" | "wav") {
        return Ok(());
    }

    let mut id3v2 = extract_id3v2_tag(path).unwrap_or_default();
    let mut has_existing_beatgrid = false;
    id3v2.retain(|frame| {
        if let Frame::Binary(bf) = frame {
            if bf.id().as_str() == "GEOB" {
                if let Ok(geob) = GeneralEncapsulatedObject::parse(&bf.data, bf.flags()) {
                    if !cues.is_empty()
                        && matches!(
                            geob.descriptor.as_deref(),
                            Some("Serato Markers2") | Some("Serato Markers_")
                        )
                    {
                        return false;
                    }
                    if geob.descriptor.as_deref() == Some("Serato BeatGrid") && !geob.data.is_empty() {
                        has_existing_beatgrid = true;
                    }
                }
            }
        }
        true
    });

    if !cues.is_empty() {
        let m2_payload = build_serato_markers2_payload(cues);
        let m2_geob = GeneralEncapsulatedObject::new(
            TextEncoding::Latin1,
            Some("application/octet-stream".to_string()),
            Some(String::new()),
            Some("Serato Markers2".to_string()),
            m2_payload,
        );
        id3v2.insert(Frame::Binary(BinaryFrame::new(
            GEOB_FRAME_ID,
            m2_geob.as_bytes(),
        )));

        let m1_payload = build_serato_markers_v1_payload(cues);
        let m1_geob = GeneralEncapsulatedObject::new(
            TextEncoding::Latin1,
            Some("application/octet-stream".to_string()),
            Some(String::new()),
            Some("Serato Markers_".to_string()),
            m1_payload,
        );
        id3v2.insert(Frame::Binary(BinaryFrame::new(
            GEOB_FRAME_ID,
            m1_geob.as_bytes(),
        )));
    }

    if !has_existing_beatgrid && !beat_grid.is_empty() {
        let bg_payload = build_serato_beatgrid_payload(beat_grid, bpm);
        if !bg_payload.is_empty() {
            let bg_geob = GeneralEncapsulatedObject::new(
                TextEncoding::Latin1,
                Some("application/octet-stream".to_string()),
                Some(String::new()),
                Some("Serato BeatGrid".to_string()),
                bg_payload,
            );
            id3v2.insert(Frame::Binary(BinaryFrame::new(
                GEOB_FRAME_ID,
                bg_geob.as_bytes(),
            )));
        }
    }

    id3v2.save_to_path(path, WriteOptions::default())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_serato_geob_wav_file_roundtrip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("dedupp_serato_geob_{nanos}.wav"));
        // Minimal valid 48-byte PCM WAV file (44-byte header + 4 bytes silence)
        let mut wav = Vec::with_capacity(48);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&40u32.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&2u16.to_le_bytes()); // stereo
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4u32.to_le_bytes());
        wav.extend_from_slice(&[0u8; 4]);
        fs::write(&tmp, &wav).unwrap();

        let cues = vec![
            StudioCuePoint {
                slot: 0,
                position_sec: 8.5,
                name: "Intro Cue".into(),
                color: "#e8590c".into(),
            },
            StudioCuePoint {
                slot: 4,
                position_sec: 72.125,
                name: "Drop".into(),
                color: "#c92a2a".into(),
            },
        ];
        write_serato_cues_to_audio(&tmp, &cues).expect("GEOB write failed");
        let parsed = read_serato_cues_from_audio(&tmp);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].slot, 0);
        assert_eq!(parsed[0].name, "Intro Cue");
        assert!((parsed[0].position_sec - 8.5).abs() < 0.002);
        assert_eq!(parsed[1].slot, 4);
        assert_eq!(parsed[1].color, "#c92a2a");

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn test_symphonia_waveform_data_distinguishes_silence_and_kick() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("dedupp_wave_test_{nanos}.wav"));
        // Build 1.0 sec stereo 44.1kHz WAV: first 0.5s quiet (amp ~0.02), second 0.5s loud 60Hz bass + click
        let num_frames = 44100usize;
        let data_bytes = (num_frames * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_frames {
            let s = if i < num_frames / 2 {
                ((i as f32 * 0.05).sin() * 500.0) as i16
            } else {
                ((i as f32 * std::f32::consts::TAU * 65.0 / 44100.0).sin() * 28000.0) as i16
            };
            wav.extend_from_slice(&s.to_le_bytes());
            wav.extend_from_slice(&s.to_le_bytes());
        }
        fs::write(&tmp, &wav).unwrap();

        let wf = compute_waveform_data(&tmp, 64);
        assert_eq!(wf.peaks.len(), 64);
        assert_eq!(wf.rms.len(), 64);
        assert_eq!(wf.low.len(), 64);
        // Quiet half vs loud bass half contrast
        assert!(wf.peaks[8] < 0.2, "expected quiet first half, got {}", wf.peaks[8]);
        assert!(wf.peaks[50] > 0.7, "expected loud second half, got {}", wf.peaks[50]);
        assert!(wf.low[50] >= wf.high[50], "expected bass-heavy spectrum on 65Hz sine");

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn test_symphonia_skips_id3v2_and_decodes_mp3() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("dedupp_id3_mp3_test_{nanos}.mp3"));

        // Synthetic ID3v2.3 tag containing fake 0xFF 0xE0 bytes (simulating embedded JPEG APIC art)
        // followed by valid 128 kbps 44.1 kHz MPEG-1 Layer III frames (`0xFF 0xFB 0x90 0x64`, 417 B each).
        let payload_len = 256usize;
        let mut mp3 = Vec::new();
        mp3.extend_from_slice(b"ID3\x03\x00\x00");
        // Synchsafe 256 = 0x00 0x00 0x02 0x00
        mp3.extend_from_slice(&[0x00, 0x00, 0x02, 0x00]);
        mp3.extend_from_slice(b"APIC");
        mp3.extend_from_slice(&((payload_len - 10) as u32).to_be_bytes());
        mp3.extend_from_slice(&[0x00, 0x00]);
        // Fill tag body with false MPEG Layer-I sync sequences (0xFF 0xFE 0x00 0x00)
        for _ in 0..((payload_len - 10) / 4) {
            mp3.extend_from_slice(&[0xff, 0xfe, 0x10, 0x00]);
        }
        while mp3.len() < 10 + payload_len {
            mp3.push(0x00);
        }

        // Append 12 valid MPEG-1 Layer III CBR 128kbps 44.1kHz stereo frames (417 bytes each)
        let mut frame = vec![0u8; 417];
        frame[0] = 0xff;
        frame[1] = 0xfb;
        frame[2] = 0x90;
        frame[3] = 0x64;
        for _ in 0..12 {
            mp3.extend_from_slice(&frame);
        }
        fs::write(&tmp, &mp3).unwrap();

        let decoded = super::decode_waveform_symphonia(&tmp, 64);
        assert!(decoded.is_some(), "expected Symphonia to skip ID3v2 and decode MP3 frames");
        let wf = decoded.unwrap();
        assert_eq!(wf.peaks.len(), 64);

        let _ = fs::remove_file(&tmp);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformData {
    pub peaks: Vec<f32>,
    pub rms: Vec<f32>,
    pub low: Vec<u8>,
    pub mid: Vec<u8>,
    pub high: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_sec_exact: Option<f64>,
}

#[derive(Default, Clone, Copy)]
struct BandBucket {
    peak: f32,
    sum_sq: f64,
    low_sq: f64,
    mid_sq: f64,
    high_sq: f64,
    count: u64,
}

static WAVEFORM_CACHE: OnceLock<Mutex<HashMap<(PathBuf, u64, usize), WaveformData>>> =
    OnceLock::new();

/// Standard target bin count shared between the VFD deck preview and structural Auto-Hot-Cue AI
/// so the decoded 3-band waveform is reused straight from `WAVEFORM_CACHE`.
pub fn preview_waveform_bins(duration_sec: u32) -> usize {
    ((duration_sec.max(30) as usize) * 100).clamp(4000, 20_000)
}

/// Decodes real PCM samples via `symphonia` (FLAC, MP3, WAV, AIFF, M4A/AAC, ALAC, OGG)
/// and extracts normalized peak/RMS amplitudes plus 3-band spectral energy (Low/Mid/High)
/// so DJs can visually spot kicks, vocals, breakdowns, and drops for accurate cue placement.
pub fn compute_waveform_data(path: &Path, bins: usize) -> WaveformData {
    let target_bins = bins.clamp(64, 24_000);
    let mtime_secs = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cache_key = (path.to_path_buf(), mtime_secs, target_bins);

    let cache = WAVEFORM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&cache_key) {
            return hit.clone();
        }
    }

    let computed = decode_waveform_symphonia(path, target_bins)
        .unwrap_or_else(|| fallback_waveform_data(path, target_bins));

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(cache_key, computed.clone());
    }
    computed
}

fn decode_waveform_symphonia(path: &Path, target_bins: usize) -> Option<WaveformData> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let file = fs::File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let track_id = track.id;
    let audio_params = track.codec_params.as_ref()?.audio()?;
    let sr = audio_params.sample_rate.unwrap_or(44100).max(8000) as f32;

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .ok()?;

    // 2nd-order cascaded low-pass crossover (~200 Hz / ~2400 Hz, 12 dB/oct) for crisp DJ 3-band coloring
    let two_pi = std::f32::consts::TAU;
    let alpha_low = (two_pi * (200.0 / 0.6436) / sr).clamp(0.002, 0.55);
    let alpha_mid = (two_pi * (2400.0 / 0.6436) / sr).clamp(0.05, 0.90);
    let mut lp_low1 = 0.0f32;
    let mut lp_low2 = 0.0f32;
    let mut lp_mid1 = 0.0f32;
    let mut lp_mid2 = 0.0f32;

    // Stream into ~6 ms micro-chunks (~160 chunks/sec) so kicks & hi-hat transients stay razor sharp
    let chunk_frames = ((sr as u64) / 160).max(256);
    let mut chunks: Vec<BandBucket> = Vec::with_capacity(16_384);
    let mut cur = BandBucket::default();
    let mut sample_buf: Vec<f32> = Vec::new();
    let mut total_pcm_frames: u64 = 0;

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };

        let ch = decoded.spec().channels().count().max(1);
        sample_buf.clear();
        decoded.copy_to_vec_interleaved(&mut sample_buf);

        for frame in sample_buf.chunks_exact(ch) {
            let mut mono = 0.0f32;
            for &s in frame {
                mono += s;
            }
            mono /= ch as f32;
            let abs_m = mono.abs();

            lp_low1 += alpha_low * (mono - lp_low1);
            lp_low2 += alpha_low * (lp_low1 - lp_low2);
            lp_mid1 += alpha_mid * (mono - lp_mid1);
            lp_mid2 += alpha_mid * (lp_mid1 - lp_mid2);
            let band_low = lp_low2;
            let band_mid = lp_mid2 - lp_low2;
            let band_high = mono - lp_mid2;

            if abs_m > cur.peak {
                cur.peak = abs_m;
            }
            cur.sum_sq += (mono as f64) * (mono as f64);
            cur.low_sq += (band_low as f64) * (band_low as f64);
            cur.mid_sq += (band_mid as f64) * (band_mid as f64);
            cur.high_sq += (band_high as f64) * (band_high as f64);
            cur.count += 1;
            total_pcm_frames += 1;

            if cur.count >= chunk_frames {
                chunks.push(cur);
                cur = BandBucket::default();
            }
        }
    }

    if cur.count > 0 {
        chunks.push(cur);
    }
    if chunks.is_empty() {
        return None;
    }

    let mut out_buckets = vec![BandBucket::default(); target_bins];
    let total_chunks = chunks.len();
    for (ci, chunk) in chunks.iter().enumerate() {
        let b0 = (ci * target_bins) / total_chunks;
        let b1 = (((ci + 1) * target_bins) / total_chunks).max(b0 + 1).min(target_bins);
        for b in &mut out_buckets[b0..b1] {
            if chunk.peak > b.peak {
                b.peak = chunk.peak;
            }
            b.sum_sq += chunk.sum_sq;
            b.low_sq += chunk.low_sq;
            b.mid_sq += chunk.mid_sq;
            b.high_sq += chunk.high_sq;
            b.count += chunk.count;
        }
    }
    // Fill any sparse buckets if chunk count < target_bins
    if total_chunks < target_bins {
        for (i, b) in out_buckets.iter_mut().enumerate() {
            if b.count == 0 {
                let src_idx = (i * total_chunks) / target_bins;
                *b = chunks[src_idx];
            }
        }
    }

    let chunk_hz = sr as f64 / chunk_frames as f64;
    let detected_bpm = estimate_bpm_from_chunks(&chunks, chunk_hz);
    let mut out = finalize_buckets(&out_buckets);
    out.detected_bpm = detected_bpm;
    out.duration_sec_exact = Some(total_pcm_frames as f64 / sr as f64);
    Some(out)
}

fn estimate_bpm_from_chunks(chunks: &[BandBucket], chunk_hz: f64) -> Option<f64> {
    if chunks.len() < (chunk_hz * 10.0) as usize || chunk_hz <= 20.0 {
        return None;
    }
    // Use middle window (up to 90s) to avoid silent intros/outros
    let max_win = (chunk_hz * 90.0) as usize;
    let start = if chunks.len() > max_win { (chunks.len() - max_win) / 2 } else { 0 };
    let slice = &chunks[start..(start + max_win).min(chunks.len())];

    let mut onset = Vec::with_capacity(slice.len());
    let mut prev = 0.0f64;
    for b in slice {
        let e = if b.count > 0 {
            ((b.low_sq + 0.35 * b.mid_sq) / b.count as f64).sqrt()
        } else {
            0.0
        };
        onset.push((e - prev).max(0.0));
        prev = e;
    }

    let mut best_lag = 0usize;
    let mut best_score = 0.0f64;
    let mut bpm = 78.0f64;
    while bpm <= 165.0 {
        let lag_f = (60.0 * chunk_hz) / bpm;
        let lag = lag_f.round() as usize;
        if lag > 4 && lag < onset.len() / 2 {
            let mut sum = 0.0f64;
            let count = onset.len() - lag;
            for i in 0..count {
                sum += onset[i] * onset[i + lag];
            }
            let exact_bpm = (60.0 * chunk_hz) / lag as f64;
            // Slight perceptual prior favoring DJ 110..145 BPM over half/double tempo ambiguity
            let prior = if (105.0..=148.0).contains(&exact_bpm) { 1.06 } else { 1.0 };
            let score = (sum / count as f64) * prior;
            if score > best_score {
                best_score = score;
                best_lag = lag;
            }
        }
        bpm += 0.5;
    }

    if best_lag > 0 && best_score > 1e-6 {
        let best_bpm = (60.0 * chunk_hz) / best_lag as f64;
        Some((best_bpm * 10.0).round() / 10.0)
    } else {
        None
    }
}

fn finalize_buckets(buckets: &[BandBucket]) -> WaveformData {
    let n = buckets.len();
    let raw_peaks: Vec<f32> = buckets.iter().map(|b| b.peak).collect();
    let raw_rms: Vec<f32> = buckets
        .iter()
        .map(|b| {
            if b.count > 0 {
                (b.sum_sq / b.count as f64).sqrt() as f32
            } else {
                0.0
            }
        })
        .collect();

    // Use 99.5th-percentile peak normalization so single digital overs don't flatten the waveform
    let mut sorted_p = raw_peaks.clone();
    sorted_p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let ref_peak = sorted_p[(n.saturating_sub(1) * 995) / 1000].max(0.05);

    let mut sorted_r = raw_rms.clone();
    sorted_r.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let ref_rms = sorted_r[(n.saturating_sub(1) * 98) / 100].max(0.02);

    // Per-band 92nd-percentile references so kicks, vocals, and hi-hats keep vivid RGB separation
    let mut raw_low = Vec::with_capacity(n);
    let mut raw_mid = Vec::with_capacity(n);
    let mut raw_high = Vec::with_capacity(n);
    for b in buckets {
        if b.count > 0 {
            let c = b.count as f64;
            raw_low.push((b.low_sq / c).sqrt() as f32);
            raw_mid.push((b.mid_sq / c).sqrt() as f32);
            raw_high.push((b.high_sq / c).sqrt() as f32);
        } else {
            raw_low.push(0.0);
            raw_mid.push(0.0);
            raw_high.push(0.0);
        }
    }
    let percentile_92 = |vals: &[f32]| -> f32 {
        let mut s = vals.to_vec();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        s[(n.saturating_sub(1) * 92) / 100].max(0.015)
    };
    let ref_low = percentile_92(&raw_low);
    let ref_mid = percentile_92(&raw_mid);
    let ref_high = percentile_92(&raw_high);

    let mut peaks = Vec::with_capacity(n);
    let mut rms = Vec::with_capacity(n);
    let mut low = Vec::with_capacity(n);
    let mut mid = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);

    for (i, b) in buckets.iter().enumerate() {
        let p_raw = (raw_peaks[i] / ref_peak).clamp(0.02, 1.0);
        let r_raw = (raw_rms[i] / ref_rms).powf(0.88).clamp(0.015, p_raw);
        peaks.push((p_raw * 1000.0).round() / 1000.0);
        rms.push((r_raw * 1000.0).round() / 1000.0);

        if b.count > 0 {
            let l_e = (raw_low[i] / ref_low).powf(1.25);
            let m_e = (raw_mid[i] / ref_mid).powf(1.25);
            let h_e = (raw_high[i] / ref_high).powf(1.25);
            let max_e = l_e.max(m_e).max(h_e).max(1e-5);
            low.push(((l_e / max_e) * 255.0).round().clamp(0.0, 255.0) as u8);
            mid.push(((m_e / max_e) * 255.0).round().clamp(0.0, 255.0) as u8);
            high.push(((h_e / max_e) * 255.0).round().clamp(0.0, 255.0) as u8);
        } else {
            low.push(180);
            mid.push(180);
            high.push(140);
        }
    }

    WaveformData {
        peaks,
        rms,
        low,
        mid,
        high,
        detected_bpm: None,
        duration_sec_exact: None,
    }
}

fn fallback_waveform_data(path: &Path, target_bins: usize) -> WaveformData {
    let peaks = fallback_waveform_peaks(path, target_bins);
    let rms: Vec<f32> = peaks.iter().map(|p| (p * 0.65).clamp(0.03, 1.0)).collect();
    let low = vec![200u8; peaks.len()];
    let mid = vec![160u8; peaks.len()];
    let high = vec![110u8; peaks.len()];
    WaveformData {
        peaks,
        rms,
        low,
        mid,
        high,
        detected_bpm: None,
        duration_sec_exact: None,
    }
}

/// Computes a fast normalized `[0.03..=1.0]` amplitude envelope (`bins` samples)
/// for visual waveform scrubbing in the Deck Preview.
pub fn compute_waveform_peaks(path: &Path, bins: usize) -> Vec<f32> {
    compute_waveform_data(path, bins).peaks
}

fn fallback_waveform_peaks(path: &Path, target_bins: usize) -> Vec<f32> {
    let Ok(mut file) = fs::File::open(path) else {
        return vec![0.25; target_bins];
    };
    let Ok(meta) = file.metadata() else {
        return vec![0.25; target_bins];
    };
    let len = meta.len();
    if len < 128 {
        return vec![0.25; target_bins];
    }

    use std::io::{Read, Seek, SeekFrom};
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mut header = [0u8; 44];
    let is_pcm_wav = if ext == "wav" && file.read_exact(&mut header).is_ok() {
        &header[0..4] == b"RIFF" && &header[8..12] == b"WAVE"
    } else {
        false
    };

    if !is_pcm_wav {
        // Fallback neutral contour if decoder cannot open a corrupt/unsupported stream
        return vec![0.28; target_bins];
    }

    let start_off = 44u64;
    let usable = len.saturating_sub(start_off);
    if usable < target_bins as u64 {
        return vec![0.25; target_bins];
    }

    let step = usable / target_bins as u64;
    let mut buf = vec![0u8; 1024];
    let mut peaks = Vec::with_capacity(target_bins);

    for i in 0..target_bins {
        let pos = start_off + (i as u64 * step);
        if file.seek(SeekFrom::Start(pos)).is_err() {
            peaks.push(0.2);
            continue;
        }
        let n = file.read(&mut buf).unwrap_or(0);
        if n < 4 {
            peaks.push(0.15);
            continue;
        }
        let mut max_amp = 0.0f32;
        for c in buf[..n].chunks_exact(2) {
            let s = (i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).abs();
            if s > max_amp {
                max_amp = s;
            }
        }
        peaks.push(max_amp);
    }

    let max_val = peaks.iter().copied().fold(0.001f32, f32::max);
    peaks
        .into_iter()
        .map(|p| (p / max_val).clamp(0.05, 1.0))
        .collect()
}

/// Writes basic Artist/Title metadata tags directly into the audio file via `lofty`.
pub fn write_basic_audio_tags(
    path: &Path,
    artist: Option<&str>,
    title: Option<&str>,
) -> Result<(), String> {
    write_preserved_dj_tags(path, &ExtendedAudioTags {
        artist: artist.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        title: title.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        ..Default::default()
    })
}

/// Writes preserved DJ metadata tags (Artist, Title, Album, Genre, BPM, Key, Year, Comment) via `lofty`.
pub fn write_preserved_dj_tags(path: &Path, tags: &ExtendedAudioTags) -> Result<(), String> {
    let mut tagged_file = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| format!("No se pudo abrir '{}': {}", path.display(), e))?;

    let desired_type = if matches!(tagged_file.file_type(), lofty::file::FileType::Wav | lofty::file::FileType::Aiff) {
        lofty::tag::TagType::Id3v2
    } else {
        tagged_file.primary_tag_type()
    };
    if tagged_file.tag(desired_type).is_none() {
        tagged_file.insert_tag(lofty::tag::Tag::new(desired_type));
    }

    let tag = if tagged_file.tag(desired_type).is_some() {
        tagged_file.tag_mut(desired_type)
    } else {
        tagged_file.first_tag_mut()
    }
    .ok_or_else(|| "El contenedor no soporta edición de etiquetas".to_string())?;

    if let Some(a) = tags.artist.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.set_artist(a.to_string());
    }
    if let Some(t) = tags.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.set_title(t.to_string());
    }
    if let Some(al) = tags.album.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.set_album(al.to_string());
    }
    if let Some(g) = tags.genre.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.set_genre(g.to_string());
    }
    if let Some(c) = tags.comment.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.set_comment(c.to_string());
    }
    if tags.year > 0 {
        tag.set_year(tags.year as u32);
    }
    if let Some(bpm) = tags.bpm.filter(|b| *b > 20.0 && *b < 300.0) {
        tag.insert_text(ItemKey::Bpm, format!("{bpm:.2}"));
        tag.insert_text(ItemKey::IntegerBpm, format!("{}", bpm.round() as u32));
    }
    if let Some(k) = tags.musical_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        tag.insert_text(ItemKey::InitialKey, k.to_string());
    }

    tagged_file
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("No se pudo guardar tags en '{}': {}", path.display(), e))
}
