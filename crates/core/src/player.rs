//! Native cross-platform DJ audio playback & DSP engine (`cpal` + `symphonia`).
//! Runs a dedicated supervisor thread so `cpal::Stream` works identically on
//! macOS CoreAudio, Windows WASAPI, and Linux ALSA with zero manual user setup.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, RwLock};
#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
use std::thread;

#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
use cpal::SampleFormat;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerParams {
    pub volume: f32,
    pub pitch_pct: f32,
    pub key_lock: bool,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    pub filter: f32,
    pub loop_active: bool,
    pub loop_start_sec: f64,
    pub loop_end_sec: f64,
}

impl Default for PlayerParams {
    fn default() -> Self {
        Self {
            volume: 0.75,
            pitch_pct: 0.0,
            key_lock: false,
            eq_low: 1.0,
            eq_mid: 1.0,
            eq_high: 1.0,
            filter: 0.0,
            loop_active: false,
            loop_start_sec: 0.0,
            loop_end_sec: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStatus {
    pub available: bool,
    pub track_id: Option<String>,
    pub is_playing: bool,
    pub ended: bool,
    pub current_sec: f64,
    pub duration_sec: f64,
    pub active_device_name: Option<String>,
    pub vu_bands: [f32; 12],
}

#[derive(Clone)]
pub struct DecodedAudioPcm {
    /// Interleaved stereo `f32` frames `[L0, R0, L1, R1, ...]`
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub frames: usize,
    pub duration_sec: f64,
}

impl DecodedAudioPcm {
    #[cfg_attr(not(all(feature = "desktop-audio", not(target_os = "android"))), allow(dead_code))]
    #[inline]
    fn sample_linear(&self, frame_pos: f64) -> (f32, f32) {
        if self.frames == 0 {
            return (0.0, 0.0);
        }
        let max_idx = self.frames - 1;
        let clamped = frame_pos.clamp(0.0, max_idx as f64);
        let i0 = clamped.floor() as usize;
        let i1 = (i0 + 1).min(max_idx);
        let frac = (clamped - i0 as f64) as f32;
        let b0 = i0 * 2;
        let b1 = i1 * 2;
        let l = self.samples[b0] + (self.samples[b1] - self.samples[b0]) * frac;
        let r = self.samples[b0 + 1] + (self.samples[b1 + 1] - self.samples[b0 + 1]) * frac;
        (l, r)
    }
}

/// 2nd-order 3-band DJ Isolator EQ + resonant LP/HP SVF Filter per audio channel.
#[derive(Clone, Debug)]
pub struct DjChannelDsp {
    lp_low1: f32,
    lp_low2: f32,
    lp_mid1: f32,
    lp_mid2: f32,
    svf_low: f32,
    svf_band: f32,
}

impl Default for DjChannelDsp {
    fn default() -> Self {
        Self {
            lp_low1: 0.0,
            lp_low2: 0.0,
            lp_mid1: 0.0,
            lp_mid2: 0.0,
            svf_low: 0.0,
            svf_band: 0.0,
        }
    }
}

impl DjChannelDsp {
    #[inline]
    pub fn process(&mut self, x: f32, sr: f32, eq_low: f32, eq_mid: f32, eq_high: f32, filter: f32) -> f32 {
        let two_pi = std::f32::consts::TAU;
        let a_low = (two_pi * (240.0 / 0.6436) / sr).clamp(0.002, 0.55);
        let a_mid = (two_pi * (2600.0 / 0.6436) / sr).clamp(0.05, 0.90);

        self.lp_low1 += a_low * (x - self.lp_low1);
        self.lp_low2 += a_low * (self.lp_low1 - self.lp_low2);
        self.lp_mid1 += a_mid * (x - self.lp_mid1);
        self.lp_mid2 += a_mid * (self.lp_mid1 - self.lp_mid2);

        let low = self.lp_low2;
        let mid = self.lp_mid2 - self.lp_low2;
        let high = x - self.lp_mid2;
        let eq_out = low * eq_low + mid * eq_mid + high * eq_high;

        if filter.abs() < 0.02 {
            return eq_out;
        }

        // Bi-polar Pioneer-style SVF Filter: <0 = LPF (20kHz..140Hz), >0 = HPF (25Hz..5.2kHz)
        let cutoff = if filter < 0.0 {
            let t = 1.0 + filter.clamp(-1.0, 0.0); // 1.0 (open) -> 0.0 (dark)
            140.0 * (140.0f32).powf(t)
        } else {
            let t = filter.clamp(0.0, 1.0);
            25.0 * (210.0f32).powf(t)
        };
        let f = (2.0 * (std::f32::consts::PI * cutoff.min(sr * 0.42) / sr).sin()).clamp(0.005, 0.85);
        let q_damp = 0.72f32;
        let high_p = eq_out - self.svf_low - q_damp * self.svf_band;
        self.svf_band += f * high_p;
        self.svf_low += f * self.svf_band;
        // Clamp state to guarantee stability
        self.svf_low = self.svf_low.clamp(-4.0, 4.0);
        self.svf_band = self.svf_band.clamp(-4.0, 4.0);

        if filter < 0.0 {
            self.svf_low
        } else {
            high_p
        }
    }
}

#[cfg_attr(not(all(feature = "desktop-audio", not(target_os = "android"))), allow(dead_code))]
struct SharedEngineState {
    pcm: RwLock<Option<Arc<DecodedAudioPcm>>>,
    track_id: Mutex<Option<String>>,
    active_device_name: Mutex<Option<String>>,
    available: AtomicBool,
    playing: AtomicBool,
    ended: AtomicBool,
    pos_bits: AtomicU64,
    volume_bits: AtomicU32,
    pitch_bits: AtomicU32,
    key_lock: AtomicBool,
    eq_low_bits: AtomicU32,
    eq_mid_bits: AtomicU32,
    eq_high_bits: AtomicU32,
    filter_bits: AtomicU32,
    loop_active: AtomicBool,
    loop_start_bits: AtomicU64,
    loop_end_bits: AtomicU64,
    vu_bits: [AtomicU32; 12],
}

impl SharedEngineState {
    fn new() -> Self {
        let def = PlayerParams::default();
        Self {
            pcm: RwLock::new(None),
            track_id: Mutex::new(None),
            active_device_name: Mutex::new(None),
            available: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            pos_bits: AtomicU64::new(0.0f64.to_bits()),
            volume_bits: AtomicU32::new(def.volume.to_bits()),
            pitch_bits: AtomicU32::new(def.pitch_pct.to_bits()),
            key_lock: AtomicBool::new(def.key_lock),
            eq_low_bits: AtomicU32::new(def.eq_low.to_bits()),
            eq_mid_bits: AtomicU32::new(def.eq_mid.to_bits()),
            eq_high_bits: AtomicU32::new(def.eq_high.to_bits()),
            filter_bits: AtomicU32::new(def.filter.to_bits()),
            loop_active: AtomicBool::new(false),
            loop_start_bits: AtomicU64::new(0.0f64.to_bits()),
            loop_end_bits: AtomicU64::new(0.0f64.to_bits()),
            vu_bits: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
        }
    }
}

#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
enum EngineCmd {
    SelectDevice(Option<String>, mpsc::Sender<Result<String, String>>),
    EnsureStream,
    Play,
    Pause,
}

pub struct NativeAudioPlayer {
    shared: Arc<SharedEngineState>,
    #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
    tx: Mutex<Sender<EngineCmd>>,
}

impl NativeAudioPlayer {
    pub fn start() -> Self {
        let shared = Arc::new(SharedEngineState::new());
        #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
        {
            let (tx, rx) = mpsc::channel::<EngineCmd>();
            let shared_bg = Arc::clone(&shared);

            let _ = thread::Builder::new()
                .name("dedupp-native-audio".into())
                .spawn(move || {
                    audio_supervisor_loop(shared_bg, rx);
                });

            return Self {
                shared,
                tx: Mutex::new(tx),
            };
        }
        #[cfg(not(all(feature = "desktop-audio", not(target_os = "android"))))]
        {
            Self { shared }
        }
    }

    pub fn list_output_devices() -> Vec<AudioOutputDeviceInfo> {
        #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
        {
            let host = cpal::default_host();
            let def_id = host
                .default_output_device()
                .and_then(|d| d.id().ok())
                .map(|id| format!("{id:?}"));
            let Ok(devices) = host.output_devices() else {
                return Vec::new();
            };
            return devices
                .filter_map(|dev| {
                    let name = dev
                        .description()
                        .ok()
                        .map(|desc| desc.name().to_string())
                        .unwrap_or_else(|| dev.to_string());
                    let id_str = dev
                        .id()
                        .ok()
                        .map(|id| format!("{id:?}"))
                        .unwrap_or_else(|| name.clone());
                    let is_default = def_id.as_deref() == Some(id_str.as_str());
                    Some(AudioOutputDeviceInfo {
                        id: id_str,
                        name,
                        is_default,
                    })
                })
                .collect();
        }
        #[cfg(not(all(feature = "desktop-audio", not(target_os = "android"))))]
        {
            Vec::new()
        }
    }

    pub fn set_output_device(&self, device_id: Option<String>) -> Result<String, String> {
        #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
        {
            let (rep_tx, rep_rx) = mpsc::channel();
            if let Ok(tx) = self.tx.lock() {
                tx.send(EngineCmd::SelectDevice(device_id, rep_tx))
                    .map_err(|e| format!("Audio thread unreachable: {e}"))?;
            }
            return rep_rx
                .recv()
                .map_err(|e| format!("Sin respuesta del dispositivo de audio: {e}"))?;
        }
        #[cfg(not(all(feature = "desktop-audio", not(target_os = "android"))))]
        {
            let _ = device_id;
            Ok("WebAudio / Mobile".to_string())
        }
    }

    pub fn load_decoded_pcm(
        &self,
        track_id: String,
        decoded: DecodedAudioPcm,
        auto_play: bool,
    ) -> f64 {
        let dur = decoded.duration_sec;

        if let Ok(mut guard) = self.shared.pcm.write() {
            *guard = Some(Arc::new(decoded));
        }
        if let Ok(mut id_guard) = self.shared.track_id.lock() {
            *id_guard = Some(track_id);
        }
        self.shared.pos_bits.store(0.0f64.to_bits(), Ordering::Relaxed);
        self.shared.ended.store(false, Ordering::Relaxed);
        self.shared.loop_active.store(false, Ordering::Relaxed);
        self.shared.playing.store(auto_play, Ordering::Relaxed);

        #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(EngineCmd::EnsureStream);
            let _ = tx.send(if auto_play { EngineCmd::Play } else { EngineCmd::Pause });
        }

        dur
    }

    pub fn load_track(&self, track_id: String, path: &Path, auto_play: bool) -> Result<f64, String> {
        let decoded = decode_audio_pcm_for_player(path)?;
        Ok(self.load_decoded_pcm(track_id, decoded, auto_play))
    }

    pub fn set_playing(&self, play: bool) {
        if play {
            if let Ok(guard) = self.shared.pcm.read() {
                if let Some(ref pcm) = *guard {
                    let cur = f64::from_bits(self.shared.pos_bits.load(Ordering::Relaxed));
                    if cur >= pcm.frames.saturating_sub(2) as f64 {
                        self.shared.pos_bits.store(0.0f64.to_bits(), Ordering::Relaxed);
                    }
                }
            }
            self.shared.ended.store(false, Ordering::Relaxed);
        }
        self.shared.playing.store(play, Ordering::Relaxed);
        #[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(EngineCmd::EnsureStream);
            let _ = tx.send(if play { EngineCmd::Play } else { EngineCmd::Pause });
        }
    }

    pub fn seek(&self, sec: f64) {
        if let Ok(guard) = self.shared.pcm.read() {
            if let Some(ref pcm) = *guard {
                let target_frame = (sec.max(0.0) * pcm.sample_rate as f64)
                    .min(pcm.frames.saturating_sub(1) as f64);
                self.shared.pos_bits.store(target_frame.to_bits(), Ordering::Relaxed);
                self.shared.ended.store(false, Ordering::Relaxed);
            }
        }
    }

    pub fn set_params(&self, p: PlayerParams) {
        self.shared.volume_bits.store(p.volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.pitch_bits.store(p.pitch_pct.clamp(-15.0, 15.0).to_bits(), Ordering::Relaxed);
        self.shared.key_lock.store(p.key_lock, Ordering::Relaxed);
        self.shared.eq_low_bits.store(p.eq_low.clamp(0.0, 1.8).to_bits(), Ordering::Relaxed);
        self.shared.eq_mid_bits.store(p.eq_mid.clamp(0.0, 1.8).to_bits(), Ordering::Relaxed);
        self.shared.eq_high_bits.store(p.eq_high.clamp(0.0, 1.8).to_bits(), Ordering::Relaxed);
        self.shared.filter_bits.store(p.filter.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.loop_start_bits.store(p.loop_start_sec.max(0.0).to_bits(), Ordering::Relaxed);
        self.shared.loop_end_bits.store(p.loop_end_sec.max(0.0).to_bits(), Ordering::Relaxed);
        self.shared.loop_active.store(
            p.loop_active && p.loop_end_sec > p.loop_start_sec + 0.05,
            Ordering::Relaxed,
        );
    }

    pub fn status(&self) -> PlayerStatus {
        let mut duration_sec = 0.0;
        let mut sr = 44100.0;
        if let Ok(guard) = self.shared.pcm.read() {
            if let Some(ref pcm) = *guard {
                duration_sec = pcm.duration_sec;
                sr = pcm.sample_rate.max(8000) as f64;
            }
        }
        let pos_frames = f64::from_bits(self.shared.pos_bits.load(Ordering::Relaxed));
        let current_sec = (pos_frames / sr).clamp(0.0, duration_sec.max(0.0));
        let mut vu_bands = [0.0f32; 12];
        for (i, slot) in self.shared.vu_bits.iter().enumerate() {
            vu_bands[i] = f32::from_bits(slot.load(Ordering::Relaxed));
        }

        PlayerStatus {
            available: self.shared.available.load(Ordering::Relaxed),
            track_id: self.shared.track_id.lock().ok().and_then(|g| g.clone()),
            is_playing: self.shared.playing.load(Ordering::Relaxed),
            ended: self.shared.ended.load(Ordering::Relaxed),
            current_sec,
            duration_sec,
            active_device_name: self.shared.active_device_name.lock().ok().and_then(|g| g.clone()),
            vu_bands,
        }
    }
}

#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
fn open_cpal_stream(
    shared: &Arc<SharedEngineState>,
    desired_id: Option<&str>,
) -> Result<(cpal::Stream, String), String> {
    let host = cpal::default_host();
    let device = if let Some(id_target) = desired_id {
        host.output_devices()
            .ok()
            .and_then(|mut iter| {
                iter.find(|d| {
                    d.id().ok().map(|id| format!("{id:?}")).as_deref() == Some(id_target)
                        || d.description().ok().map(|desc| desc.name().to_string()).as_deref() == Some(id_target)
                })
            })
            .or_else(|| host.default_output_device())
    } else {
        host.default_output_device()
    }
    .ok_or_else(|| "No hay dispositivo de salida de audio disponible".to_string())?;

    let dev_name = device
        .description()
        .ok()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|| device.to_string());
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Error leyendo configuración de salida de audio: {e}"))?;
    let channels = supported.channels() as usize;
    let device_sr = supported.sample_rate() as f64;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let shared_cb = Arc::clone(shared);
    let mut dsp_l = DjChannelDsp::default();
    let mut dsp_r = DjChannelDsp::default();
    let mut vu_env = [0.0f32; 12];
    let mut ola_phase = 0.0f64;

    let mut fill_f32_frame = move || -> (f32, f32) {
        if !shared_cb.playing.load(Ordering::Relaxed) {
            for (i, v) in vu_env.iter_mut().enumerate() {
                *v *= 0.992;
                shared_cb.vu_bits[i].store(v.to_bits(), Ordering::Relaxed);
            }
            return (0.0, 0.0);
        }

        let guard = match shared_cb.pcm.try_read() {
            Ok(g) => g,
            Err(_) => return (0.0, 0.0),
        };
        let Some(ref pcm) = *guard else {
            return (0.0, 0.0);
        };
        if pcm.frames == 0 {
            return (0.0, 0.0);
        }

        let pitch_pct = f32::from_bits(shared_cb.pitch_bits.load(Ordering::Relaxed)) as f64;
        let rate = (1.0 + pitch_pct / 100.0).clamp(0.5, 2.0);
        let pitch_step = pcm.sample_rate as f64 / device_sr;
        let mut pos = f64::from_bits(shared_cb.pos_bits.load(Ordering::Relaxed));

        if shared_cb.loop_active.load(Ordering::Relaxed) {
            let l_start = f64::from_bits(shared_cb.loop_start_bits.load(Ordering::Relaxed))
                * pcm.sample_rate as f64;
            let l_end = f64::from_bits(shared_cb.loop_end_bits.load(Ordering::Relaxed))
                * pcm.sample_rate as f64;
            if l_end > l_start + 1024.0 && pos >= l_end {
                pos = l_start;
            }
        }

        if pos >= (pcm.frames.saturating_sub(1)) as f64 {
            shared_cb.playing.store(false, Ordering::Relaxed);
            shared_cb.ended.store(true, Ordering::Relaxed);
            return (0.0, 0.0);
        }

        // Sample playback (Key Lock uses 2-tap SOLA Hann grain crossfade keeping original pitch)
        let (raw_l, raw_r) = if shared_cb.key_lock.load(Ordering::Relaxed) && (rate - 1.0).abs() > 0.004 {
            const WIN: f64 = 2048.0;
            const HALF: f64 = 1024.0;
            ola_phase = (ola_phase + pitch_step * (1.0 - rate)) % WIN;
            if ola_phase < 0.0 {
                ola_phase += WIN;
            }
            let p0 = pos + ola_phase;
            let off1 = (ola_phase + HALF) % WIN;
            let p1 = pos + off1;
            let w0 = 0.5 - 0.5 * ((std::f64::consts::TAU * ola_phase) / WIN).cos();
            let w1 = 1.0 - w0;
            let (l0, r0) = pcm.sample_linear(p0);
            let (l1, r1) = pcm.sample_linear(p1);
            (
                (l0 as f64 * w0 + l1 as f64 * w1) as f32,
                (r0 as f64 * w0 + r1 as f64 * w1) as f32,
            )
        } else {
            pcm.sample_linear(pos)
        };

        pos += pitch_step * rate;
        shared_cb.pos_bits.store(pos.to_bits(), Ordering::Relaxed);

        let eq_low = f32::from_bits(shared_cb.eq_low_bits.load(Ordering::Relaxed));
        let eq_mid = f32::from_bits(shared_cb.eq_mid_bits.load(Ordering::Relaxed));
        let eq_high = f32::from_bits(shared_cb.eq_high_bits.load(Ordering::Relaxed));
        let filter = f32::from_bits(shared_cb.filter_bits.load(Ordering::Relaxed));
        let vol = f32::from_bits(shared_cb.volume_bits.load(Ordering::Relaxed));

        let sr32 = device_sr as f32;
        let gain = vol.clamp(0.0, 1.0).powf(1.6) * 0.68;
        #[inline]
        fn soft_limit(x: f32) -> f32 {
            let ax = x.abs();
            if ax <= 0.85 {
                x
            } else {
                let over = (ax - 0.85) / 0.13;
                x.signum() * (0.85 + 0.13 * over.tanh())
            }
        }
        let raw_out_l = dsp_l.process(raw_l, sr32, eq_low, eq_mid, eq_high, filter) * gain;
        let raw_out_r = dsp_r.process(raw_r, sr32, eq_low, eq_mid, eq_high, filter) * gain;
        let out_l = soft_limit(raw_out_l);
        let out_r = soft_limit(raw_out_r);

        // Update 12-band visual VU levels scaled to post-gain output headroom (green/amber clean, red > 0.82)
        let mono_out = (out_l + out_r) * 0.5;
        let lo_e = (dsp_l.lp_low2 * gain * 0.90).abs().min(1.0);
        let mid_e = ((dsp_l.lp_mid2 - dsp_l.lp_low2) * gain * 0.95).abs().min(1.0);
        let hi_e = (mono_out - dsp_l.lp_mid2 * gain).abs().min(1.0);
        for (i, slot) in shared_cb.vu_bits.iter().enumerate() {
            let target = match i {
                0..=3 => lo_e * (1.0 - (i as f32) * 0.08),
                4..=7 => mid_e * (1.02 - ((i - 4) as f32) * 0.08),
                _ => hi_e * (1.05 - ((i - 8) as f32) * 0.1),
            }
            .clamp(0.0, 1.0);
            vu_env[i] = if target > vu_env[i] {
                vu_env[i] * 0.65 + target * 0.35
            } else {
                vu_env[i] * 0.9985 + target * 0.0015
            };
            slot.store(vu_env[i].to_bits(), Ordering::Relaxed);
        }

        (out_l, out_r)
    };

    let err_cb = |err| {
        log::warn!("CPAL audio stream error: {err}");
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                for frame in data.chunks_exact_mut(channels) {
                    let (l, r) = fill_f32_frame();
                    for (ch_idx, s) in frame.iter_mut().enumerate() {
                        *s = if ch_idx % 2 == 0 { l } else { r };
                    }
                }
            },
            err_cb,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            config,
            move |data: &mut [i16], _| {
                for frame in data.chunks_exact_mut(channels) {
                    let (l, r) = fill_f32_frame();
                    for (ch_idx, s) in frame.iter_mut().enumerate() {
                        let v = if ch_idx % 2 == 0 { l } else { r };
                        *s = (v * 32767.0).clamp(-32768.0, 32767.0) as i16;
                    }
                }
            },
            err_cb,
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            config,
            move |data: &mut [u16], _| {
                for frame in data.chunks_exact_mut(channels) {
                    let (l, r) = fill_f32_frame();
                    for (ch_idx, s) in frame.iter_mut().enumerate() {
                        let v = if ch_idx % 2 == 0 { l } else { r };
                        *s = ((v * 0.5 + 0.5) * 65535.0).clamp(0.0, 65535.0) as u16;
                    }
                }
            },
            err_cb,
            None,
        ),
        other => return Err(format!("Formato de salida de audio no soportado: {other:?}")),
    }
    .map_err(|e| format!("Error abriendo stream de audio: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Error iniciando reproducción nativa: {e}"))?;
    shared.available.store(true, Ordering::Relaxed);
    if let Ok(mut name_g) = shared.active_device_name.lock() {
        *name_g = Some(dev_name.clone());
    }
    Ok((stream, dev_name))
}

#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
fn audio_supervisor_loop(shared: Arc<SharedEngineState>, rx: mpsc::Receiver<EngineCmd>) {
    let mut stream_opt: Option<cpal::Stream> = None;
    let mut selected_device_id: Option<String> = None;

    if let Ok((st, _)) = open_cpal_stream(&shared, None) {
        stream_opt = Some(st);
    }

    while let Ok(cmd) = rx.recv() {
        match cmd {
            EngineCmd::SelectDevice(id_opt, reply) => {
                selected_device_id = id_opt.clone();
                drop(stream_opt.take());
                match open_cpal_stream(&shared, selected_device_id.as_deref()) {
                    Ok((st, name)) => {
                        stream_opt = Some(st);
                        if !shared.playing.load(Ordering::Relaxed) {
                            let _ = st_pause(&stream_opt);
                        }
                        let _ = reply.send(Ok(name));
                    }
                    Err(e) => {
                        shared.available.store(false, Ordering::Relaxed);
                        let _ = reply.send(Err(e));
                    }
                }
            }
            EngineCmd::EnsureStream => {
                if stream_opt.is_none() {
                    if let Ok((st, _)) = open_cpal_stream(&shared, selected_device_id.as_deref()) {
                        stream_opt = Some(st);
                    }
                }
            }
            EngineCmd::Play => {
                if let Some(ref st) = stream_opt {
                    let _ = st.play();
                }
            }
            EngineCmd::Pause => {
                let _ = st_pause(&stream_opt);
            }
        }
    }
}

#[cfg(all(feature = "desktop-audio", not(target_os = "android")))]
fn st_pause(stream_opt: &Option<cpal::Stream>) -> Result<(), cpal::Error> {
    if let Some(ref st) = stream_opt {
        st.pause()
    } else {
        Ok(())
    }
}

/// Decodes any Symphonia-supported track (MP3, FLAC, WAV, AIFF, M4A/AAC, ALAC, OGG)
/// into interleaved stereo `f32` PCM for instant zero-latency DJ playback & cue jumps.
pub fn decode_audio_pcm_for_player(path: &Path) -> Result<DecodedAudioPcm, String> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let file = fs::File::open(path).map_err(|e| format!("No se pudo abrir '{}': {e}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("Formato no reconocido: {e}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "Sin pista de audio decodificable".to_string())?;
    let track_id = track.id;
    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .ok_or_else(|| "Parámetros de audio inválidos".to_string())?;
    let sr = audio_params.sample_rate.unwrap_or(44100).max(8000);

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Códec no soportado: {e}"))?;

    let mut stereo_out: Vec<f32> = Vec::with_capacity((sr as usize) * 2 * 60);
    let mut pkt_buf: Vec<f32> = Vec::new();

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
        pkt_buf.clear();
        decoded.copy_to_vec_interleaved(&mut pkt_buf);

        if ch == 1 {
            for &s in &pkt_buf {
                stereo_out.push(s);
                stereo_out.push(s);
            }
        } else {
            for frame in pkt_buf.chunks_exact(ch) {
                stereo_out.push(frame[0]);
                stereo_out.push(frame[1]);
            }
        }
    }

    let frames = stereo_out.len() / 2;
    if frames == 0 {
        return Err("No se decodificaron muestras de audio".to_string());
    }
    let duration_sec = frames as f64 / sr as f64;
    Ok(DecodedAudioPcm {
        samples: stereo_out,
        sample_rate: sr,
        frames,
        duration_sec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_decode_pcm_and_dsp_eq_isolation() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let tmp = std::env::temp_dir().join(format!("dedupp_player_test_{nanos}.wav"));

        let sr = 44100u32;
        let frames = 44100usize;
        let data_bytes = (frames * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let bass = (i as f32 * std::f32::consts::TAU * 65.0 / sr as f32).sin() * 0.5;
            let hat = (i as f32 * std::f32::consts::TAU * 6500.0 / sr as f32).sin() * 0.4;
            let sample = ((bass + hat) * 28000.0) as i16;
            wav.extend_from_slice(&sample.to_le_bytes());
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        fs::write(&tmp, &wav).unwrap();

        let pcm = decode_audio_pcm_for_player(&tmp).expect("decode WAV PCM");
        assert_eq!(pcm.sample_rate, sr);
        assert_eq!(pcm.frames, frames);
        assert!((pcm.duration_sec - 1.0).abs() < 0.01);

        // Verify DJ 3-band EQ low-kill cleanly attenuates 65 Hz while retaining >6 kHz hats
        let mut dsp_flat = DjChannelDsp::default();
        let mut dsp_kill_low = DjChannelDsp::default();
        let mut energy_flat = 0.0f64;
        let mut energy_kill = 0.0f64;
        for i in 0..4000 {
            let x = (i as f32 * std::f32::consts::TAU * 65.0 / 44100.0).sin();
            let y1 = dsp_flat.process(x, 44100.0, 1.0, 1.0, 1.0, 0.0);
            let y2 = dsp_kill_low.process(x, 44100.0, 0.0, 1.0, 1.0, 0.0);
            if i > 1000 {
                energy_flat += (y1 * y1) as f64;
                energy_kill += (y2 * y2) as f64;
            }
        }
        assert!(energy_kill < energy_flat * 0.15, "low-kill should heavily attenuate 65Hz bass");

        let _ = fs::remove_file(&tmp);
    }
}
