//! Structural DSP / Local AI Auto-Hot-Cue generator (`symphonia` 3-band envelope).
//! Detects musical phrasing & transient transitions dynamically across the whole track
//! (Rekordbox-style A..H progression, up to 8 points adapted to each song's real structure),
//! snaps cue positions to kick/transient leading edges, and preserves existing manual DJ cues.

use crate::audio::{
    compute_waveform_data, preview_waveform_bins, read_extended_audio_tags,
    read_serato_metadata_from_audio, WaveformData,
};
use dj_libraries::types::{default_cue_color_hex, BeatGridMarker, StudioCuePoint};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const COLOR_ENTRY: &str = "#0c8599";
const COLOR_DROP: &str = "#e8590c";
const COLOR_REENTRY: &str = "#c92a2a";
const COLOR_BREAK: &str = "#6741d9";
const COLOR_OUTRO: &str = "#2b8a3e";
const PAD_LETTERS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCueAnalysisResult {
    pub cues: Vec<StudioCuePoint>,
    pub generated_count: usize,
    pub detected_bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat_grid: Vec<BeatGridMarker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_grid_source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BatchAutoCueInput {
    pub track_id: String,
    pub title: String,
    pub abs_path: Option<PathBuf>,
    pub duration_sec: u32,
    pub bpm: f64,
    pub existing_cues: Vec<StudioCuePoint>,
    pub beat_grid: Vec<BeatGridMarker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackAutoCuesResult {
    pub track_id: String,
    pub cues: Vec<StudioCuePoint>,
    pub generated_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat_grid: Vec<BeatGridMarker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_grid_source: Option<String>,
}

/// Input track descriptor for parallel BeatGrid pre-analysis (without generating cues).
#[derive(Debug, Clone)]
pub struct PreanalyzeGridInput {
    pub track_id: String,
    pub title: String,
    pub abs_path: Option<PathBuf>,
    pub duration_sec: u32,
    pub bpm: f64,
    pub beat_grid: Vec<BeatGridMarker>,
}

/// Output of BeatGrid pre-analysis for one track (`detected_bpm`, `beat_grid`, and source `"dj"`/`"ia"`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreanalyzeGridResult {
    pub track_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat_grid: Vec<BeatGridMarker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_grid_source: Option<String>,
}

/// Formats a pad letter (`A`..`H`) with the user-configured suffix (default `"IA"`).
pub fn format_auto_cue_label(letter: &str, suffix: Option<&str>) -> String {
    let resolved = suffix.unwrap_or("IA").trim();
    if resolved.is_empty() {
        letter.to_string()
    } else {
        format!("{letter} {resolved}")
    }
}

/// Returns true if a cue label matches Dedupp's structural AI nomenclature under default suffix.
pub fn is_ai_cue_name(name: &str) -> bool {
    is_ai_cue_name_for_suffix(name, None)
}

/// Checks whether a cue label was generated with structural AI under `custom_suffix`
/// (supports Rekordbox letters `A`..`H`, earlier `I`/`D1`/`B1`/`D2`/`O`, and `IA · ...`).
pub fn is_ai_cue_name_for_suffix(name: &str, custom_suffix: Option<&str>) -> bool {
    if dj_libraries::types::is_energy_cue_name(name) {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    if lower.starts_with("ia ·")
        || lower.starts_with("ia·")
        || lower.starts_with("ia:")
        || lower.starts_with("ai ·")
        || lower.starts_with("ai:")
    {
        return true;
    }

    const ALL_CODES: [&str; 13] = [
        "a", "b", "c", "d", "e", "f", "g", "h",
        "i", "d1", "b1", "d2", "o",
    ];
    let suffix_lower = custom_suffix.unwrap_or("IA").trim().to_ascii_lowercase();
    if suffix_lower.is_empty() {
        return ALL_CODES.iter().any(|c| lower == *c);
    }
    ALL_CODES
        .iter()
        .any(|c| lower == format!("{c} {suffix_lower}") || lower == format!("{c} ia"))
}

#[derive(Clone, Copy)]
enum TransitionKind {
    Entry,
    Drop,
    ReentryDrop,
    Breakdown,
    Outro,
}

impl TransitionKind {
    fn color(self, slot: u8) -> &'static str {
        match self {
            Self::Entry => COLOR_ENTRY,
            Self::Drop => COLOR_DROP,
            Self::ReentryDrop => COLOR_REENTRY,
            Self::Breakdown => COLOR_BREAK,
            Self::Outro => COLOR_OUTRO,
        }
        // Keep `default_cue_color_hex` imported for fallback clarity
        .chars()
        .as_str()
        .split('\0')
        .next()
        .unwrap_or_else(|| default_cue_color_hex(slot))
    }
}

struct StructuralBoundary {
    position_sec: f64,
    kind: TransitionKind,
}

/// Analyzes an audio file locally:
/// 1) Computes exact PCM duration + 3-band envelope and BPM,
/// 2) Uses the user's saved DJ software BeatGrid when present (Rekordbox ANLZ/XML, Engine DJ, Serato),
///    or builds a global sub-bass BeatGrid locked to the track's kick phase (`Option A`),
/// 3) Evaluates phrase transitions strictly on BeatGrid beats (or continuous novelty
///    for arhythmic tracks),
/// 4) Refines each BeatGrid cue at 1-ms PCM sample attack-foot resolution.
pub fn generate_auto_cues_for_file(
    path: &Path,
    duration_sec_hint: Option<f64>,
    bpm_hint: Option<f64>,
    existing_cues: &[StudioCuePoint],
    replace_existing_ai_cues: bool,
    cue_suffix: Option<&str>,
) -> AutoCueAnalysisResult {
    generate_auto_cues_for_file_with_beatgrid(
        path,
        duration_sec_hint,
        bpm_hint,
        existing_cues,
        replace_existing_ai_cues,
        cue_suffix,
        None,
    )
}

/// Same as [`generate_auto_cues_for_file`], prioritizing an explicit DJ BeatGrid
/// (e.g. from Rekordbox `PQTZ`/`XML`, Engine DJ `beatData`, or Serato `Serato BeatGrid`).
pub fn generate_auto_cues_for_file_with_beatgrid(
    path: &Path,
    duration_sec_hint: Option<f64>,
    bpm_hint: Option<f64>,
    existing_cues: &[StudioCuePoint],
    replace_existing_ai_cues: bool,
    cue_suffix: Option<&str>,
    user_beat_grid: Option<&[BeatGridMarker]>,
) -> AutoCueAnalysisResult {
    let base_cues: Vec<StudioCuePoint> = existing_cues
        .iter()
        .filter(|c| {
            c.slot < 8
                && (!replace_existing_ai_cues || !is_ai_cue_name_for_suffix(&c.name, cue_suffix))
        })
        .cloned()
        .collect();

    if !path.is_file() {
        return AutoCueAnalysisResult {
            cues: base_cues,
            generated_count: 0,
            detected_bpm: None,
            beat_grid: Vec::new(),
            beat_grid_source: None,
        };
    }

    let fallback_dur = match duration_sec_hint {
        Some(d) if d > 1.0 => d,
        _ => read_extended_audio_tags(path, false).duration_sec as f64,
    };

    if fallback_dur < 6.0 {
        return AutoCueAnalysisResult {
            cues: base_cues,
            generated_count: 0,
            detected_bpm: None,
            beat_grid: Vec::new(),
            beat_grid_source: None,
        };
    }

    let id3_grid;
    let resolved_grid = match user_beat_grid {
        Some(g) if !g.is_empty() => Some(g),
        _ => {
            id3_grid = read_serato_metadata_from_audio(path).1;
            (!id3_grid.is_empty()).then_some(id3_grid.as_slice())
        }
    };

    let bins = preview_waveform_bins(fallback_dur.round().max(1.0) as u32);
    let wf = compute_waveform_data(path, bins);
    let dur_sec = wf.duration_sec_exact.unwrap_or(fallback_dur).max(1.0);
    let detected_bpm = wf.detected_bpm;
    let effective_bpm = bpm_hint
        .filter(|b| (55.0..=210.0).contains(b))
        .or_else(|| detected_bpm.filter(|b| (55.0..=210.0).contains(b)));

    let (mut boundaries, grid_lock, exported_grid) =
        analyze_waveform_boundaries(Some(path), &wf, dur_sec, effective_bpm, resolved_grid);
    if grid_lock == GridLockKind::None {
        refine_boundaries_with_pcm_transients(path, &mut boundaries, dur_sec, grid_lock);
    }

    let (merged, generated_count) =
        merge_boundaries_with_cues(base_cues, boundaries, dur_sec, cue_suffix);
    let beat_grid_source = match grid_lock {
        GridLockKind::DjSoftwareGrid => Some("dj".to_string()),
        GridLockKind::AcousticKickGrid => Some("ia".to_string()),
        GridLockKind::None => None,
    };
    AutoCueAnalysisResult {
        cues: merged,
        generated_count,
        detected_bpm,
        beat_grid: exported_grid,
        beat_grid_source,
    }
}

/// Runs structural AI Hot Cue detection in parallel across a playlist with cooperative cancellation.
pub fn generate_auto_cues_batch<F>(
    items: &[BatchAutoCueInput],
    skip_existing_manual: bool,
    cue_suffix: Option<&str>,
    cancel: Option<&AtomicBool>,
    on_progress: F,
) -> Result<Vec<TrackAutoCuesResult>, String>
where
    F: Fn(usize, usize, &str) + Sync + Send,
{
    let total = items.len();
    let done = AtomicUsize::new(0);

    let results: Vec<Option<TrackAutoCuesResult>> = items
        .par_iter()
        .map(|item| {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            let has_manual = item
                .existing_cues
                .iter()
                .any(|c| !is_ai_cue_name_for_suffix(&c.name, cue_suffix));
            let res = if skip_existing_manual && has_manual {
                TrackAutoCuesResult {
                    track_id: item.track_id.clone(),
                    cues: item.existing_cues.clone(),
                    generated_count: 0,
                    detected_bpm: None,
                    beat_grid: item.beat_grid.clone(),
                    beat_grid_source: (!item.beat_grid.is_empty()).then(|| "dj".to_string()),
                }
            } else if let Some(abs_path) = item.abs_path.as_deref() {
                let dur_hint = if item.duration_sec > 0 {
                    Some(item.duration_sec as f64)
                } else {
                    None
                };
                let analyzed = generate_auto_cues_for_file_with_beatgrid(
                    abs_path,
                    dur_hint,
                    if item.bpm > 0.0 { Some(item.bpm) } else { None },
                    &item.existing_cues,
                    true,
                    cue_suffix,
                    (!item.beat_grid.is_empty()).then_some(item.beat_grid.as_slice()),
                );
                TrackAutoCuesResult {
                    track_id: item.track_id.clone(),
                    cues: analyzed.cues,
                    generated_count: analyzed.generated_count,
                    detected_bpm: analyzed.detected_bpm,
                    beat_grid: analyzed.beat_grid,
                    beat_grid_source: analyzed.beat_grid_source,
                }
            } else {
                TrackAutoCuesResult {
                    track_id: item.track_id.clone(),
                    cues: item.existing_cues.clone(),
                    generated_count: 0,
                    detected_bpm: None,
                    beat_grid: item.beat_grid.clone(),
                    beat_grid_source: (!item.beat_grid.is_empty()).then(|| "dj".to_string()),
                }
            };

            let cur = done.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(cur, total, &item.title);
            Some(res)
        })
        .collect();

    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err("Operación cancelada por el usuario.".to_string());
    }

    Ok(results.into_iter().flatten().collect())
}

/// Pre-analyzes a single audio file's exact PCM BeatGrid and BPM (reusing any existing DJ BeatGrid).
pub fn preanalyze_track_beatgrid(
    path: &Path,
    dur_hint_sec: Option<f64>,
    bpm_hint: Option<f64>,
    user_beat_grid: Option<&[BeatGridMarker]>,
) -> (Option<f64>, Vec<BeatGridMarker>, Option<String>) {
    let need_tags = dur_hint_sec.is_none_or(|d| d <= 4.0)
        || bpm_hint.is_none_or(|b| b <= 0.0)
        || user_beat_grid.is_none_or(|g| g.is_empty());
    let tags = if need_tags {
        Some(read_extended_audio_tags(path, false))
    } else {
        None
    };

    let dur_sec = dur_hint_sec
        .filter(|&d| d > 4.0)
        .or_else(|| tags.as_ref().map(|t| t.duration_sec as f64))
        .unwrap_or(0.0);
    if dur_sec <= 6.0 {
        return (None, Vec::new(), None);
    }

    let eff_bpm = bpm_hint
        .filter(|&b| b > 0.0)
        .or_else(|| tags.as_ref().and_then(|t| t.bpm.filter(|&b| b > 0.0)));
    let eff_grid = user_beat_grid
        .filter(|g| !g.is_empty())
        .or_else(|| {
            tags.as_ref()
                .and_then(|t| (!t.beat_grid.is_empty()).then_some(t.beat_grid.as_slice()))
        });
    let (eff_bpm, wide_bpm_search) = if eff_bpm.is_some() || eff_grid.is_some() {
        (eff_bpm, false)
    } else {
        let wf = compute_waveform_data(path, preview_waveform_bins(dur_sec.round() as u32));
        (wf.detected_bpm.filter(|b| (55.0..=210.0).contains(b)), true)
    };

    let grid = eff_grid
        .and_then(|markers| build_grid_from_dj_markers(markers, dur_sec, eff_bpm))
        .or_else(|| build_exact_pcm_beatgrid_with_mode(path, dur_sec, eff_bpm, wide_bpm_search));

    let Some(ref g) = grid else {
        return (eff_bpm, Vec::new(), None);
    };
    let detected_bpm = Some((6000.0 / g.beat_sec).round() / 100.0);
    let exported = build_exported_beat_grid(g, eff_grid, &[]);
    let source = Some(if g.from_dj_grid { "dj" } else { "ia" }.to_string());
    (detected_bpm, exported, source)
}

/// Runs BeatGrid & BPM pre-analysis in parallel across a list of tracks without generating cues.
pub fn preanalyze_beatgrids_batch<F>(
    items: &[PreanalyzeGridInput],
    cancel: Option<&AtomicBool>,
    on_progress: F,
) -> Result<Vec<PreanalyzeGridResult>, String>
where
    F: Fn(usize, usize, &str) + Sync + Send,
{
    let total = items.len();
    let done = AtomicUsize::new(0);

    let results: Vec<Option<PreanalyzeGridResult>> = items
        .par_iter()
        .map(|item| {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            let res = if !item.beat_grid.is_empty() {
                PreanalyzeGridResult {
                    track_id: item.track_id.clone(),
                    detected_bpm: (item.bpm > 0.0).then_some(item.bpm),
                    beat_grid: item.beat_grid.clone(),
                    beat_grid_source: Some("dj".to_string()),
                }
            } else if let Some(abs_path) = item.abs_path.as_deref() {
                let dur_hint = (item.duration_sec > 0).then_some(item.duration_sec as f64);
                let bpm_hint = (item.bpm > 0.0).then_some(item.bpm);
                let (detected_bpm, beat_grid, beat_grid_source) =
                    preanalyze_track_beatgrid(abs_path, dur_hint, bpm_hint, None);
                PreanalyzeGridResult {
                    track_id: item.track_id.clone(),
                    detected_bpm,
                    beat_grid,
                    beat_grid_source,
                }
            } else {
                PreanalyzeGridResult {
                    track_id: item.track_id.clone(),
                    detected_bpm: (item.bpm > 0.0).then_some(item.bpm),
                    beat_grid: Vec::new(),
                    beat_grid_source: None,
                }
            };

            let cur = done.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(cur, total, &item.title);
            Some(res)
        })
        .collect();

    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err("Operación cancelada por el usuario.".to_string());
    }

    Ok(results.into_iter().flatten().collect())
}

fn percentile_sorted(sorted: &[f32], num: usize, den: usize) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) * num) / den.max(1);
    sorted[idx]
}

fn mean_range(slice: &[f32], start: usize, end: usize) -> f32 {
    let s = start.min(slice.len());
    let e = end.min(slice.len());
    if e <= s {
        return 0.0;
    }
    let sum: f32 = slice[s..e].iter().copied().sum();
    sum / (e - s) as f32
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GridLockKind {
    None,
    AcousticKickGrid,
    DjSoftwareGrid,
}

struct BeatGrid {
    beat_sec: f64,
    from_dj_grid: bool,
    beats: Vec<(f64, u8)>,
}

fn build_grid_from_dj_markers(
    markers: &[BeatGridMarker],
    dur_sec: f64,
    bpm_hint: Option<f64>,
) -> Option<BeatGrid> {
    let mut clean: Vec<BeatGridMarker> = markers
        .iter()
        .filter(|m| m.position_sec.is_finite() && m.position_sec >= 0.0 && m.position_sec <= dur_sec + 5.0)
        .cloned()
        .collect();
    if clean.is_empty() {
        return None;
    }
    clean.sort_by(|a, b| {
        a.position_sec
            .partial_cmp(&b.position_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    clean.dedup_by(|a, b| (a.position_sec - b.position_sec).abs() < 0.002);

    let mut bpms: Vec<f64> = clean
        .iter()
        .map(|m| m.bpm)
        .filter(|b| (20.0..=300.0).contains(b))
        .collect();
    if bpms.is_empty() && clean.len() >= 2 {
        for w in clean.windows(2) {
            let dt = w[1].position_sec - w[0].position_sec;
            if (0.20..=3.0).contains(&dt) {
                bpms.push(60.0 / dt);
            }
        }
    }
    let fallback_bpm = if !bpms.is_empty() {
        bpms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        bpms[bpms.len() / 2]
    } else if let Some(h) = bpm_hint.filter(|b| (20.0..=300.0).contains(b)) {
        h
    } else if clean.len() >= 4 {
        let span = clean.last()?.position_sec - clean[0].position_sec;
        if span > 1.0 {
            let est = 60.0 * (clean.len() - 1) as f64 / span;
            if (20.0..=300.0).contains(&est) {
                est
            } else {
                return None;
            }
        } else {
            return None;
        }
    } else {
        return None;
    };

    let nominal_beat_sec = 60.0 / fallback_bpm;
    let mut beats: Vec<(f64, u8)> = Vec::new();

    // Project backward before anchor[0] so intro/count-in regions also have BeatGrid phase
    let first = &clean[0];
    let first_bpm = if (20.0..=300.0).contains(&first.bpm) {
        first.bpm
    } else {
        fallback_bpm
    };
    let first_spb = 60.0 / first_bpm;
    let mut pre_beats: Vec<(f64, u8)> = Vec::new();
    let mut step = 1i64;
    loop {
        let t = first.position_sec - (step as f64) * first_spb;
        if t < 0.0 {
            break;
        }
        let bn = if first.beat_number > 0 {
            let idx0 = (first.beat_number as i64 - 1 - step).rem_euclid(4);
            (idx0 + 1) as u8
        } else {
            0
        };
        pre_beats.push((t, bn));
        step += 1;
        if step > 2_000 {
            break;
        }
    }
    pre_beats.reverse();
    beats.extend(pre_beats);

    // Expand each marker/anchor across the track
    for i in 0..clean.len() {
        let cur = &clean[i];
        let seg_bpm = if (20.0..=300.0).contains(&cur.bpm) {
            cur.bpm
        } else {
            fallback_bpm
        };
        let seg_spb = 60.0 / seg_bpm;
        let next_pos = clean.get(i + 1).map(|m| m.position_sec).unwrap_or(dur_sec);

        if i + 1 < clean.len() && (next_pos - cur.position_sec) <= seg_spb * 1.35 {
            if cur.position_sec <= dur_sec {
                beats.push((cur.position_sec, cur.beat_number));
            }
            continue;
        }

        let end_limit = if i + 1 < clean.len() {
            (next_pos - seg_spb * 0.35).min(dur_sec)
        } else {
            dur_sec
        };
        let mut s_idx = 0i64;
        loop {
            let t = cur.position_sec + (s_idx as f64) * seg_spb;
            if t > end_limit || beats.len() >= 10_000 {
                break;
            }
            let bn = if cur.beat_number > 0 {
                (((cur.beat_number as i64 - 1 + s_idx).rem_euclid(4)) + 1) as u8
            } else {
                0
            };
            beats.push((t, bn));
            s_idx += 1;
        }
    }

    if beats.len() < 4 {
        return None;
    }

    Some(BeatGrid {
        beat_sec: nominal_beat_sec,
        from_dj_grid: true,
        beats,
    })
}

fn build_kick_beatgrid(
    low: &[f32],
    rms: &[f32],
    flux: &[f32],
    dur_sec: f64,
    rms_p85: f32,
    bpm_hint: Option<f64>,
) -> Option<BeatGrid> {
    let base_bpm = bpm_hint.filter(|b| (55.0..=210.0).contains(b))?;
    let n = low.len().min(rms.len()).min(flux.len());
    if n < 128 || dur_sec < 12.0 {
        return None;
    }

    let hz = n as f64 / dur_sec;
    let active_floor = rms_p85 * 0.22;
    let mut active_events: Vec<(f64, f32)> = Vec::with_capacity(n / 2);
    for i in 1..n {
        if rms[i] >= active_floor && flux[i] > 0.012 {
            let weight = flux[i] * (0.35 + low[i] * 2.2);
            active_events.push((i as f64 / hz, weight));
        }
    }
    if active_events.len() < 16 {
        return None;
    }

    const BINS: usize = 120;
    let mut best_bpm = base_bpm;
    let mut best_phi = 0.0f64;
    let mut best_sharpness = 0.0f32;

    // Fine-tune BPM around `base_bpm` (±0.18 BPM) so rounded BPM tags don't drift across 5 min
    for step_idx in -12i32..=12i32 {
        let cand_bpm = base_bpm + (step_idx as f64) * 0.015;
        let beat_sec = 60.0 / cand_bpm;
        let mut hist = [0.0f32; BINS];

        for &(t, w) in &active_events {
            let frac = (t % beat_sec) / beat_sec;
            let bin = ((frac * BINS as f64).floor() as usize).min(BINS - 1);
            hist[bin] += w;
        }

        let mut smoothed = [0.0f32; BINS];
        let mut sum_all = 0.0f32;
        for b in 0..BINS {
            let prev = hist[(b + BINS - 1) % BINS];
            let next = hist[(b + 1) % BINS];
            let val = 0.25 * prev + 0.50 * hist[b] + 0.25 * next;
            smoothed[b] = val;
            sum_all += val;
        }
        let mean = (sum_all / BINS as f32).max(1e-6);
        let (max_b, max_v) = smoothed
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(idx, &val)| (idx, val))
            .unwrap_or((0, 0.0));

        let sharpness = max_v / mean;
        if sharpness > best_sharpness {
            best_sharpness = sharpness;
            best_bpm = cand_bpm;
            best_phi = (max_b as f64 / BINS as f64) * beat_sec;
        }
    }

    // Require clear periodic kick-grid lock before enforcing BeatGrid-only snapping
    if best_sharpness >= 1.65 {
        let beat_sec = 60.0 / best_bpm;
        // Shift slight leading edge (-4 ms for 10 ms waveform bins) before the PCM sample refiner runs
        let phi_0 = ((best_phi - 0.004) + beat_sec) % beat_sec;
        let mut beats = Vec::with_capacity(((dur_sec / beat_sec) as usize) + 2);
        let mut t = phi_0;
        while t <= dur_sec {
            beats.push((t, 0));
            t += beat_sec;
        }
        Some(BeatGrid {
            beat_sec,
            from_dj_grid: false,
            beats,
        })
    } else {
        None
    }
}

fn beatgrid_candidates_in_range(grid: &BeatGrid, lo_sec: f64, hi_sec: f64) -> Vec<(f64, u8)> {
    if hi_sec < lo_sec || grid.beats.is_empty() {
        return Vec::new();
    }
    let start = grid.beats.partition_point(|&(t, _)| t < lo_sec);
    let mut out = Vec::new();
    for &(t, bn) in &grid.beats[start..] {
        if t > hi_sec {
            break;
        }
        out.push((t, bn));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SectionState {
    Silence,
    Break,
    LightBeat,
    FullDrop,
}

struct SectionBoundaryCandidate {
    beat_idx: usize,
    pos_sec: f64,
    importance: f32,
    kind: TransitionKind,
}

fn build_exported_beat_grid(
    grid: &BeatGrid,
    user_beat_grid: Option<&[BeatGridMarker]>,
    anchor_beat_indices: &[usize],
) -> Vec<BeatGridMarker> {
    if grid.from_dj_grid {
        if let Some(u) = user_beat_grid {
            if !u.is_empty() {
                return u.to_vec();
            }
        }
    }
    if grid.beats.is_empty() {
        return Vec::new();
    }
    // Infer bar downbeat phase (0..3) from strongest section starts (or beat 0)
    let mut votes = [0usize; 4];
    for &b in anchor_beat_indices {
        votes[b % 4] += 1;
    }
    let best_phase = votes
        .iter()
        .enumerate()
        .max_by_key(|&(_, count)| count)
        .map(|(phase, &count)| if count > 0 { phase } else { 0 })
        .unwrap_or(0);
    let bpm = ((60.0 / grid.beat_sec) * 100.0).round() / 100.0;
    let mut out = Vec::new();
    let mut idx = best_phase;
    while idx < grid.beats.len() {
        out.push(BeatGridMarker {
            position_sec: (grid.beats[idx].0 * 1000.0).round() / 1000.0,
            bpm,
            beat_number: 1,
        });
        idx += 16; // emit 4-bar anchor markers cleanly
    }
    out
}

/// True BeatGrid-aligned Section Segmentation (`Intro`, `LightBeat/Verse`, `Breakdown`, `FullDrop`, `Outro`):
/// 1) Computes kick/sub/mid/high/rms per beat,
/// 2) Smoothes beat states & absorbs short 1-bar micro-fills (< 8 beats) so breaks/fills inside a Drop
///    never generate bogus "end-of-section" Break cues,
/// 3) Detects spectral phrase switches inside long uniform Drops/Intros,
/// 4) Snaps every transition strictly to Beat 1 OF THE NEW SECTION (first kick of Drop, or first beat
///    AFTER the last kick ends for Break/Verse/Outro).
#[allow(clippy::too_many_arguments)]
fn segment_sections_on_beatgrid(
    grid: &BeatGrid,
    low: &[f32],
    mid: &[f32],
    high: &[f32],
    rms: &[f32],
    dur_sec: f64,
    rms_p85: f32,
    start_sec: f64,
    active_end_sec: f64,
    sec_to_idx: &dyn Fn(f64) -> usize,
) -> (Vec<(f64, TransitionKind)>, Vec<usize>) {
    let nb = grid.beats.len();
    if nb < 16 {
        return (Vec::new(), Vec::new());
    }

    let mut b_low = vec![0.0f32; nb];
    let mut b_kick = vec![0.0f32; nb];
    let mut b_mid = vec![0.0f32; nb];
    let mut b_high = vec![0.0f32; nb];
    let mut b_rms = vec![0.0f32; nb];

    for b in 0..nb {
        let t0 = grid.beats[b].0;
        let t1 = grid
            .beats
            .get(b + 1)
            .map(|x| x.0)
            .unwrap_or((t0 + grid.beat_sec).min(dur_sec));
        let i0 = sec_to_idx(t0);
        let i1 = sec_to_idx(t1).max(i0 + 1);
        let ik1 = sec_to_idx((t0 + grid.beat_sec * 0.58).min(t1)).max(i0 + 1);
        b_low[b] = mean_range(low, i0, i1);
        b_kick[b] = mean_range(low, i0, ik1);
        b_mid[b] = mean_range(mid, i0, i1);
        b_high[b] = mean_range(high, i0, i1);
        b_rms[b] = mean_range(rms, i0, i1);
    }

    let mut active_lows: Vec<f32> = Vec::with_capacity(nb);
    let mut active_kicks: Vec<f32> = Vec::with_capacity(nb);
    for b in 0..nb {
        if b_rms[b] >= rms_p85 * 0.22 {
            active_lows.push(b_low[b]);
            active_kicks.push(b_kick[b]);
        }
    }
    if active_lows.len() < 8 {
        return (Vec::new(), Vec::new());
    }
    active_lows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    active_kicks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let groove_low = percentile_sorted(&active_lows, 75, 100).max(0.03);
    let groove_kick = percentile_sorted(&active_kicks, 75, 100).max(0.03);

    // Raw 1-beat classification (no multi-beat smearing so 4-beat fills aren't widened into 7+ beats)
    let mut state = vec![SectionState::Silence; nb];
    for b in 0..nb {
        if b_rms[b] < rms_p85 * 0.14 {
            state[b] = SectionState::Silence;
        } else if b_kick[b] < groove_kick * 0.44 && b_low[b] < groove_low * 0.48 {
            state[b] = SectionState::Break;
        } else if b_low[b] < groove_low * 0.74 || b_kick[b] < groove_kick * 0.72 {
            state[b] = SectionState::LightBeat;
        } else {
            state[b] = SectionState::FullDrop;
        }
    }

    // Morphological de-glitching: absorb short < 8-beat (< 2-bar) fills/dropouts
    for pass in 0..2 {
        let min_run = if pass == 0 { 3usize } else { 8usize };
        let mut i = 0usize;
        while i < nb {
            let st = state[i];
            let mut j = i + 1;
            while j < nb && state[j] == st {
                j += 1;
            }
            let run_len = j - i;
            if run_len < min_run && !(j == nb && st == SectionState::Silence) {
                let replacement = if i > 0 && j < nb && state[i - 1] == state[j] {
                    Some(state[i - 1])
                } else if i > 0 {
                    Some(state[i - 1])
                } else if j < nb {
                    Some(state[j])
                } else {
                    None
                };
                if let Some(rep) = replacement {
                    for k in i..j {
                        state[k] = rep;
                    }
                }
            }
            i = j;
        }
    }

    // Extract contiguous homogeneous section spans
    struct Span {
        start: usize,
        end: usize,
        state: SectionState,
    }
    let mut spans: Vec<Span> = Vec::new();
    let mut i = 0usize;
    while i < nb {
        let st = state[i];
        let mut j = i + 1;
        while j < nb && state[j] == st {
            j += 1;
        }
        spans.push(Span {
            start: i,
            end: j,
            state: st,
        });
        i = j;
    }

    let snap_drop_entry = |raw_b: usize| -> usize {
        let lo = raw_b.saturating_sub(6);
        let hi = (raw_b + 6).min(nb.saturating_sub(2));
        let mut post_kicks: Vec<f32> = (raw_b..(raw_b + 8).min(nb)).map(|k| b_kick[k]).collect();
        post_kicks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let post_target = percentile_sorted(&post_kicks, 75, 100).max(groove_kick * 0.55);

        // Pick FIRST beat in window that carries genuine Drop kick power right after weaker beats
        let mut cands = Vec::new();
        for k in lo..=hi {
            if b_kick[k] >= post_target * 0.58 {
                let pre_k = if k > 0 { b_kick[k - 1] } else { 0.0 };
                let pre_4 = mean_range(&b_kick, k.saturating_sub(4), k);
                let post_4 = mean_range(&b_kick, k, (k + 4).min(nb));
                let jump = (b_kick[k] - pre_k).max(0.0) + (post_4 - pre_4).max(0.0) * 1.2;
                let downbeat_bonus = if grid.beats[k].1 == 1 { 1.18 } else { 1.0 };
                cands.push((k, jump * downbeat_bonus));
            }
        }
        if let Some(&(_, max_sc)) = cands
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        {
            // Return FIRST beat reaching strong contrast so Beat 1 (not beat 2) wins!
            cands
                .into_iter()
                .find(|&(_, sc)| sc >= max_sc * 0.78)
                .map(|(k, _)| k)
                .unwrap_or(raw_b)
        } else {
            raw_b
        }
    };

    let snap_drop_exit = |raw_b: usize| -> usize {
        // We strictly want Beat 1 OF THE NEXT SECTION (first beat AFTER the last heavy kick ends!)
        let lo = raw_b.saturating_sub(6).max(1);
        let hi = (raw_b + 6).min(nb.saturating_sub(3));
        let mut best_k = None;
        let mut best_sc = 0.0f32;
        for k in lo..=hi {
            let prev_k = b_kick[k - 1];
            let cur_k = b_kick[k];
            let next3_k = mean_range(&b_kick, k, (k + 3).min(nb));
            let pre4_l = mean_range(&b_low, k.saturating_sub(4), k);
            let post4_l = mean_range(&b_low, k, (k + 4).min(nb));
            if prev_k >= groove_kick * 0.44
                && cur_k < prev_k * 0.65
                && next3_k < prev_k * 0.68
            {
                let drop = (prev_k - cur_k).max(0.0) + (pre4_l - post4_l).max(0.0);
                let downbeat_bonus = if grid.beats[k].1 == 1 { 1.15 } else { 1.0 };
                let sc = drop * downbeat_bonus;
                if sc > best_sc {
                    best_sc = sc;
                    best_k = Some(k);
                }
            }
        }
        if let Some(k) = best_k {
            // If beat `k` is a 1-beat silent gap immediately before a vocal/light verse, advance to beat `k + 1`
            if k + 2 < nb
                && b_rms[k] < rms_p85 * 0.28
                && b_rms[k + 1] >= b_rms[k] * 1.60
                && b_rms[k + 2] >= rms_p85 * 0.24
                && b_kick[k + 1] < groove_kick * 0.68
            {
                return k + 1;
            }
            return k;
        }
        // Fallback: first beat whose own 4-beat future low is maximally lower than previous 4 beats
        let mut fb_k = raw_b;
        let mut fb_sc = -1.0f32;
        for k in lo..=hi {
            let pre = mean_range(&b_low, k.saturating_sub(4), k);
            let post = mean_range(&b_low, k, (k + 4).min(nb));
            let sc = (pre - post) + if b_kick[k] < b_kick[k - 1] { 0.05 } else { 0.0 };
            if sc > fb_sc {
                fb_sc = sc;
                fb_k = k;
            }
        }
        fb_k
    };

    let mut raw_cands: Vec<SectionBoundaryCandidate> = Vec::new();
    for w in spans.windows(2) {
        let prev_sp = &w[0];
        let next_sp = &w[1];
        if prev_sp.state == SectionState::Silence && next_sp.state == SectionState::Silence {
            continue;
        }
        // Skip end-of-track final silence fade as a transition if track simply ends
        if next_sp.state == SectionState::Silence && next_sp.end == nb && (next_sp.start as f64 * grid.beat_sec) >= active_end_sec - 2.5 {
            continue;
        }

        let snapped_b = match (prev_sp.state, next_sp.state) {
            (_, SectionState::FullDrop) | (SectionState::Break | SectionState::Silence, SectionState::LightBeat) => {
                snap_drop_entry(next_sp.start)
            }
            (SectionState::FullDrop | SectionState::LightBeat, SectionState::Break | SectionState::LightBeat | SectionState::Silence) => {
                snap_drop_exit(next_sp.start)
            }
            _ => next_sp.start,
        };
        let pos = grid.beats[snapped_b].0;
        if pos < start_sec + 4.5 || pos > active_end_sec - 3.0 {
            continue;
        }

        // Classify strictly from ACTUAL 8-beat windows around the snapped boundary!
        let pre_low = mean_range(&b_low, snapped_b.saturating_sub(8), snapped_b);
        let post_low = mean_range(&b_low, snapped_b, (snapped_b + 8).min(nb));
        let pre_rms = mean_range(&b_rms, snapped_b.saturating_sub(8), snapped_b);
        let post_rms = mean_range(&b_rms, snapped_b, (snapped_b + 8).min(nb));
        let pre_mid = mean_range(&b_mid, snapped_b.saturating_sub(8), snapped_b);
        let post_mid = mean_range(&b_mid, snapped_b, (snapped_b + 8).min(nb));
        let dl = post_low - pre_low;
        let importance = dl.abs() * 2.0 + (post_rms - pre_rms).abs() * 1.2 + (post_mid - pre_mid).abs() * 0.8;

        let kind = if next_sp.state == SectionState::Silence
            || (pos >= active_end_sec * 0.72 && dl < -groove_low * 0.12 && next_sp.end >= nb.saturating_sub(6))
        {
            TransitionKind::Outro
        } else if dl >= groove_low * 0.10 || next_sp.state == SectionState::FullDrop {
            TransitionKind::Drop
        } else {
            TransitionKind::Breakdown
        };

        raw_cands.push(SectionBoundaryCandidate {
            beat_idx: snapped_b,
            pos_sec: pos,
            importance,
            kind,
        });
    }

    // Intra-section phrase transitions (highs/vocals/synths entering or changing inside long >= 28-beat spans)
    for sp in &spans {
        if sp.state == SectionState::Silence || (sp.end - sp.start) < 28 {
            continue;
        }
        let mut best_local: Option<(usize, f32)> = None;
        let lo = sp.start + 14;
        let hi = sp.end.saturating_sub(14);
        for b in lo..=hi {
            if raw_cands.iter().any(|c| c.beat_idx.abs_diff(b) < 14) {
                continue;
            }
            let pos = grid.beats[b].0;
            if pos < start_sec + 6.0 || pos > active_end_sec - 4.0 {
                continue;
            }
            let pre_m = mean_range(&b_mid, b.saturating_sub(8), b);
            let post_m = mean_range(&b_mid, b, (b + 8).min(nb));
            let pre_h = mean_range(&b_high, b.saturating_sub(8), b);
            let post_h = mean_range(&b_high, b, (b + 8).min(nb));
            let pre_l = mean_range(&b_low, b.saturating_sub(8), b);
            let post_l = mean_range(&b_low, b, (b + 8).min(nb));
            let pre_r = mean_range(&b_rms, b.saturating_sub(8), b);
            let post_r = mean_range(&b_rms, b, (b + 8).min(nb));
            let downbeat_bonus = if grid.beats[b].1 == 1 { 1.15 } else { 1.0 };
            let spec = ((post_m - pre_m).abs() * 1.4
                + (post_h - pre_h).abs() * 1.3
                + (post_r - pre_r).abs() * 1.1
                + (post_l - pre_l).abs() * 1.1)
                / rms_p85.max(0.04)
                * downbeat_bonus;
            if spec >= 0.45 && best_local.is_none_or(|(_, s)| spec > s) {
                best_local = Some((b, spec));
            }
        }
        if let Some((b, spec)) = best_local {
            let pre_r = mean_range(&b_rms, b.saturating_sub(8), b);
            let post_r = mean_range(&b_rms, b, (b + 8).min(nb));
            let kind = if post_r >= pre_r {
                TransitionKind::ReentryDrop
            } else {
                TransitionKind::Breakdown
            };
            raw_cands.push(SectionBoundaryCandidate {
                beat_idx: b,
                pos_sec: grid.beats[b].0,
                importance: spec * rms_p85 * 0.85,
                kind,
            });
        }
    }

    // Prioritize strongest transitions while enforcing >= 14-beat (~7s) minimum spacing (up to 7 transitions + Entry = 8 pads)
    raw_cands.sort_by(|a, b| {
        b.importance
            .partial_cmp(&a.importance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let min_gap_beats = 14usize;
    let mut selected: Vec<SectionBoundaryCandidate> = Vec::with_capacity(7);
    for c in raw_cands {
        if selected.len() >= 7 {
            break;
        }
        if selected
            .iter()
            .any(|ex| ex.beat_idx.abs_diff(c.beat_idx) < min_gap_beats)
        {
            continue;
        }
        selected.push(c);
    }

    selected.sort_by_key(|c| c.beat_idx);

    let mut drop_seen = false;
    let total_sel = selected.len();
    let mut anchors = Vec::with_capacity(selected.len());
    let mut out = Vec::with_capacity(selected.len());
    for (idx_s, c) in selected.into_iter().enumerate() {
        anchors.push(c.beat_idx);
        let pre_low = mean_range(&b_low, c.beat_idx.saturating_sub(8), c.beat_idx);
        let post_low = mean_range(&b_low, c.beat_idx, (c.beat_idx + 8).min(nb));
        let kind = if matches!(c.kind, TransitionKind::Outro)
            || (idx_s + 1 == total_sel && c.pos_sec >= active_end_sec * 0.72 && post_low < pre_low)
        {
            TransitionKind::Outro
        } else if matches!(c.kind, TransitionKind::Drop | TransitionKind::ReentryDrop) {
            if drop_seen {
                TransitionKind::ReentryDrop
            } else {
                drop_seen = true;
                TransitionKind::Drop
            }
        } else {
            TransitionKind::Breakdown
        };
        out.push((c.pos_sec, kind));
    }

    (out, anchors)
}

fn build_exact_pcm_beatgrid(
    path: &Path,
    dur_sec: f64,
    bpm_hint: Option<f64>,
) -> Option<BeatGrid> {
    build_exact_pcm_beatgrid_with_mode(path, dur_sec, bpm_hint, false)
}

fn build_exact_pcm_beatgrid_with_mode(
    path: &Path,
    dur_sec: f64,
    bpm_hint: Option<f64>,
    wide_search: bool,
) -> Option<BeatGrid> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let base_bpm = bpm_hint.filter(|b| (55.0..=210.0).contains(b))?;
    if dur_sec < 12.0 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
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
    let sr = audio_params.sample_rate.unwrap_or(44_100).max(8_000);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .ok()?;

    // Downsample into 2 ms (500 Hz) envelopes: <115 Hz pure kick body + broadband RMS
    let hop = (sr / 500).max(16) as usize;
    let frame_hz = sr as f64 / hop as f64;
    let alpha_sub = (std::f32::consts::TAU * (115.0 / 0.6436) / sr as f32).clamp(0.001, 0.35);
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;

    let mut sub_env: Vec<f32> = Vec::with_capacity((dur_sec * frame_hz) as usize + 64);
    let mut tot_env: Vec<f32> = Vec::with_capacity((dur_sec * frame_hz) as usize + 64);
    let mut sum_sq = 0.0f64;
    let mut sub_sq = 0.0f64;
    let mut count = 0usize;
    let mut sample_buf: Vec<f32> = Vec::new();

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
            lp1 += alpha_sub * (mono - lp1);
            lp2 += alpha_sub * (lp1 - lp2);
            sum_sq += (mono as f64) * (mono as f64);
            sub_sq += (lp2 as f64) * (lp2 as f64);
            count += 1;
            if count >= hop {
                sub_env.push((sub_sq / count as f64).sqrt() as f32);
                tot_env.push((sum_sq / count as f64).sqrt() as f32);
                sum_sq = 0.0;
                sub_sq = 0.0;
                count = 0;
            }
        }
    }
    if count > 0 {
        sub_env.push((sub_sq / count as f64).sqrt() as f32);
        tot_env.push((sum_sq / count as f64).sqrt() as f32);
    }

    let nf = sub_env.len();
    if nf < (frame_hz * 10.0) as usize {
        return None;
    }

    let mut active_tot: Vec<f32> = tot_env.iter().copied().filter(|&v| v >= 0.02).collect();
    if active_tot.len() < 50 {
        return None;
    }
    active_tot.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let tot_p85 = percentile_sorted(&active_tot, 85, 100).max(0.03);

    // Pure kick impulse onset curve at 2 ms steps:
    // rewards sudden <115 Hz kick energy punch that dominates local broadband level
    let mut kick_onset = vec![0.0f32; nf];
    for m in 10..nf.saturating_sub(14) {
        if tot_env[m] < tot_p85 * 0.14 {
            continue;
        }
        let pre_sub = mean_range(&sub_env, m - 8, m);
        let post_sub = mean_range(&sub_env, m, m + 12);
        let rise_sub = (post_sub - pre_sub).max(0.0);
        if rise_sub < 0.008 {
            continue;
        }
        let pre_tot = mean_range(&tot_env, m - 6, m);
        let post_tot = mean_range(&tot_env, m, m + 6);
        let rise_tot = (post_tot - pre_tot).max(0.0);
        let sub_ratio = (post_sub / post_tot.max(1e-4)).clamp(0.0, 1.5);
        // Penalize pure high-hat/synth chops where bass ratio < 0.25
        let ratio_gate = if sub_ratio < 0.25 { 0.15 } else { sub_ratio };
        kick_onset[m] = rise_sub * (0.35 + post_sub) * (0.25 + rise_tot) * ratio_gate;
    }

    // Collect sparse salient onset events for BPM + phase histogram
    let mut events: Vec<(f64, f32)> = Vec::new();
    for m in 10..nf.saturating_sub(14) {
        let w = kick_onset[m];
        if w > 0.0005 && w >= kick_onset[m - 1] && w >= kick_onset[m + 1] {
            events.push((m as f64 / frame_hz, w));
        }
    }
    if events.len() < 16 {
        return None;
    }

    // Earliest active transient/kick near song start [0..3s] to anchor downbeat vs +0.5 offbeat
    let early_lim = ((3.0 * frame_hz) as usize).min(nf.saturating_sub(14));
    let mut first_kick_sec: Option<f64> = None;
    for m in 0..early_lim {
        let post_t = mean_range(&tot_env, m, (m + 10).min(nf));
        if post_t >= tot_p85 * 0.18 {
            // Refine forward/back ±15 ms around entry to first sharp attack rise
            let hi = (m + 12).min(early_lim);
            let best_m = (m..=hi)
                .max_by(|&a, &b| {
                    kick_onset[a]
                        .partial_cmp(&kick_onset[b])
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(m);
            let t0 = if kick_onset[best_m] > 0.0003 {
                best_m as f64 / frame_hz
            } else {
                m as f64 / frame_hz
            };
            first_kick_sec = Some(t0);
            break;
        }
    }

    // Candidate BPMs: optional coarse ±2.5 BPM sweep when BPM was auto-estimated, plus ±0.16 BPM micro-sweep
    let mut cand_bpms = Vec::with_capacity(80);
    if wide_search {
        for step in -10i32..=10i32 {
            let b = ((base_bpm + step as f64 * 0.25) * 100.0).round() / 100.0;
            if (55.0..=210.0).contains(&b) {
                cand_bpms.push(b);
            }
        }
        let rounded = base_bpm.round();
        if (rounded - base_bpm).abs() <= 2.5 {
            cand_bpms.push(rounded);
        }
    }
    cand_bpms.push(base_bpm);
    let rounded = base_bpm.round();
    if (rounded - base_bpm).abs() > 0.002 && (rounded - base_bpm).abs() <= 0.16 {
        cand_bpms.push(rounded);
    }
    for s in -20i32..=20i32 {
        let b = ((base_bpm + s as f64 * 0.008) * 1000.0).round() / 1000.0;
        if (55.0..=210.0).contains(&b) {
            cand_bpms.push(b);
        }
    }

    let mut best_bpm = base_bpm;
    let mut best_phi = 0.0f64;
    let mut best_sharp = 0.0f32;
    let mut best_bins_hist: Vec<f32> = Vec::new();

    for cand_bpm in cand_bpms {
        let beat_sec = 60.0 / cand_bpm;
        let n_bins = (beat_sec * 500.0).round().clamp(120.0, 600.0) as usize;
        let mut hist = vec![0.0f32; n_bins];
        for &(t, w) in &events {
            let frac = (t % beat_sec) / beat_sec;
            let bin = ((frac * n_bins as f64).floor() as usize).min(n_bins - 1);
            hist[bin] += w;
        }
        let mut sm = vec![0.0f32; n_bins];
        let mut sum = 0.0f32;
        for b in 0..n_bins {
            let v = 0.20 * hist[(b + n_bins - 1) % n_bins]
                + 0.60 * hist[b]
                + 0.20 * hist[(b + 1) % n_bins];
            sm[b] = v;
            sum += v;
        }
        let mean = (sum / n_bins as f32).max(1e-7);
        let (max_b, max_v) = sm
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, &v)| (i, v))
            .unwrap_or((0, 0.0));
        let sharp = max_v / mean;
        // Gentle prior favoring exact integer BPM / tag BPM if sharpness within 2%
        let exact_tie = if (cand_bpm - base_bpm).abs() < 0.002 || (cand_bpm - cand_bpm.round()).abs() < 0.001 {
            1.02
        } else {
            1.0
        };
        if sharp * exact_tie > best_sharp {
            best_sharp = sharp * exact_tie;
            best_bpm = cand_bpm;
            best_phi = (max_b as f64 / n_bins as f64) * beat_sec;
            best_bins_hist = sm;
        }
    }

    if best_sharp < 1.55 || best_bins_hist.is_empty() {
        return None;
    }

    let beat_sec = 60.0 / best_bpm;
    let n_bins = best_bins_hist.len();

    // Disambiguate +0.50 beat inversion (Latin 3-3-2 / offbeat hard-techno bass)
    let eval_phase_punch = |phi: f64| -> (f32, f32) {
        let mut sub_punch = 0.0f64;
        let mut sustain_sub = 0.0f64;
        let mut count_b = 0usize;
        let mut t = phi;
        let half_step = (0.045 * frame_hz) as usize;
        let post_step = (0.055 * frame_hz) as usize;
        while t + 0.07 < dur_sec {
            let m = (t * frame_hz).round() as usize;
            if m > half_step && m + post_step < nf && tot_env[m] >= tot_p85 * 0.22 {
                let pre_s = mean_range(&sub_env, m - half_step, m.saturating_sub(2));
                let post_s = mean_range(&sub_env, m, m + post_step);
                let post_t = mean_range(&tot_env, m, m + post_step);
                sub_punch += (post_s - pre_s).max(0.0) as f64;
                sustain_sub += (post_s * (post_s / post_t.max(1e-4))) as f64;
                count_b += 1;
            }
            t += beat_sec;
        }
        if count_b == 0 {
            return (0.0, 0.0);
        }
        ((sub_punch / count_b as f64) as f32, (sustain_sub / count_b as f64) as f32)
    };

    let phi_half = (best_phi + beat_sec * 0.5) % beat_sec;
    let half_bin = (((phi_half / beat_sec) * n_bins as f64).floor() as usize).min(n_bins - 1);
    let best_bin = (((best_phi / beat_sec) * n_bins as f64).floor() as usize).min(n_bins - 1);
    let hist_ratio = best_bins_hist[half_bin] / best_bins_hist[best_bin].max(1e-7);
    if hist_ratio >= 0.40 {
        let (p0, s0) = eval_phase_punch(best_phi);
        let (p1, s1) = eval_phase_punch(phi_half);
        let start_bonus = |phi: f64| -> f32 {
            if let Some(fk) = first_kick_sec {
                let diff = ((fk - phi).rem_euclid(beat_sec)).min((phi - fk).rem_euclid(beat_sec));
                if diff <= 0.032 {
                    1.38
                } else {
                    1.0
                }
            } else {
                1.0
            }
        };
        let sc0 = (p0 + s0 * 0.55) * start_bonus(best_phi);
        let sc1 = (p1 + s1 * 0.55) * start_bonus(phi_half);
        if sc1 > sc0 * 1.05 {
            best_phi = phi_half;
        }
    }

    // Refine global `best_phi` to ±2 ms leading attack foot via median kick residual
    let mut residuals: Vec<f64> = Vec::new();
    let search_win = (0.024 * frame_hz).round() as usize;
    let mut k = 0usize;
    loop {
        let t_nom = best_phi + k as f64 * beat_sec;
        if t_nom + 0.04 >= dur_sec {
            break;
        }
        let m_nom = (t_nom * frame_hz).round() as usize;
        if m_nom > search_win && m_nom + search_win < nf {
            let lo = m_nom - search_win;
            let hi = m_nom + search_win;
            let best_m = (lo..=hi)
                .max_by(|&a, &b| {
                    kick_onset[a]
                        .partial_cmp(&kick_onset[b])
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(m_nom);
            if kick_onset[best_m] > 0.0005 {
                // Backtrack up to 10 ms to the kick onset attack foot
                let mut foot = best_m;
                let back_lim = best_m.saturating_sub(5);
                while foot > back_lim && kick_onset[foot - 1] >= kick_onset[best_m] * 0.35 {
                    foot -= 1;
                }
                let t_act = foot as f64 / frame_hz;
                residuals.push(t_act - t_nom);
            }
        }
        k += 1;
    }
    if residuals.len() >= 12 {
        residuals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med_res = residuals[residuals.len() / 2];
        if med_res.abs() <= 0.025 {
            best_phi = ((best_phi + med_res).rem_euclid(beat_sec) + beat_sec) % beat_sec;
        }
    }

    // Also snap `best_phi` directly to `first_kick_sec` when within ±12 ms (or wrap -25ms near 0.0s so beat 0 isn't skipped)
    if let Some(fk) = first_kick_sec {
        let wrapped_err = ((fk - best_phi + beat_sec * 0.5).rem_euclid(beat_sec)) - beat_sec * 0.5;
        if wrapped_err.abs() <= 0.012 {
            let fk_mod = fk.rem_euclid(beat_sec);
            best_phi = if fk_mod < beat_sec - 0.025 { fk_mod } else { 0.0 };
        }
    }
    if beat_sec - best_phi <= 0.025 {
        best_phi = 0.0;
    }

    let mut beats = Vec::with_capacity(((dur_sec / beat_sec) as usize) + 2);
    let mut t = best_phi;
    while t <= dur_sec {
        beats.push((t, 0));
        t += beat_sec;
    }
    if beats.len() < 16 {
        return None;
    }

    Some(BeatGrid {
        beat_sec,
        from_dj_grid: false,
        beats,
    })
}

fn analyze_waveform_boundaries(
    track_path: Option<&Path>,
    wf: &WaveformData,
    dur_sec: f64,
    bpm_hint: Option<f64>,
    user_beat_grid: Option<&[BeatGridMarker]>,
) -> (Vec<StructuralBoundary>, GridLockKind, Vec<BeatGridMarker>) {
    let n = wf
        .peaks
        .len()
        .min(wf.low.len())
        .min(wf.mid.len())
        .min(wf.high.len())
        .min(wf.rms.len());
    if n < 64 || dur_sec <= 6.0 {
        return (Vec::new(), GridLockKind::None, Vec::new());
    }

    let hz = n as f64 / dur_sec;
    let sec_to_idx = |sec: f64| -> usize {
        ((sec * hz).round() as isize).clamp(0, (n as isize) - 1) as usize
    };
    let idx_to_sec = |idx: usize| -> f64 { (idx as f64 / hz).clamp(0.0, dur_sec) };

    let rms: Vec<f32> = wf.rms[..n].to_vec();
    let peaks: Vec<f32> = wf.peaks[..n].to_vec();
    let low: Vec<f32> = wf.low[..n]
        .iter()
        .zip(rms.iter())
        .map(|(&l, &r)| (l as f32 / 255.0) * r)
        .collect();
    let mid: Vec<f32> = wf.mid[..n]
        .iter()
        .zip(rms.iter())
        .map(|(&m, &r)| (m as f32 / 255.0) * r)
        .collect();
    let high: Vec<f32> = wf.high[..n]
        .iter()
        .zip(rms.iter())
        .map(|(&h, &r)| (h as f32 / 255.0) * r)
        .collect();

    // Multi-band transient flux (sharpest kick + percussion attack detector)
    let mut flux = vec![0.0f32; n];
    for i in 1..n {
        let dl = (low[i] - low[i - 1]).max(0.0);
        let dm = (mid[i] - mid[i - 1]).max(0.0);
        let dh = (high[i] - high[i - 1]).max(0.0);
        let dr = (rms[i] - rms[i - 1]).max(0.0);
        flux[i] = dl * 1.45 + dm * 0.45 + dh * 0.45 + dr * 0.70;
    }

    let active_rms: Vec<f32> = {
        let mut v: Vec<f32> = rms.iter().copied().filter(|&x| x >= 0.025).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v
    };
    let rms_p85 = percentile_sorted(&active_rms, 85, 100);
    if rms_p85 < 0.03 {
        return (Vec::new(), GridLockKind::None, Vec::new());
    }

    let beat_grid = user_beat_grid
        .and_then(|markers| build_grid_from_dj_markers(markers, dur_sec, bpm_hint))
        .or_else(|| track_path.and_then(|p| build_exact_pcm_beatgrid(p, dur_sec, bpm_hint)))
        .or_else(|| build_kick_beatgrid(&low, &rms, &flux, dur_sec, rms_p85, bpm_hint));
    let grid_lock = match beat_grid.as_ref() {
        Some(g) if g.from_dj_grid => GridLockKind::DjSoftwareGrid,
        Some(_) => GridLockKind::AcousticKickGrid,
        None => GridLockKind::None,
    };

    // Snap an estimated transition second onto the leading edge of the strongest nearby transient
    let snap_to_transient = |target_sec: f64, radius_sec: f64| -> f64 {
        let lo = sec_to_idx((target_sec - radius_sec).max(0.0));
        let hi = sec_to_idx((target_sec + radius_sec).min(dur_sec));
        if hi <= lo {
            return target_sec.clamp(0.0, dur_sec);
        }
        let mut best_idx = sec_to_idx(target_sec);
        let mut best_score = 0.0f32;
        for i in lo..=hi {
            let s = flux[i] * (0.50 + low[i] + 0.35 * peaks[i]);
            if s > best_score {
                best_score = s;
                best_idx = i;
            }
        }
        if best_score <= 0.015 {
            return target_sec.clamp(0.0, dur_sec);
        }
        let back_limit = best_idx.saturating_sub(2);
        let mut snapped = best_idx;
        while snapped > back_limit && flux[snapped - 1] >= flux[snapped] * 0.45 {
            snapped -= 1;
        }
        ((idx_to_sec(snapped) * 1000.0).round() / 1000.0).clamp(0.0, dur_sec)
    };

    // Find active musical start & end boundaries (quantized directly to BeatGrid when available!)
    let mut start_sec = 0.0;
    let mut found_start = false;
    if let Some(ref g) = beat_grid {
        let rms_thresh = (rms_p85 * 0.14).max(0.032);
        for &(bt, _) in &g.beats {
            if bt > dur_sec * 0.35 {
                break;
            }
            let a = sec_to_idx(bt);
            let b = sec_to_idx((bt + g.beat_sec * 0.85).min(dur_sec)).max(a + 1);
            if mean_range(&rms, a, b) >= rms_thresh || peaks[a..b].iter().copied().fold(0.0f32, f32::max) >= 0.08 {
                start_sec = bt;
                found_start = true;
                break;
            }
        }
    }
    if !found_start {
        let win_intro = (hz * 0.35).round().max(3.0) as usize;
        let rms_thresh = (rms_p85 * 0.14).max(0.035);
        let intro_scan_end = sec_to_idx(dur_sec * 0.35);
        for i in 0..intro_scan_end {
            if mean_range(&rms, i, i + win_intro) >= rms_thresh && peaks[i] >= 0.06 {
                let rough = idx_to_sec(i);
                start_sec = if rough < 0.35 {
                    0.0
                } else {
                    snap_to_transient(rough, 0.25)
                };
                found_start = true;
                break;
            }
        }
    }

    let mut active_end_idx = n.saturating_sub(1);
    let end_thresh = (rms_p85 * 0.10).max(0.03);
    while active_end_idx > 0 && rms[active_end_idx] < end_thresh {
        active_end_idx -= 1;
    }
    let active_end_sec = idx_to_sec(active_end_idx);

    let mut chosen: Vec<StructuralBoundary> = Vec::with_capacity(8);
    if found_start {
        chosen.push(StructuralBoundary {
            position_sec: start_sec,
            kind: TransitionKind::Entry,
        });
    }

    if dur_sec < 20.0 || active_end_sec <= start_sec + 10.0 {
        let exported = beat_grid
            .as_ref()
            .map(|g| build_exported_beat_grid(g, user_beat_grid, &[]))
            .unwrap_or_default();
        return (chosen, grid_lock, exported);
    }

    if let Some(ref g) = beat_grid {
        let (sec_bounds, anchors) = segment_sections_on_beatgrid(
            g,
            &low,
            &mid,
            &high,
            &rms,
            dur_sec,
            rms_p85,
            start_sec,
            active_end_sec,
            &sec_to_idx,
        );
        if !sec_bounds.is_empty() {
            for (pos, kind) in sec_bounds {
                if chosen.len() >= 8 {
                    break;
                }
                if (pos - start_sec).abs() < (g.beat_sec * 12.0).max(5.0) {
                    continue;
                }
                chosen.push(StructuralBoundary {
                    position_sec: pos,
                    kind,
                });
            }
            chosen.sort_by(|a, b| {
                a.position_sec
                    .partial_cmp(&b.position_sec)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let exported = build_exported_beat_grid(g, user_beat_grid, &anchors);
            return (chosen, grid_lock, exported);
        }
    }

    // Compute multi-band structural novelty curve every 0.25s over the whole active track
    let step = (hz * 0.25).round().max(1.0) as usize;
    let win_macro = (hz * 3.5).round().max(10.0) as usize;
    let win_short = (hz * 1.1).round().max(5.0) as usize;
    let scan_lo = sec_to_idx((start_sec + 7.5).min(active_end_sec));
    let scan_hi = sec_to_idx((active_end_sec - 5.0).max(start_sec));

    #[derive(Clone, Copy)]
    struct NoveltyPeak {
        idx: usize,
        score: f32,
        low_delta: f32,
    }

    let mut curve: Vec<NoveltyPeak> = Vec::new();
    let mut idx = scan_lo;
    while idx < scan_hi {
        let pre_start = idx.saturating_sub(win_macro);
        let post_end = (idx + win_macro).min(n);

        let pre_l = mean_range(&low, pre_start, idx);
        let post_l = mean_range(&low, idx, post_end);
        let pre_m = mean_range(&mid, pre_start, idx);
        let post_m = mean_range(&mid, idx, post_end);
        let pre_h = mean_range(&high, pre_start, idx);
        let post_h = mean_range(&high, idx, post_end);
        let pre_r = mean_range(&rms, pre_start, idx);
        let post_r = mean_range(&rms, idx, post_end);

        // Ignore boundaries strictly inside silence
        if pre_r.max(post_r) < rms_p85 * 0.14 {
            idx += step;
            continue;
        }

        let dl = post_l - pre_l;
        let score = dl.abs() * 1.85
            + (post_m - pre_m).abs() * 1.00
            + (post_h - pre_h).abs() * 0.90
            + (post_r - pre_r).abs() * 1.15;

        curve.push(NoveltyPeak {
            idx,
            score,
            low_delta: dl,
        });
        idx += step;
    }

    if curve.is_empty() {
        let exported = beat_grid
            .as_ref()
            .map(|g| build_exported_beat_grid(g, user_beat_grid, &[]))
            .unwrap_or_default();
        return (chosen, grid_lock, exported);
    }

    // Extract local maxima from the novelty curve
    let max_score = curve.iter().map(|c| c.score).fold(0.0f32, f32::max);
    let significance_floor = (max_score * 0.22).max(0.14);
    let mut local_maxima: Vec<NoveltyPeak> = Vec::new();
    for k in 1..curve.len().saturating_sub(1) {
        let cur = curve[k];
        if cur.score >= significance_floor
            && cur.score >= curve[k - 1].score
            && cur.score >= curve[k + 1].score
        {
            local_maxima.push(cur);
        }
    }

    // Sort strongest structural changes first and pick up to 7 non-overlapping points (total <= 8)
    local_maxima.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Adaptive minimum spacing scales from ~10s (or ~16 beats) on edits up to ~16s on extended mixes
    let min_gap_sec = beat_grid
        .as_ref()
        .map(|g| (g.beat_sec * 20.0).clamp(9.5, 16.0))
        .unwrap_or_else(|| (dur_sec / 24.0).clamp(10.0, 16.5));
    let remaining_slots = 8usize.saturating_sub(chosen.len());
    let mut picked: Vec<(f64, f32)> = Vec::with_capacity(remaining_slots);

    for peak in local_maxima {
        if picked.len() >= remaining_slots {
            break;
        }
        let peak_sec = idx_to_sec(peak.idx);

        let pos = if let Some(ref g) = beat_grid {
            // Option A (Rekordbox-style BeatGrid locking):
            // Score ONLY exact BeatGrid beat ticks in ±1.6s so pre-drop fills can NEVER steal the cue!
            let candidates = beatgrid_candidates_in_range(
                g,
                (peak_sec - 1.6).max(start_sec + 4.0),
                (peak_sec + 1.8).min(active_end_sec - 3.0),
            );
            if candidates.is_empty() {
                peak_sec
            } else if peak.low_delta >= 0.04 {
                // Drop / Re-entry: require the beat ITSELF to already carry real sub-kick power
                let beat_lows: Vec<f32> = candidates
                    .iter()
                    .map(|&(bt, _)| {
                        let a = sec_to_idx(bt);
                        let b = sec_to_idx((bt + g.beat_sec * 0.72).min(dur_sec));
                        mean_range(&low, a, b.max(a + 1))
                    })
                    .collect();
                let max_beat_low = beat_lows.iter().copied().fold(0.0f32, f32::max);
                let four_beat_win = (hz * (g.beat_sec * 4.0)).round().max(8.0) as usize;
                let one_beat_win = (hz * (g.beat_sec * 0.80)).round().max(4.0) as usize;

                let mut scored_beats: Vec<(f64, f32)> = Vec::with_capacity(candidates.len());
                for (&(bt, bn), &bl) in candidates.iter().zip(beat_lows.iter()) {
                    // Reject any pre-drop beat (e.g. build/clap fill) whose own kick weight < 55% of Drop kick
                    if bl < max_beat_low * 0.55 {
                        continue;
                    }
                    let idx_b = sec_to_idx(bt);
                    let pre_4b = mean_range(&low, idx_b.saturating_sub(four_beat_win), idx_b);
                    let post_4b = mean_range(&low, idx_b, idx_b + four_beat_win);
                    let pre_1b = mean_range(&low, idx_b.saturating_sub(one_beat_win), idx_b);
                    // Slight downbeat bonus when DJ software BeatGrid marks bar beat 1 ("1.1")
                    let downbeat_bonus = if bn == 1 { 1.18 } else { 1.0 };
                    let contrast = ((post_4b - pre_4b).max(0.0) * 1.4
                        + (bl - pre_1b).max(0.0) * 0.9)
                        * downbeat_bonus;
                    scored_beats.push((bt, contrast));
                }
                if let Some(&(_, best_sc)) = scored_beats
                    .iter()
                    .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                {
                    // Pick the FIRST BeatGrid downbeat near max contrast so Beat 1 of the drop wins!
                    scored_beats
                        .into_iter()
                        .find(|&(_, sc)| sc >= best_sc * 0.82)
                        .map(|(bt, _)| bt)
                        .unwrap_or(candidates[0].0)
                } else {
                    candidates[0].0
                }
            } else {
                // Breakdown / Outro: pick the first BeatGrid beat where low-bass stops vs previous beat
                let four_beat_win = (hz * (g.beat_sec * 4.0)).round().max(8.0) as usize;
                let one_beat_win = (hz * (g.beat_sec * 0.80)).round().max(4.0) as usize;
                let mut best_bt = candidates[0].0;
                let mut best_sc = -1.0f32;
                for &(bt, bn) in &candidates {
                    let idx_b = sec_to_idx(bt);
                    let pre_4b = mean_range(&low, idx_b.saturating_sub(four_beat_win), idx_b);
                    let post_4b = mean_range(&low, idx_b, idx_b + four_beat_win);
                    let pre_1b = mean_range(&low, idx_b.saturating_sub(one_beat_win), idx_b);
                    let post_1b = mean_range(&low, idx_b, idx_b + one_beat_win);
                    let downbeat_bonus = if bn == 1 { 1.15 } else { 1.0 };
                    let drop_sc =
                        ((pre_4b - post_4b).max(0.0) + (pre_1b - post_1b).max(0.0) * 0.8)
                            * downbeat_bonus;
                    if drop_sc > best_sc {
                        best_sc = drop_sc;
                        best_bt = bt;
                    }
                }
                best_bt
            }
        } else {
            // Free continuous fallback for arhythmic tracks
            let r_lo = peak.idx.saturating_sub((hz * 1.6) as usize);
            let r_hi = (peak.idx + (hz * 1.6) as usize).min(n - 1);
            let mut edge_idx = peak.idx;
            let mut edge_score = 0.0f32;
            for j in r_lo..=r_hi {
                let s_pre_l = mean_range(&low, j.saturating_sub(win_short), j);
                let s_post_l = mean_range(&low, j, j + win_short);
                let s_pre_r = mean_range(&rms, j.saturating_sub(win_short), j);
                let s_post_r = mean_range(&rms, j, j + win_short);
                let sc = (s_post_l - s_pre_l).abs() * 1.6
                    + (s_post_r - s_pre_r).abs()
                    + flux[j] * 0.40;
                if sc > edge_score {
                    edge_score = sc;
                    edge_idx = j;
                }
            }
            snap_to_transient(idx_to_sec(edge_idx), 0.40)
        };

        if (pos - start_sec).abs() < min_gap_sec * 0.75 {
            continue;
        }
        if picked.iter().any(|(existing_pos, _)| (existing_pos - pos).abs() < min_gap_sec) {
            continue;
        }
        picked.push((pos, peak.low_delta));
    }

    // Order chronologically A..H across the song
    picked.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut drop_seen = false;
    let total_picked = picked.len();
    for (idx_p, (pos, low_delta)) in picked.into_iter().enumerate() {
        let is_last_near_end = idx_p + 1 == total_picked && pos >= active_end_sec * 0.70 && low_delta < 0.0;
        let kind = if is_last_near_end {
            TransitionKind::Outro
        } else if low_delta >= 0.05 {
            if drop_seen {
                TransitionKind::ReentryDrop
            } else {
                drop_seen = true;
                TransitionKind::Drop
            }
        } else if low_delta <= -0.05 {
            TransitionKind::Breakdown
        } else {
            TransitionKind::Entry
        };
        chosen.push(StructuralBoundary {
            position_sec: pos,
            kind,
        });
    }

    let exported = beat_grid
        .as_ref()
        .map(|g| build_exported_beat_grid(g, user_beat_grid, &[]))
        .unwrap_or_default();
    (chosen, grid_lock, exported)
}

/// Refines every structural boundary timestamp by seeking directly with `symphonia` and inspecting
/// raw PCM around each candidate at 1-millisecond resolution + sample-exact attack-foot backtracking.
/// When `grid_locked == true`, search stays strictly within ±55 ms of the locked BeatGrid beat.
fn refine_boundaries_with_pcm_transients(
    path: &Path,
    boundaries: &mut [StructuralBoundary],
    dur_sec: f64,
    grid_lock: GridLockKind,
) {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::units::Time;

    if boundaries.is_empty() {
        return;
    }

    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let Ok(mut format) = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    ) else {
        return;
    };
    let Some(track) = format.default_track(TrackType::Audio) else {
        return;
    };
    let track_id = track.id;
    let time_base = track.time_base;
    let Some(audio_params) = track.codec_params.as_ref().and_then(|cp| cp.audio()) else {
        return;
    };
    let sr = audio_params.sample_rate.unwrap_or(44_100).max(8_000);
    let Ok(mut decoder) = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
    else {
        return;
    };

    let mut sample_buf: Vec<f32> = Vec::new();
    let max_window_frames = ((sr as f64) * 1.35).round() as usize;

    for (idx_b, boundary) in boundaries.iter_mut().enumerate() {
        let approx = boundary.position_sec.clamp(0.0, dur_sec);
        let search_start = (approx - 0.58).max(0.0);
        let Some(seek_time) = Time::try_from_secs_f64(search_start) else {
            continue;
        };
        let Ok(seeked) = format.seek(
            SeekMode::Coarse,
            SeekTo::Time {
                time: seek_time,
                track_id: Some(track_id),
            },
        ) else {
            continue;
        };
        decoder.reset();

        let fallback_start_sec = time_base
            .and_then(|tb| tb.calc_time(seeked.actual_ts))
            .map(|t| t.as_secs_f64())
            .unwrap_or(search_start);

        let mut win_start_sec: Option<f64> = None;
        let mut mono: Vec<f32> = Vec::with_capacity(max_window_frames);

        while mono.len() < max_window_frames {
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) | Err(SymphoniaError::ResetRequired) | Err(_) => break,
            };
            if packet.track_id != track_id {
                continue;
            }
            let pkt_time_sec = time_base
                .and_then(|tb| tb.calc_time(packet.pts))
                .map(|t| t.as_secs_f64())
                .unwrap_or(fallback_start_sec);
            let decoded = match decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => break,
            };

            let ch = decoded.spec().channels().count().max(1);
            sample_buf.clear();
            decoded.copy_to_vec_interleaved(&mut sample_buf);
            let pkt_frames = sample_buf.len() / ch;
            let pkt_end_sec = pkt_time_sec + (pkt_frames as f64 / sr as f64);
            if pkt_end_sec < search_start - 0.02 {
                continue;
            }

            if win_start_sec.is_none() {
                win_start_sec = Some(pkt_time_sec);
            }
            for frame in sample_buf.chunks_exact(ch) {
                let mut sum = 0.0f32;
                for &s in frame {
                    sum += s;
                }
                mono.push(sum / ch as f32);
                if mono.len() >= max_window_frames {
                    break;
                }
            }
        }

        let Some(actual_start_sec) = win_start_sec else {
            continue;
        };
        if mono.len() < ((sr as usize) / 10) {
            continue;
        }

        if let Some(snapped) = find_transient_attack_foot_sec(
            &mono,
            sr,
            actual_start_sec,
            approx,
            boundary.kind,
            if idx_b > 0 { grid_lock } else { GridLockKind::None },
        ) {
            boundary.position_sec = ((snapped * 1000.0).round() / 1000.0).clamp(0.0, dur_sec);
        }
    }
}

fn find_transient_attack_foot_sec(
    pcm: &[f32],
    sr: u32,
    win_start_sec: f64,
    target_sec: f64,
    kind: TransitionKind,
    grid_lock: GridLockKind,
) -> Option<f64> {
    let hop = (sr / 1000).max(16) as usize; // ~1 ms resolution
    let n_ms = pcm.len() / hop;
    if n_ms < 80 {
        return None;
    }

    // Extract true sub-bass / kick body (< 145 Hz, 2-pole biquad) across the raw 1.35s PCM slice
    // so pre-drop snare fills, claps, or hi-hats can NEVER steal Beat 1 from the actual kick.
    let alpha_sub = (std::f32::consts::TAU * (145.0 / 0.6436) / sr as f32).clamp(0.002, 0.45);
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut sub_pcm = Vec::with_capacity(pcm.len());
    for &s in pcm {
        lp1 += alpha_sub * (s - lp1);
        lp2 += alpha_sub * (lp1 - lp2);
        sub_pcm.push(lp2);
    }

    let mut ms_peak = vec![0.0f32; n_ms];
    let mut ms_rms = vec![0.0f32; n_ms];
    let mut ms_sub_rms = vec![0.0f32; n_ms];
    let mut ms_snap = vec![0.0f32; n_ms];

    for m in 0..n_ms {
        let base = m * hop;
        let slice = &pcm[base..base + hop];
        let sub_slice = &sub_pcm[base..base + hop];
        let mut pk = 0.0f32;
        let mut sq = 0.0f32;
        let mut sub_sq = 0.0f32;
        let mut sn = 0.0f32;
        let mut prev = if base > 0 { pcm[base - 1] } else { slice[0] };
        for (&s, &sb) in slice.iter().zip(sub_slice.iter()) {
            let a = s.abs();
            if a > pk {
                pk = a;
            }
            sq += s * s;
            sub_sq += sb * sb;
            let diff = (s - prev).abs();
            if diff > sn {
                sn = diff;
            }
            prev = s;
        }
        ms_peak[m] = pk;
        ms_rms[m] = (sq / hop as f32).sqrt();
        ms_sub_rms[m] = (sub_sq / hop as f32).sqrt();
        ms_snap[m] = sn;
    }

    let sec_to_ms = |sec: f64| -> usize {
        (((sec - win_start_sec) * (sr as f64 / hop as f64)).round() as isize)
            .clamp(35, (n_ms.saturating_sub(42)) as isize) as usize
    };

    let (win_back, win_fwd) = match grid_lock {
        // User/DJ-software BeatGrid: micro-snap strictly ±18 ms so manual grid adjustments are respected.
        GridLockKind::DjSoftwareGrid => (0.018, 0.018),
        // Acoustic sub-bass BeatGrid: inspect strictly ±55 ms around the exact beat.
        GridLockKind::AcousticKickGrid => (0.055, 0.055),
        GridLockKind::None => match kind {
            TransitionKind::Drop | TransitionKind::ReentryDrop => (0.28, 0.58),
            TransitionKind::Entry => (0.28, 0.40),
            TransitionKind::Breakdown | TransitionKind::Outro => (0.30, 0.45),
        },
    };
    let m_lo = sec_to_ms(target_sec - win_back);
    let m_hi = sec_to_ms(target_sec + win_fwd);
    if m_hi <= m_lo + 4 {
        return None;
    }

    // Measure sub-kick sustain over [m..m+26ms] vs pre-hit [m-30ms..m] and click transient [m..m+5ms]
    let mut post_sub_26 = vec![0.0f32; n_ms];
    for m in 0..n_ms.saturating_sub(28) {
        post_sub_26[m] = mean_range(&ms_sub_rms, m, m + 26);
    }
    let max_sub_win = post_sub_26[m_lo..=m_hi].iter().copied().fold(0.0f32, f32::max);
    let max_rms_win = ms_rms[m_lo..=m_hi].iter().copied().fold(0.0f32, f32::max);

    // Kick-focused gating whenever strong low-end kicks are present in the bar edge (always true on drops)
    let has_real_kick = max_sub_win >= 0.045
        && (matches!(kind, TransitionKind::Drop | TransitionKind::ReentryDrop)
            || max_sub_win >= max_rms_win * 0.30);

    let mut score = vec![0.0f32; n_ms];
    let compute_window_scores = |score: &mut [f32], lo: usize, hi: usize| {
        for m in lo..=hi {
            let pre_r = mean_range(&ms_rms, m.saturating_sub(25), m.saturating_sub(2));
            let pre_sub = mean_range(&ms_sub_rms, m.saturating_sub(35), m.saturating_sub(3));
            let post_4 = mean_range(&ms_rms, m, (m + 5).min(n_ms));
            let rise_rms = (post_4 - pre_r).max(0.0);
            let rise_sub = (post_sub_26[m] - pre_sub).max(0.0);
            let impact_peak = (ms_peak[m].max(ms_peak[(m + 1).min(n_ms - 1)]) - pre_r).max(0.0);

            if has_real_kick {
                if post_sub_26[m] < max_sub_win * 0.55 {
                    score[m] = 0.0;
                    continue;
                }
                let kick_attack = rise_sub * 2.2 + post_sub_26[m] * 0.65;
                let transient_click = rise_rms * 1.1 + impact_peak * 0.55 + ms_snap[m] * 0.35;
                score[m] = kick_attack * (0.25 + transient_click);
            } else {
                score[m] = (rise_rms * 1.4 + impact_peak * 0.65)
                    * (0.35 + ms_snap[m] * 1.4)
                    * (0.30 + post_4 * 1.5);
            }
        }
    };

    compute_window_scores(&mut score, m_lo, m_hi);
    let mut active_lo = m_lo;
    let mut active_hi = m_hi;
    let mut max_score = score[active_lo..=active_hi].iter().copied().fold(0.0f32, f32::max);
    if grid_lock == GridLockKind::AcousticKickGrid && max_score < 0.002 {
        // Fallback slightly wider (±160 ms) only if the static acoustic BeatGrid missed a drifting live beat
        active_lo = sec_to_ms(target_sec - 0.16);
        active_hi = sec_to_ms(target_sec + 0.16);
        if active_hi > active_lo + 4 {
            compute_window_scores(&mut score, active_lo, active_hi);
            max_score = score[active_lo..=active_hi].iter().copied().fold(0.0f32, f32::max);
        }
    }
    if max_score < 0.002 {
        return None;
    }

    // Pick the FIRST genuine kick transient peak (>= 62% of window max) so Beat 1 wins over Beat 2
    let thresh = max_score * 0.62;
    let mut hit_ms = None;
    for m in active_lo..=active_hi {
        if score[m] >= thresh {
            let l_lo = m.saturating_sub(18).max(active_lo);
            let l_hi = (m + 18).min(active_hi);
            let mut peak_m = m;
            for k in l_lo..=l_hi {
                if score[k] > score[peak_m] {
                    peak_m = k;
                }
            }
            hit_ms = Some(peak_m);
            break;
        }
    }

    let peak_ms = hit_ms?;

    // Backtrack at exact PCM sample resolution (-18ms .. +10ms) to the rising foot of that kick click
    let center_sample = (peak_ms * hop).min(pcm.len().saturating_sub(1));
    let crest_lo = center_sample.saturating_sub((sr as usize * 8) / 1000);
    let crest_hi = (center_sample + (sr as usize * 12) / 1000).min(pcm.len() - 1);

    let mut s_max = center_sample;
    let mut amp_max = 0.0f32;
    for s in crest_lo..=crest_hi {
        let a = pcm[s].abs();
        if a > amp_max {
            amp_max = a;
            s_max = s;
        }
    }
    if amp_max < 0.015 {
        return None;
    }

    let lookback = (sr as usize * 22) / 1000;
    let foot_floor = amp_max * 0.14;
    let min_s = s_max.saturating_sub(lookback);
    let mut foot_s = s_max;

    while foot_s > min_s {
        let w_lo = foot_s.saturating_sub(4);
        let local_max = pcm[w_lo..=foot_s]
            .iter()
            .map(|x| x.abs())
            .fold(0.0f32, f32::max);
        if local_max <= foot_floor {
            while foot_s < s_max && pcm[foot_s].abs() < foot_floor * 0.65 {
                foot_s += 1;
            }
            break;
        }
        foot_s -= 1;
    }

    Some(win_start_sec + (foot_s as f64 / sr as f64))
}

fn merge_boundaries_with_cues(
    mut cues: Vec<StudioCuePoint>,
    boundaries: Vec<StructuralBoundary>,
    dur_sec: f64,
    cue_suffix: Option<&str>,
) -> (Vec<StudioCuePoint>, usize) {
    let mut used_slots: HashSet<u8> = cues.iter().map(|c| c.slot).collect();
    let mut occupied_positions: Vec<f64> = cues.iter().map(|c| c.position_sec).collect();
    let mut added = 0usize;

    for boundary in boundaries {
        let pos = (boundary.position_sec.clamp(0.0, dur_sec) * 1000.0).round() / 1000.0;
        if occupied_positions.iter().any(|&p| (p - pos).abs() < 2.5) {
            continue;
        }
        let Some(free_slot) = (0u8..8u8).find(|s| !used_slots.contains(s)) else {
            break;
        };
        used_slots.insert(free_slot);
        occupied_positions.push(pos);
        let letter = PAD_LETTERS[free_slot as usize];
        cues.push(StudioCuePoint {
            slot: free_slot,
            position_sec: pos,
            name: format_auto_cue_label(letter, cue_suffix),
            color: boundary.kind.color(free_slot).to_string(),
        });
        added += 1;
    }

    cues.sort_by_key(|c| c.slot);
    (cues, added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    use std::io::Write;
    use std::path::PathBuf;

    fn write_mono_16bit_wav(path: &Path, sr: u32, samples: &[i16]) {
        let data_bytes = (samples.len() * 2) as u32;
        let mut f = std::fs::File::create(path).expect("create test wav");
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        f.write_all(b"WAVE").unwrap();
        f.write_all(b"fmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&sr.to_le_bytes()).unwrap();
        f.write_all(&(sr * 2).to_le_bytes()).unwrap();
        f.write_all(&2u16.to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_bytes.to_le_bytes()).unwrap();
        for &s in samples {
            f.write_all(&s.to_le_bytes()).unwrap();
        }
    }

    fn write_extended_multi_drop_track_wav(name: &str) -> PathBuf {
        // 132-second synthetic 125 BPM extended track with ONE unified BeatGrid (0.480 s/beat)
        // matching real club phrasing + pre-drop clap fill trap 300ms before Drop 1:
        //   0.00..  1.28s : silence
        //   1.28.. 20.00s : intro hats/pad (pre-drop clap fill at 19.70..19.75s)
        //  20.00.. 44.00s : Drop 1 (50 beats @ 125 BPM)
        //  44.00.. 60.80s : Breakdown 1 (35 beats)
        //  60.80.. 80.00s : Drop 2 (40 beats)
        //  80.00.. 99.20s : Breakdown 2 (40 beats)
        //  99.20..118.40s : Drop 3 (40 beats)
        // 118.40..130.00s : Outro
        // 130.00..132.00s : silence
        let path =
            std::env::temp_dir().join(format!("dedupp_ext_{name}_{}.wav", std::process::id()));
        let sr = 44100u32;
        let total_secs = 132.0f32;
        let total_samples = (sr as f32 * total_secs) as usize;
        let beat_sec = 60.0f32 / 125.0f32; // 0.48000s exact

        let mut samples = Vec::with_capacity(total_samples);
        for i in 0..total_samples {
            let t = i as f32 / sr as f32;
            // Unified beat phase aligned to t = 20.000s (so 20.00, 44.00, 60.80, 80.00, 99.20, 118.40 are all exact beats!)
            let phase = (t - 20.0 + 40.0 * beat_sec) % beat_sec;
            let sample = if t < 1.28 || t >= 130.0 {
                0.0
            } else if t < 20.0 {
                let hat = if phase < 0.03 { 0.16 * (t * 4200.0 * TAU).sin() } else { 0.0 };
                let pre_clap = if (19.70..19.75).contains(&t) {
                    let cf = (-(t - 19.70) * 45.0).exp();
                    0.75 * cf * ((t - 19.70) * 3200.0 * TAU).sin()
                } else {
                    0.0
                };
                (hat + pre_clap + 0.12 * (t * 220.0 * TAU).sin()).clamp(-0.95, 0.95)
            } else if (20.0..44.0).contains(&t)
                || (60.8..80.0).contains(&t)
                || (99.2..118.4).contains(&t)
            {
                let kick_env = (-phase * 14.0).exp();
                let kick_freq = 55.0 + 70.0 * (-phase * 28.0).exp();
                let kick = 0.52 * kick_env * (phase * kick_freq * TAU).sin();
                let sub = 0.25 * (t * 60.0 * TAU).sin();
                let lead = 0.12 * (t * 440.0 * TAU).sin();
                (kick + sub + lead).clamp(-0.95, 0.95)
            } else if (44.0..60.8).contains(&t) || (80.0..99.2).contains(&t) {
                0.15 * (t * 330.0 * TAU).sin() + 0.08 * (t * 660.0 * TAU).sin()
            } else {
                let fade = ((130.0 - t) / 11.6).clamp(0.15, 1.0);
                let hat = if phase < 0.025 { 0.14 * (t * 3500.0 * TAU).sin() } else { 0.0 };
                (hat + 0.14 * (t * 220.0 * TAU).sin()) * fade
            };
            samples.push((sample * 32000.0) as i16);
        }
        write_mono_16bit_wav(&path, sr, &samples);
        path
    }

    #[test]
    fn test_auto_cues_adapts_dynamically_with_rekordbox_alphabet_a_to_h() {
        let wav_path = write_extended_multi_drop_track_wav("alphabet");

        let res = generate_auto_cues_for_file(&wav_path, Some(132.0), Some(125.0), &[], true, None);
        let _ = std::fs::remove_file(&wav_path);

        let names: Vec<&str> = res.cues.iter().map(|c| c.name.as_str()).collect();
        assert!(
            res.cues.len() >= 6 && res.cues.len() <= 8,
            "expected 6..8 dynamic cues, got {:?}",
            names
        );
        assert_eq!(res.cues[0].name, "A IA");
        assert_eq!(res.cues[1].name, "B IA");
        assert_eq!(res.cues[5].name, "F IA");

        for w in res.cues.windows(2) {
            assert!(
                w[1].position_sec > w[0].position_sec,
                "expected chronological timestamps, got {:?}",
                res.cues
            );
        }

        // First cue skips initial silence
        assert!((1.22..=1.35).contains(&res.cues[0].position_sec), "got intro {:?}", res.cues[0]);
        // Drops should lock cleanly on the unified 125 BPM BeatGrid within ±20ms (20.000, 60.800, 99.200)
        assert!(
            res.cues.iter().any(|c| (c.position_sec - 20.0).abs() <= 0.020),
            "Drop 1 should land within 20ms of 20.000s, got {:?}",
            res.cues
        );
        assert!(
            res.cues.iter().any(|c| (c.position_sec - 60.8).abs() <= 0.020),
            "Drop 2 should land within 20ms of 60.800s, got {:?}",
            res.cues
        );
        assert!(
            res.cues.iter().any(|c| (c.position_sec - 99.2).abs() <= 0.020),
            "Drop 3 should land within 20ms of 99.200s, got {:?}",
            res.cues
        );
        // Breakdown cues must mark the START of the breakdown (44.000 / 80.000), NOT the last kick of the drop
        assert!(
            res.cues.iter().any(|c| (c.position_sec - 44.0).abs() <= 0.12),
            "Break 1 should start near 44.000s (not 43.52s last kick), got {:?}",
            res.cues
        );
        assert!(
            res.cues.iter().any(|c| (c.position_sec - 80.0).abs() <= 0.12),
            "Break 2 should start near 80.000s, got {:?}",
            res.cues
        );
        assert_eq!(res.beat_grid_source.as_deref(), Some("ia"));
        assert!(!res.beat_grid.is_empty());
    }

    #[test]
    fn test_auto_cues_preserves_manual_user_cues_and_replaces_old_ai_cues() {
        let wav_path = write_extended_multi_drop_track_wav("preserve");

        let manual = vec![
            StudioCuePoint {
                slot: 1,
                position_sec: 20.0,
                name: "Mi Drop Manual".to_string(),
                color: "#e8590c".to_string(),
            },
            StudioCuePoint {
                slot: 0,
                position_sec: 1.28,
                name: "A DJ".to_string(),
                color: "#0c8599".to_string(),
            },
        ];

        let res = generate_auto_cues_for_file(
            &wav_path,
            Some(132.0),
            Some(125.0),
            &manual,
            true,
            Some("DJ"),
        );
        let _ = std::fs::remove_file(&wav_path);

        // Manual cue stays untouched in slot 1
        assert!(res.cues.iter().any(|c| c.slot == 1 && c.name == "Mi Drop Manual"));
        // Slot 0 regenerated as A DJ, slot 1 skipped so next free slot is C DJ (slot 2)
        assert!(res.cues.iter().any(|c| c.slot == 0 && c.name == "A DJ"));
        assert!(res.cues.iter().any(|c| c.slot == 2 && c.name == "C DJ"));
        assert!(!res
            .cues
            .iter()
            .any(|c| c.name != "Mi Drop Manual" && (c.position_sec - 20.0).abs() < 2.5));
    }

    #[test]
    fn test_auto_cues_empty_suffix_uses_bare_letters() {
        assert_eq!(format_auto_cue_label("A", Some("")), "A");
        assert_eq!(format_auto_cue_label("E", Some("  ")), "E");
        assert_eq!(format_auto_cue_label("C", Some("BOT")), "C BOT");
        assert!(is_ai_cue_name_for_suffix("C BOT", Some("BOT")));
        assert!(is_ai_cue_name_for_suffix("H", Some("")));
        assert!(!is_ai_cue_name_for_suffix("Vocal", Some("BOT")));
    }

    #[test]
    fn test_auto_cues_respects_user_dj_beatgrid_override() {
        let wav_path = write_extended_multi_drop_track_wav("dj_grid");
        // User shifted their BeatGrid in Rekordbox/Engine/Serato to start at 0.120s (125 BPM, 0.480s/beat).
        // The first BeatGrid tick inside Drop 1 (>= 20.000s) is 0.120 + 42 * 0.480 = 20.280s.
        let dj_grid = vec![BeatGridMarker {
            position_sec: 0.120,
            bpm: 125.0,
            beat_number: 1,
        }];
        let res = generate_auto_cues_for_file_with_beatgrid(
            &wav_path,
            Some(132.0),
            Some(125.0),
            &[],
            true,
            None,
            Some(&dj_grid),
        );
        let _ = std::fs::remove_file(&wav_path);

        assert!(
            res.cues.iter().any(|c| (c.position_sec - 20.280).abs() <= 0.020),
            "Drop 1 should honor user DJ BeatGrid tick at 20.280s (±20ms), got {:?}",
            res.cues
        );
        assert_eq!(res.beat_grid_source.as_deref(), Some("dj"));
        assert_eq!(res.beat_grid, dj_grid);
    }

    #[test]
    fn test_preanalyze_beatgrids_batch_detects_pcm_grid_and_preserves_dj_grid() {
        let wav_path = write_extended_multi_drop_track_wav("preanalyze");
        let existing_dj = vec![BeatGridMarker {
            position_sec: 0.120,
            bpm: 125.0,
            beat_number: 1,
        }];
        let res = preanalyze_beatgrids_batch(
            &[
                PreanalyzeGridInput {
                    track_id: "pcm".into(),
                    title: "PCM Track".into(),
                    abs_path: Some(wav_path.clone()),
                    duration_sec: 132,
                    bpm: 0.0,
                    beat_grid: Vec::new(),
                },
                PreanalyzeGridInput {
                    track_id: "dj".into(),
                    title: "DJ Grid Track".into(),
                    abs_path: Some(wav_path.clone()),
                    duration_sec: 132,
                    bpm: 125.0,
                    beat_grid: existing_dj.clone(),
                },
            ],
            None,
            |_, _, _| {},
        )
        .expect("preanalyze batch should succeed");
        let _ = std::fs::remove_file(&wav_path);

        assert_eq!(res.len(), 2);
        assert_eq!(res[0].beat_grid_source.as_deref(), Some("ia"));
        assert!(!res[0].beat_grid.is_empty());
        assert!((res[0].detected_bpm.unwrap_or(0.0) - 125.0).abs() <= 0.6);

        assert_eq!(res[1].beat_grid_source.as_deref(), Some("dj"));
        assert_eq!(res[1].beat_grid, existing_dj);
    }
}
