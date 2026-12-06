//! Native DSP acoustic quality analyzer (`symphonia` + `rustfft`).
//! Evaluates real effective spectral bandwidth (detecting fake lossless / transcoded files
//! with brick-wall low-pass cutoffs around 16–18.5 kHz), digital hard clipping, peak level,
//! and dynamic crest factor without relying on external Python/ML runtimes.

use crate::matching::DuplicateGroup;
use rayon::prelude::*;
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

const FFT_SIZE: usize = 4096;
const FFT_HOP: usize = 2048;
const WINDOW_DURATION_SECS: f64 = 3.0;
const SAMPLE_POSITIONS: [f64; 4] = [0.20, 0.40, 0.60, 0.78];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AcousticVerdict {
    /// Clean full-range signal consistent with its claimed container/bitrate.
    VerifiedClean,
    /// Significant consecutive digital sample clipping detected.
    MinorClipping,
    /// Lossless container whose high-frequency shelf stops around 17.5–18.8 kHz (~192 kbps origin).
    TranscodedLossless,
    /// Lossless container with a brick-wall cutoff <= 16.8 kHz (~128 kbps / web rip origin).
    FakeLossless,
    /// Claimed high-bitrate lossy (>= 300 kbps) whose spectrum is capped <= 16.8 kHz.
    FakeHighBitrate,
    /// Near-silent, corrupted, or severely distorted audio.
    LowDynamicOrCorrupt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticQualityReport {
    pub verdict: AcousticVerdict,
    /// Overall acoustic confidence score from 0 to 100.
    pub acoustic_score: u8,
    /// Estimated effective frequency ceiling in Hz.
    pub cutoff_hz: u32,
    /// True/sample peak in dBFS.
    pub peak_db: f32,
    /// Root-mean-square average level in dBFS.
    #[serde(default)]
    pub rms_db: f32,
    /// Dynamic range proxy (`20 * log10(peak / rms)` in dB).
    pub dynamic_crest_db: f32,
    /// Consecutive clipped sample events per 1,000,000 samples.
    pub clipped_per_million: f32,
    /// Compact summary badge string for tables/logs.
    pub summary: String,
    /// Non-empty human-readable warning when an acoustic defect is found.
    pub warning: Option<String>,
}

impl AcousticQualityReport {
    /// Quality score adjustment added to `AudioMetadata::quality_score()`.
    pub fn score_adjustment(&self) -> i64 {
        let penalty: i64 = match self.verdict {
            AcousticVerdict::VerifiedClean => 0,
            AcousticVerdict::MinorClipping => -650,
            AcousticVerdict::TranscodedLossless => -3200,
            AcousticVerdict::FakeLossless => -4800,
            AcousticVerdict::FakeHighBitrate => -2400,
            AcousticVerdict::LowDynamicOrCorrupt => -3800,
        };
        let tie_bonus = (self.acoustic_score as i64) / 5;
        penalty + tie_bonus
    }
}

struct DecodedWindows {
    sample_rate: u32,
    mono_samples: Vec<f32>,
    total_channel_samples: u64,
    clipped_events: u64,
    peak_abs: f32,
    sum_sq: f64,
}

fn decode_representative_windows(path: &Path, duration_hint_secs: f64) -> Option<DecodedWindows> {
    decode_representative_windows_with(path, duration_hint_secs, &SAMPLE_POSITIONS, WINDOW_DURATION_SECS)
}

fn decode_representative_windows_with(
    path: &Path,
    duration_hint_secs: f64,
    positions: &[f64],
    window_duration_secs: f64,
) -> Option<DecodedWindows> {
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
    let sr = audio_params.sample_rate.unwrap_or(44100).max(8000);
    let est_duration = if duration_hint_secs > 1.0 {
        duration_hint_secs
    } else if let Some(n_frames) = track.num_frames {
        (n_frames as f64) / (sr as f64)
    } else {
        0.0
    };

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .ok()?;

    let mut out = DecodedWindows {
        sample_rate: sr,
        mono_samples: Vec::with_capacity((sr as usize) * 12),
        total_channel_samples: 0,
        clipped_events: 0,
        peak_abs: 0.0,
        sum_sq: 0.0,
    };

    let frames_per_window = ((sr as f64) * window_duration_secs).round() as usize;
    let mut sample_buf: Vec<f32> = Vec::new();

    // Seek targets when duration >= 18s; otherwise sequentially read up to ~12s from start.
    let seek_targets_sec: Vec<f64> = if est_duration >= 18.0 {
        positions
            .iter()
            .map(|r| (est_duration * r).max(1.0).min(est_duration - (window_duration_secs + 0.5)))
            .collect()
    } else {
        vec![0.0]
    };

    let mut did_multi_seek = false;
    if seek_targets_sec.len() > 1 {
        let mut seek_ok_count = 0usize;
        for &target_s in &seek_targets_sec {
            let Some(seek_time) = Time::try_from_secs_f64(target_s) else {
                break;
            };
            if format
                .seek(
                    SeekMode::Coarse,
                    SeekTo::Time {
                        time: seek_time,
                        track_id: Some(track_id),
                    },
                )
                .is_err()
            {
                break;
            }
            decoder.reset();
            seek_ok_count += 1;
            decode_window_frames(
                &mut *format,
                &mut *decoder,
                track_id,
                frames_per_window,
                &mut sample_buf,
                &mut out,
            );
        }
        if seek_ok_count > 0 && !out.mono_samples.is_empty() {
            did_multi_seek = true;
        }
    }

    if !did_multi_seek {
        let max_seq_frames = ((sr as f64) * 12.0).round() as usize;
        decode_window_frames(
            &mut *format,
            &mut *decoder,
            track_id,
            max_seq_frames,
            &mut sample_buf,
            &mut out,
        );
    }

    if out.mono_samples.len() < FFT_SIZE {
        return None;
    }
    Some(out)
}

fn decode_window_frames(
    format: &mut dyn symphonia::core::formats::FormatReader,
    decoder: &mut dyn symphonia::core::codecs::audio::AudioDecoder,
    track_id: u32,
    max_frames: usize,
    sample_buf: &mut Vec<f32>,
    out: &mut DecodedWindows,
) {
    let mut captured_frames = 0usize;
    let mut run_clipped: Vec<u16> = Vec::new();

    while captured_frames < max_frames {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) | Err(_) => break,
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
        if run_clipped.len() != ch {
            run_clipped.resize(ch, 0);
        }
        sample_buf.clear();
        decoded.copy_to_vec_interleaved(sample_buf);

        for frame in sample_buf.chunks_exact(ch) {
            let mut mono = 0.0f32;
            for (ci, &s) in frame.iter().enumerate() {
                let a = s.abs();
                if a > out.peak_abs {
                    out.peak_abs = a;
                }
                if a >= 0.999 {
                    run_clipped[ci] = run_clipped[ci].saturating_add(1);
                    if run_clipped[ci] == 3 {
                        out.clipped_events += 1;
                    }
                } else {
                    run_clipped[ci] = 0;
                }
                mono += s;
            }
            mono /= ch as f32;
            out.sum_sq += (mono as f64) * (mono as f64);
            out.mono_samples.push(mono);
            out.total_channel_samples += ch as u64;
            captured_frames += 1;
            if captured_frames >= max_frames {
                break;
            }
        }
    }
}

fn avg_band_db(avg_pow: &[f64], bin_hz: f64, f_lo: f64, f_hi: f64) -> Option<f32> {
    let b0 = ((f_lo / bin_hz).ceil() as usize).max(1);
    let b1 = ((f_hi / bin_hz).floor() as usize).min(avg_pow.len().saturating_sub(1));
    if b1 <= b0 {
        return None;
    }
    let slice = &avg_pow[b0..=b1];
    let mean = slice.iter().sum::<f64>() / (slice.len() as f64);
    Some((10.0 * (mean + 1e-18).log10()) as f32)
}

/// Evaluates the acoustic quality of an audio file using native DSP (`symphonia` + `rustfft`).
pub fn analyze_acoustic_quality(
    path: &Path,
    is_lossless: bool,
    bitrate_kbps: u32,
    duration_hint_secs: f64,
) -> Option<AcousticQualityReport> {
    let decoded = decode_representative_windows(path, duration_hint_secs)?;
    analyze_pcm_buffer(
        &decoded.mono_samples,
        decoded.sample_rate,
        decoded.total_channel_samples,
        decoded.clipped_events,
        decoded.peak_abs,
        decoded.sum_sq,
        is_lossless,
        bitrate_kbps,
    )
}

/// Fast 2-window FFT acoustic analysis for large bulk USB audits (`2 x 1.5s` windows).
pub fn analyze_acoustic_quality_fast(
    path: &Path,
    is_lossless: bool,
    bitrate_kbps: u32,
    duration_hint_secs: f64,
) -> Option<AcousticQualityReport> {
    let decoded = decode_representative_windows_with(path, duration_hint_secs, &[0.35, 0.65], 1.5)?;
    analyze_pcm_buffer(
        &decoded.mono_samples,
        decoded.sample_rate,
        decoded.total_channel_samples,
        decoded.clipped_events,
        decoded.peak_abs,
        decoded.sum_sq,
        is_lossless,
        bitrate_kbps,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn analyze_pcm_buffer(
    mono_samples: &[f32],
    sample_rate: u32,
    total_channel_samples: u64,
    clipped_events: u64,
    peak_abs: f32,
    sum_sq: f64,
    is_lossless: bool,
    bitrate_kbps: u32,
) -> Option<AcousticQualityReport> {
    if mono_samples.len() < FFT_SIZE || sample_rate < 16_000 {
        return None;
    }

    let rms = (sum_sq / (mono_samples.len().max(1) as f64)).sqrt() as f32;
    let peak_db = if peak_abs > 1e-9 {
        20.0 * peak_abs.log10()
    } else {
        -96.0
    };
    let rms_db = if rms > 1e-9 {
        (20.0 * rms.log10()).max(-96.0)
    } else {
        -96.0
    };
    let dynamic_crest_db = if peak_abs > 1e-6 && rms > 1e-6 {
        (20.0 * (peak_abs / rms).log10()).clamp(0.0, 48.0)
    } else {
        0.0
    };
    let clipped_per_million = if total_channel_samples > 0 {
        (clipped_events as f64 * 1_000_000.0 / total_channel_samples as f64) as f32
    } else {
        0.0
    };

    // Detect completely silent / dead tracks quickly
    if peak_abs < 1e-4 || rms < 1e-5 {
        return Some(AcousticQualityReport {
            verdict: AcousticVerdict::LowDynamicOrCorrupt,
            acoustic_score: 5,
            cutoff_hz: 0,
            peak_db,
            rms_db,
            dynamic_crest_db: 0.0,
            clipped_per_million,
            summary: "Audio casi mudo o corrupto".into(),
            warning: Some("⚠️ Archivo sin señal audible o corrupto".into()),
        });
    }

    // Build Hann window and FFT plan
    let hann: Vec<f32> = (0..FFT_SIZE)
        .map(|i| {
            let phase = std::f32::consts::TAU * (i as f32) / (FFT_SIZE as f32);
            0.5 * (1.0 - phase.cos())
        })
        .collect();
    let hann_norm: f64 = hann.iter().map(|&w| (w as f64) * (w as f64)).sum::<f64>().max(1.0);

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let half_bins = FFT_SIZE / 2 + 1;
    let mut accum_pow = vec![0.0f64; half_bins];
    let mut active_frames = 0usize;
    let mut buf = vec![Complex::new(0.0f32, 0.0f32); FFT_SIZE];

    let mut pos = 0usize;
    while pos + FFT_SIZE <= mono_samples.len() {
        let win_slice = &mono_samples[pos..pos + FFT_SIZE];
        let win_rms = (win_slice.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>()
            / FFT_SIZE as f64)
            .sqrt();
        // Skip silent gaps/breakdowns so noise floor doesn't drag down spectral energy
        if win_rms >= 0.004 {
            for i in 0..FFT_SIZE {
                buf[i] = Complex::new(win_slice[i] * hann[i], 0.0);
            }
            fft.process(&mut buf);
            for k in 0..half_bins {
                let re = buf[k].re as f64;
                let im = buf[k].im as f64;
                accum_pow[k] += (re * re + im * im) / hann_norm;
            }
            active_frames += 1;
        }
        pos += FFT_HOP;
    }

    if active_frames == 0 {
        return Some(AcousticQualityReport {
            verdict: AcousticVerdict::LowDynamicOrCorrupt,
            acoustic_score: 12,
            cutoff_hz: 0,
            peak_db,
            rms_db,
            dynamic_crest_db,
            clipped_per_million,
            summary: "Audio sin tramos musicales activos".into(),
            warning: Some("⚠️ Archivo sin señal musical activa".into()),
        });
    }

    for v in &mut accum_pow {
        *v /= active_frames as f64;
    }

    let bin_hz = sample_rate as f64 / FFT_SIZE as f64;
    let nyquist = (sample_rate as f64) * 0.5;
    let ref_mid_db = avg_band_db(&accum_pow, bin_hz, 4000.0, 10000.0).unwrap_or(-60.0);
    let band_10_14k = avg_band_db(&accum_pow, bin_hz, 10000.0, 14000.0).unwrap_or(-90.0);
    let band_16_18k = avg_band_db(&accum_pow, bin_hz, 16200.0, 18000.0).unwrap_or(-110.0);
    let band_18_20k = avg_band_db(&accum_pow, bin_hz, 18500.0, 20000.0).unwrap_or(-110.0);

    // Scan 500 Hz slices from 10 kHz up to min(nyquist - 500, 22_000) to locate effective cutoff.
    let max_scan_hz = (nyquist - 400.0).min(22_000.0);
    let active_threshold_db = (ref_mid_db - 34.0).max(-82.0);
    let mut cutoff_hz = 10_000u32;
    let mut f = 10_500.0f64;
    while f <= max_scan_hz {
        if let Some(bdb) = avg_band_db(&accum_pow, bin_hz, f - 500.0, f) {
            if bdb >= active_threshold_db {
                cutoff_hz = f.round() as u32;
            }
        }
        f += 500.0;
    }

    // Only classify low-pass transcodes when upper-mids (10–14 kHz) actually carry musical content,
    // so dark ambient/sub-only tracks without hi-hats aren't falsely flagged.
    let has_upper_mid_energy = band_10_14k >= -62.0 && (ref_mid_db - band_10_14k) < 22.0;
    let drop_at_16k = band_10_14k - band_16_18k;
    let drop_at_18k = band_10_14k - band_18_20k;

    let severe_clipping = clipped_per_million >= 250.0;

    let (verdict, warning) = if is_lossless && has_upper_mid_energy && cutoff_hz <= 16_800 && drop_at_16k >= 20.0 {
        (
            AcousticVerdict::FakeLossless,
            Some(format!(
                "⚠️ Posible falso lossless: corte brusco en {:.1} kHz (origen tipo 128k)",
                cutoff_hz as f32 / 1000.0
            )),
        )
    } else if is_lossless && has_upper_mid_energy && cutoff_hz <= 18_800 && drop_at_18k >= 22.0 {
        (
            AcousticVerdict::TranscodedLossless,
            Some(format!(
                "⚠️ Posible transcode lossless: espectro cortado en {:.1} kHz (origen tipo 192k)",
                cutoff_hz as f32 / 1000.0
            )),
        )
    } else if !is_lossless && bitrate_kbps >= 300 && has_upper_mid_energy && cutoff_hz <= 16_800 && drop_at_16k >= 22.0 {
        (
            AcousticVerdict::FakeHighBitrate,
            Some(format!(
                "⚠️ Posible falso 320k: espectro limitado a {:.1} kHz",
                cutoff_hz as f32 / 1000.0
            )),
        )
    } else if severe_clipping {
        (
            AcousticVerdict::MinorClipping,
            Some(format!(
                "⚠️ Clipping digital detectado ({:.0} eventos/M muestras)",
                clipped_per_million
            )),
        )
    } else {
        (AcousticVerdict::VerifiedClean, None)
    };

    // Compute 0..100 acoustic quality score
    let mut score: f32 = match verdict {
        AcousticVerdict::VerifiedClean => {
            let bw_bonus = ((cutoff_hz.saturating_sub(16_000)) as f32 / 4500.0).clamp(0.0, 1.0) * 18.0;
            let dyn_bonus = (dynamic_crest_db / 14.0).clamp(0.0, 1.0) * 10.0;
            72.0 + bw_bonus + dyn_bonus
        }
        AcousticVerdict::MinorClipping => (72.0 - (clipped_per_million / 100.0).min(24.0)).max(45.0),
        AcousticVerdict::TranscodedLossless => 52.0,
        AcousticVerdict::FakeHighBitrate => 42.0,
        AcousticVerdict::FakeLossless => 34.0,
        AcousticVerdict::LowDynamicOrCorrupt => 10.0,
    };
    if matches!(verdict, AcousticVerdict::VerifiedClean) && clipped_per_million > 25.0 {
        score -= (clipped_per_million / 40.0).min(8.0);
    }
    let acoustic_score = score.round().clamp(1.0, 100.0) as u8;

    let summary = if clipped_per_million >= 10.0 {
        format!(
            "{:.1} kHz · Crest {:.1} dB · {:.0} clip/M",
            cutoff_hz as f32 / 1000.0,
            dynamic_crest_db,
            clipped_per_million
        )
    } else {
        format!(
            "{:.1} kHz · Crest {:.1} dB · Sin clip",
            cutoff_hz as f32 / 1000.0,
            dynamic_crest_db
        )
    };

    Some(AcousticQualityReport {
        verdict,
        acoustic_score,
        cutoff_hz,
        peak_db,
        rms_db,
        dynamic_crest_db,
        clipped_per_million,
        summary,
        warning,
    })
}

/// Runs native DSP acoustic analysis in parallel ONLY on duplicate candidate groups
/// (avoids decoding non-duplicate tracks in huge libraries).
pub fn analyze_duplicate_groups_acoustics<F>(groups: &mut [DuplicateGroup], mut on_progress: F)
where
    F: FnMut(usize, usize, &str),
{
    let mut unique_paths: Vec<(PathBuf, bool, u32, f64)> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    for g in groups.iter() {
        if g.tracks.len() < 2 {
            continue;
        }
        for tr in &g.tracks {
            if tr.acoustic.is_none() && tr.path.is_file() && seen.insert(tr.path.clone()) {
                unique_paths.push((
                    tr.path.clone(),
                    tr.is_lossless,
                    tr.bitrate_kbps,
                    tr.duration_seconds,
                ));
            }
        }
    }

    let total = unique_paths.len();
    if total == 0 {
        return;
    }

    on_progress(0, total, "Iniciando análisis inteligente de calidad real con IA...");

    let mut analyzed_map: HashMap<PathBuf, AcousticQualityReport> = HashMap::with_capacity(total);
    let mut done = 0usize;

    for chunk in unique_paths.chunks(16) {
        let batch_res: Vec<(PathBuf, Option<AcousticQualityReport>)> = chunk
            .par_iter()
            .map(|(p, is_lossless, bitrate, dur)| {
                (p.clone(), analyze_acoustic_quality(p, *is_lossless, *bitrate, *dur))
            })
            .collect();

        for (p, report_opt) in batch_res {
            done += 1;
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Some(report) = report_opt {
                analyzed_map.insert(p, report);
            }
            on_progress(done, total, &name);
        }
    }

    for g in groups.iter_mut() {
        for tr in &mut g.tracks {
            if tr.acoustic.is_none() {
                if let Some(rep) = analyzed_map.get(&tr.path) {
                    tr.acoustic = Some(rep.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn make_broadband_pcm(sample_rate: u32, secs: f32, max_freq_hz: f32, gain: f32) -> Vec<f32> {
        let len = (sample_rate as f32 * secs) as usize;
        let mut out = vec![0.0f32; len];
        // Dense harmonic comb from 110 Hz up to max_freq_hz + slight transient crest modulation
        let mut freq = 110.0f32;
        let mut idx = 0usize;
        while freq <= max_freq_hz {
            let amp = 0.045 * (1.0 - 0.35 * (freq / 22_000.0));
            let phase_off = (idx as f32) * 0.73;
            for (n, sample) in out.iter_mut().enumerate() {
                let t = n as f32 / sample_rate as f32;
                let env = 0.75 + 0.25 * (TAU * 2.0 * t).sin();
                *sample += amp * env * (TAU * freq * t + phase_off).sin();
            }
            freq += 380.0;
            idx += 1;
        }
        let max_s = out.iter().map(|s| s.abs()).fold(0.001f32, f32::max);
        for s in &mut out {
            *s = (*s / max_s) * gain;
        }
        out
    }

    #[test]
    fn test_acoustic_detects_clean_full_bandwidth_lossless() {
        let sr = 44_100;
        let pcm = make_broadband_pcm(sr, 2.5, 20_800.0, 0.85);
        let peak_abs = pcm.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        let sum_sq: f64 = pcm.iter().map(|&s| (s as f64) * (s as f64)).sum();

        let report = analyze_pcm_buffer(
            &pcm,
            sr,
            pcm.len() as u64,
            0,
            peak_abs,
            sum_sq,
            true,
            1411,
        )
        .expect("should analyze clean signal");

        assert_eq!(report.verdict, AcousticVerdict::VerifiedClean);
        assert!(report.cutoff_hz >= 19_500, "cutoff was {}", report.cutoff_hz);
        assert!(report.acoustic_score >= 80);
        assert!(report.warning.is_none());
    }

    #[test]
    fn test_acoustic_flags_fake_lossless_capped_at_16k() {
        let sr = 44_100;
        let pcm = make_broadband_pcm(sr, 2.5, 15_800.0, 0.85);
        let peak_abs = pcm.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        let sum_sq: f64 = pcm.iter().map(|&s| (s as f64) * (s as f64)).sum();

        let report = analyze_pcm_buffer(
            &pcm,
            sr,
            pcm.len() as u64,
            0,
            peak_abs,
            sum_sq,
            true,
            1411,
        )
        .expect("should analyze low-passed signal");

        assert_eq!(report.verdict, AcousticVerdict::FakeLossless);
        assert!(report.cutoff_hz <= 16_800, "cutoff was {}", report.cutoff_hz);
        assert!(report.score_adjustment() <= -4000);
        assert!(report.warning.is_some());
    }

    #[test]
    fn test_acoustic_flags_severe_digital_clipping() {
        let sr = 44_100;
        let mut pcm = make_broadband_pcm(sr, 2.5, 20_500.0, 3.8);
        // Superimpose heavy low-end transient clipped cleanly across consecutive samples
        for (i, s) in pcm.iter_mut().enumerate() {
            let t = i as f32 / sr as f32;
            *s += 0.9 * (TAU * 55.0 * t).sin();
        }
        let mut clipped_events = 0u64;
        let mut run = 0u16;
        for s in &mut pcm {
            *s = s.clamp(-1.0, 1.0);
            if s.abs() >= 0.999 {
                run += 1;
                if run == 3 {
                    clipped_events += 1;
                }
            } else {
                run = 0;
            }
        }
        let peak_abs = 1.0;
        let sum_sq: f64 = pcm.iter().map(|&s| (s as f64) * (s as f64)).sum();

        let report = analyze_pcm_buffer(
            &pcm,
            sr,
            pcm.len() as u64,
            clipped_events,
            peak_abs,
            sum_sq,
            false,
            320,
        )
        .expect("should analyze clipped signal");

        assert_eq!(report.verdict, AcousticVerdict::MinorClipping);
        assert!(report.clipped_per_million >= 250.0);
        assert!(report.score_adjustment() < 0);
    }

    #[test]
    fn test_acoustic_real_wav_file_decoding_pipeline() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_acoustic_wav_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("fake_lossless_test.wav");

        let sr = 44_100u32;
        let pcm = make_broadband_pcm(sr, 2.0, 15_800.0, 0.85);
        let data_bytes = (pcm.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for s in pcm {
            let sample_i16 = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            wav.extend_from_slice(&sample_i16.to_le_bytes());
        }
        fs::write(&wav_path, &wav).unwrap();

        let report = analyze_acoustic_quality(&wav_path, true, 705, 2.0)
            .expect("should decode wav via symphonia and detect cutoff");
        assert_eq!(report.verdict, AcousticVerdict::FakeLossless);
        assert!(report.cutoff_hz <= 16_800);

        let _ = fs::remove_dir_all(&dir);
    }
}
