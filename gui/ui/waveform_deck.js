// VFD Fluorescent Audio Preview Deck for Dedupp Playlist Studio
// Connects to Tauri's loopback Range HTTP audio server (`get_track_preview_data_cmd`),
// renders real-time waveform scrubber, FFT/VU LED spectrum, spinning cassette reels,
// pitch-adjusted BPM readout, 8 interactive Hot Cue Pads, and Auto-Mix transitions.

export const HOT_CUE_COLORS = [
  '#e8590c',
  '#0b7285',
  '#2b8a3e',
  '#d97706',
  '#c92a2a',
  '#6741d9',
  '#0c8599',
  '#e64980',
];

function dt(key, vars) {
  return window.DeduppI18n ? window.DeduppI18n.t(key, vars) : key;
}

export function isEnergyCueName(name) {
  const trimmed = String(name || '').trim();
  if (!trimmed) return false;
  return /^energy(?:\s*:?\s*\d+)?$/i.test(trimmed);
}

export const AI_SPARKLES_ICON_SVG = `<span class="ai-cue-mark" aria-hidden="true"><span class="ai-cue-word">CUE</span><svg class="ai-cue-stars" width="10" height="10" viewBox="0 0 24 24" fill="currentColor"><path d="M10 4C10.6 9.4 12.6 11.4 18 12C12.6 12.6 10.6 14.6 10 20C9.4 14.6 7.4 12.6 2 12C7.4 11.4 9.4 9.4 10 4Z"></path><path d="M18.5 1.5C18.85 3.65 19.85 4.65 22 5C19.85 5.35 18.85 6.35 18.5 8.5C18.15 6.35 17.15 5.35 15 5C17.15 4.65 18.15 3.65 18.5 1.5Z"></path><path d="M17.5 15.5C17.75 17.55 18.45 18.25 20.5 18.5C18.45 18.75 17.75 19.45 17.5 21.5C17.25 19.45 16.55 18.75 14.5 18.5C16.55 18.25 17.25 17.55 17.5 15.5Z"></path></svg></span>`;

export class WaveformDeckController {
  constructor(invokeFn, options = {}) {
    this.invoke = invokeFn;
    this.onTrackChange = options.onTrackChange || (() => {});
    this.onCuesChange = options.onCuesChange || options.onTrackChange || (() => {});
    this.onGridChange = options.onGridChange || this.onCuesChange || (() => {});
    this.onAiCuesGenerated = options.onAiCuesGenerated || (() => {});
    this.onAudioError = options.onAudioError || (() => {});
    this.getPlaylist = options.getPlaylist || (() => []);
    this.getUsbRoot = options.getUsbRoot || (() => null);

    this.audio = new Audio();
    this.audio.crossOrigin = 'anonymous';
    this.audio.preload = 'metadata';
    this.audio.volume = 0.9;

    this.currentTrack = null;
    this.peaks = new Array(128).fill(0.25);
    this.waveform = null;
    this.zoom = 1;
    this.artworkDataUrl = null;
    this.pitchPct = 0;
    this.autoMix = false;
    this.isPlaying = false;
    this.hoverRatio = null;
    this.hoverY = null;
    this.hoverCueSlot = null;
    this.draggingCueSlot = null;
    this.justDraggedCue = false;
    this.editingCueSlot = null;

    this.audioCtx = null;
    this.analyser = null;
    this.sourceNode = null;
    this.freqData = null;
    this.rafId = null;
    this.reelAngle = 0;

    // Native CoreAudio/CPAL engine state (auto-fallback to HTML5 <audio> if unavailable)
    this.nativeMode = false;
    this.nativeCurrentSec = 0;
    this.nativeDurationSec = 0;
    this.nativeVuBands = new Array(12).fill(0);
    this.volume = 0.75;
    this.keyLock = false;
    this.eqLow = 1.0;
    this.eqMid = 1.0;
    this.eqHigh = 1.0;
    this.filter = 0.0;
    this.loopActive = false;
    this.loopStartSec = 0;
    this.loopEndSec = 0;
    this._statusInFlight = false;
    this._lastStatusPollMs = 0;
    this._lastTickMs = 0;

    this.els = {};
    this._bound = false;
  }

  mount() {
    this.els = {
      deck: document.getElementById('studio-vfd-deck'),
      artwork: document.getElementById('vfd-artwork'),
      reelLeft: document.getElementById('vfd-reel-left'),
      reelRight: document.getElementById('vfd-reel-right'),
      title: document.getElementById('vfd-track-title'),
      artist: document.getElementById('vfd-track-artist'),
      bpm: document.getElementById('vfd-bpm'),
      key: document.getElementById('vfd-key'),
      grid: document.getElementById('vfd-grid'),
      elapsed: document.getElementById('vfd-time-elapsed'),
      total: document.getElementById('vfd-time-total'),
      pitchReadout: document.getElementById('vfd-pitch-val'),
      pitchSlider: document.getElementById('vfd-pitch-slider'),
      pitchReset: document.getElementById('vfd-pitch-reset'),
      volSlider: document.getElementById('vfd-volume-slider'),
      volReadout: document.getElementById('vfd-volume-val'),
      keyLockBtn: document.getElementById('vfd-btn-keylock'),
      loopBtn: document.getElementById('vfd-btn-loop'),
      eqLowSlider: document.getElementById('vfd-eq-low'),
      eqMidSlider: document.getElementById('vfd-eq-mid'),
      eqHighSlider: document.getElementById('vfd-eq-high'),
      filterSlider: document.getElementById('vfd-filter-slider'),
      outputSelect: document.getElementById('vfd-output-select'),
      playBtn: document.getElementById('vfd-btn-play'),
      prevBtn: document.getElementById('vfd-btn-prev'),
      nextBtn: document.getElementById('vfd-btn-next'),
      back15Btn: document.getElementById('vfd-btn-back15'),
      fwd15Btn: document.getElementById('vfd-btn-fwd15'),
      autoMixBtn: document.getElementById('vfd-btn-automix'),
      aiCuesBtn: document.getElementById('vfd-btn-ai-cues'),
      clearCuesBtn: document.getElementById('vfd-btn-clear-cues'),
      addCueBtn: document.getElementById('vfd-btn-add-cue'),
      cuePads: document.getElementById('vfd-cue-pads'),
      cueEditor: document.getElementById('vfd-cue-editor'),
      cueEditorBadge: document.getElementById('vfd-cue-editor-badge'),
      cueNameInput: document.getElementById('vfd-cue-name-input'),
      cueSwatches: document.getElementById('vfd-cue-swatches'),
      cueNudgeBack: document.getElementById('vfd-cue-nudge-back'),
      cueNudgeFwd: document.getElementById('vfd-cue-nudge-fwd'),
      cueSnap: document.getElementById('vfd-cue-snap'),
      cueEditorDel: document.getElementById('vfd-cue-editor-del'),
      cueEditorClose: document.getElementById('vfd-cue-editor-close'),
      zoomGroup: document.getElementById('vfd-zoom-group'),
      gridNudgeBack: document.getElementById('vfd-grid-nudge-back'),
      gridSetBar1: document.getElementById('vfd-grid-set-bar1'),
      gridNudgeFwd: document.getElementById('vfd-grid-nudge-fwd'),
      gridHalf: document.getElementById('vfd-grid-half'),
      gridDouble: document.getElementById('vfd-grid-double'),
      waveCanvas: document.getElementById('vfd-waveform-canvas'),
      vuCanvas: document.getElementById('vfd-vu-canvas'),
    };

    if (!this.els.deck || this._bound) return;
    this._bound = true;

    this._colorSchemeMq = window.matchMedia?.('(prefers-color-scheme: dark)') || null;
    this._onColorSchemeChange = () => {
      this.drawWaveform();
      if (this.isPlaying) {
        this.drawVuFrame();
      } else {
        this.drawVuIdle();
      }
    };
    this._colorSchemeMq?.addEventListener?.('change', this._onColorSchemeChange);
    window.addEventListener('dedupp-lang-changed', () => {
      this.refreshLanguage();
    });

    this.els.playBtn?.addEventListener('click', () => this.togglePlay());
    this.els.prevBtn?.addEventListener('click', () => this.stepTrack(-1));
    this.els.nextBtn?.addEventListener('click', () => this.stepTrack(1));
    this.els.back15Btn?.addEventListener('click', () => this.seekDelta(-15));
    this.els.fwd15Btn?.addEventListener('click', () => this.seekDelta(15));
    this.els.aiCuesBtn?.addEventListener('click', () => this.generateAiCues());
    this.els.clearCuesBtn?.addEventListener('click', () => this.clearAllCues());
    this.els.addCueBtn?.addEventListener('click', () => this.addCueAtNextFreeSlot());

    this.els.autoMixBtn?.addEventListener('click', () => {
      this.autoMix = !this.autoMix;
      this.els.autoMixBtn?.setAttribute('aria-pressed', String(this.autoMix));
      this.els.autoMixBtn?.classList.toggle('active', this.autoMix);
    });

    this.els.pitchSlider?.addEventListener('input', (e) => {
      this.setPitch(Number(e.target.value));
    });
    this.els.pitchReset?.addEventListener('click', () => this.setPitch(0));

    this.els.volSlider?.addEventListener('input', (e) => {
      const pct = Math.max(0, Math.min(100, Number(e.target.value) || 0));
      this.volume = pct / 100;
      this.audio.volume = Math.min(1, Math.pow(this.volume, 1.6) * 0.75);
      if (this.els.volReadout) this.els.volReadout.textContent = `${Math.round(pct)}%`;
      this.syncNativeParams();
    });

    this.els.keyLockBtn?.addEventListener('click', () => {
      this.keyLock = !this.keyLock;
      this.audio.preservesPitch = this.keyLock;
      this.els.keyLockBtn?.setAttribute('aria-pressed', String(this.keyLock));
      this.els.keyLockBtn?.classList.toggle('active', this.keyLock);
      this.syncNativeParams();
    });

    this.els.loopBtn?.addEventListener('click', () => {
      this.toggleFourBeatLoop();
    });

    const bindDspRange = (el, defaultVal, setter) => {
      if (!el) return;
      el.addEventListener('input', (e) => {
        setter(Number(e.target.value));
        this.syncNativeParams();
      });
      el.addEventListener('dblclick', () => {
        el.value = String(defaultVal);
        setter(defaultVal);
        this.syncNativeParams();
      });
    };
    bindDspRange(this.els.eqLowSlider, 1.0, (v) => { this.eqLow = v; });
    bindDspRange(this.els.eqMidSlider, 1.0, (v) => { this.eqMid = v; });
    bindDspRange(this.els.eqHighSlider, 1.0, (v) => { this.eqHigh = v; });
    bindDspRange(this.els.filterSlider, 0.0, (v) => { this.filter = v; });

    this.els.outputSelect?.addEventListener('change', async () => {
      const id = this.els.outputSelect.value || null;
      try {
        await this.invoke('player_set_output_device_cmd', { deviceId: id });
      } catch {
        // Fallback silently if device cannot be switched
      }
    });
    this.refreshOutputDevices();

    this.mountCueUi();

    this.els.zoomGroup?.querySelectorAll('[data-wave-zoom]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.setZoom(Number(btn.dataset.waveZoom) || 1);
      });
    });

    this.els.gridNudgeBack?.addEventListener('click', (e) => {
      this.nudgeBeatGrid(e.shiftKey ? -0.001 : -0.010);
    });
    this.els.gridSetBar1?.addEventListener('click', () => {
      this.setBeatGridDownbeatHere();
    });
    this.els.gridNudgeFwd?.addEventListener('click', (e) => {
      this.nudgeBeatGrid(e.shiftKey ? 0.001 : 0.010);
    });
    this.els.gridHalf?.addEventListener('click', () => {
      this.scaleBeatGridBpm(0.5);
    });
    this.els.gridDouble?.addEventListener('click', () => {
      this.scaleBeatGridBpm(2.0);
    });

    if (this.els.waveCanvas) {
      this.els.waveCanvas.addEventListener(
        'wheel',
        (e) => {
          e.preventDefault();
          const steps = [1, 2, 4, 8, 16, 32];
          const curIdx = steps.indexOf(this.zoom);
          const nextIdx = e.deltaY < 0
            ? Math.min(steps.length - 1, (curIdx < 0 ? 0 : curIdx) + 1)
            : Math.max(0, (curIdx < 0 ? 0 : curIdx) - 1);
          this.setZoom(steps[nextIdx]);
        },
        { passive: false }
      );

      this.els.waveCanvas.addEventListener('pointerdown', (e) => {
        const hitSlot = this.hitTestCueMarker(e);
        if (hitSlot !== null) {
          this.draggingCueSlot = hitSlot;
          this.justDraggedCue = false;
          this.els.waveCanvas.setPointerCapture?.(e.pointerId);
          this.els.waveCanvas.style.cursor = 'ew-resize';
          e.preventDefault();
        }
      });

      this.els.waveCanvas.addEventListener('pointermove', (e) => {
        const rect = this.els.waveCanvas.getBoundingClientRect();
        const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
        this.hoverRatio = ratio;
        this.hoverY = e.clientY - rect.top;

        if (this.draggingCueSlot !== null) {
          const dur = this.getTrackDurationSec();
          if (dur > 0) {
            this.justDraggedCue = true;
            const targetSec = this.xRatioToTrackSec(ratio, this.hoverY, dur);
            this.updateCue(this.draggingCueSlot, { positionSec: Math.round(targetSec * 1000) / 1000 }, false);
            this.syncCuePads();
          }
          this.drawWaveform();
          return;
        }

        const hit = this.hitTestCueMarker(e);
        this.hoverCueSlot = hit;
        this.els.waveCanvas.style.cursor = hit !== null ? 'ew-resize' : 'pointer';
        this.drawWaveform();
      });

      this.els.waveCanvas.addEventListener('pointerup', (e) => {
        if (this.draggingCueSlot !== null) {
          const slot = this.draggingCueSlot;
          this.draggingCueSlot = null;
          this.els.waveCanvas.releasePointerCapture?.(e.pointerId);
          this.els.waveCanvas.style.cursor = 'pointer';
          if (this.justDraggedCue) {
            this.notifyCuesChanged();
            setTimeout(() => { this.justDraggedCue = false; }, 0);
          } else {
            this.triggerCue(slot);
          }
          this.drawWaveform();
        }
      });

      this.els.waveCanvas.addEventListener('pointerleave', () => {
        this.hoverRatio = null;
        this.hoverY = null;
        this.hoverCueSlot = null;
        if (this.draggingCueSlot === null) {
          this.els.waveCanvas.style.cursor = 'pointer';
        }
        this.drawWaveform();
      });

      this.els.waveCanvas.addEventListener('dblclick', (e) => {
        const hitSlot = this.hitTestCueMarker(e);
        if (hitSlot !== null) {
          this.openCueEditor(hitSlot);
        }
      });

      this.els.waveCanvas.addEventListener('click', (e) => {
        if (this.justDraggedCue) return;
        if (!this.nativeMode && !this.audio.src) return;
        const rect = this.els.waveCanvas.getBoundingClientRect();
        const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
        const y = e.clientY - rect.top;
        const dur = this.getTrackDurationSec();
        if (dur > 0) {
          this.seekToSec(this.xRatioToTrackSec(ratio, y, dur));
        }
      });
    }

    this.audio.addEventListener('play', () => {
      this.isPlaying = true;
      this.syncPlayUi();
      this.ensureAudioAnalyser();
      this.startLoop();
    });
    this.audio.addEventListener('pause', () => {
      this.isPlaying = false;
      this.syncPlayUi();
    });
    this.audio.addEventListener('timeupdate', () => {
      this.updateTimeLabels();
      if (!this.isPlaying) this.drawWaveform();
    });
    this.audio.addEventListener('loadedmetadata', () => {
      this.updateTimeLabels();
      this.drawWaveform();
    });
    this.audio.addEventListener('ended', () => {
      this.isPlaying = false;
      this.syncPlayUi();
      if (this.autoMix) {
        this.stepTrack(1, true);
      }
    });
    this.audio.addEventListener('error', () => {
      this.isPlaying = false;
      this.syncPlayUi();
      if (this.audio.src && this.currentTrack) {
        this.onAudioError(this.currentTrack);
      }
    });

    this.drawWaveform();
    this.drawVuIdle();
    this.syncCuePads();
  }

  getCurrentTimeSec() {
    if (this.nativeMode) {
      return Math.max(0, this.nativeCurrentSec || 0);
    }
    return this.audio.currentTime || 0;
  }

  getTrackDurationSec() {
    if (this.nativeMode && this.nativeDurationSec > 0) {
      return this.nativeDurationSec;
    }
    if (Number.isFinite(this.audio.duration) && this.audio.duration > 0) {
      return this.audio.duration;
    }
    if (this.waveform?.durationSecExact > 0) {
      return this.waveform.durationSecExact;
    }
    return this.currentTrack?.durationSec || 0;
  }

  async refreshOutputDevices() {
    const sel = this.els.outputSelect;
    if (!sel) return;
    try {
      const devices = await this.invoke('player_list_outputs_cmd');
      if (!Array.isArray(devices) || !devices.length) return;
      sel.innerHTML = '';
      for (const dev of devices) {
        const opt = document.createElement('option');
        opt.value = dev.id;
        opt.textContent = dev.isDefault ? `🔊 ${dev.name} (Predet.)` : `🎧 ${dev.name}`;
        if (dev.isDefault) opt.selected = true;
        sel.appendChild(opt);
      }
    } catch {
      // Keep default fallback option if native enumeration isn't available
    }
  }

  refreshLanguage() {
    this.mountCueUi();
    this.syncCuePads();
    this.updateTrackReadouts();
  }

  syncNativeParams() {
    if (!this.nativeMode) return;
    this.invoke('player_set_params_cmd', {
      params: {
        volume: this.volume,
        pitchPct: this.pitchPct,
        keyLock: this.keyLock,
        eqLow: this.eqLow,
        eqMid: this.eqMid,
        eqHigh: this.eqHigh,
        filter: this.filter,
        loopActive: this.loopActive,
        loopStartSec: this.loopStartSec,
        loopEndSec: this.loopEndSec,
      },
    }).catch(() => {});
  }

  toggleFourBeatLoop() {
    if (!this.currentTrack) return;
    if (this.loopActive) {
      this.loopActive = false;
      this.els.loopBtn?.classList.remove('active');
      this.els.loopBtn?.setAttribute('aria-pressed', 'false');
      this.syncNativeParams();
      this.drawWaveform();
      return;
    }
    const bpm = this.currentTrack.bpm > 0 ? this.currentTrack.bpm : 124;
    const loopLen = (60 / bpm) * 4;
    const cur = this.getCurrentTimeSec();
    const dur = this.getTrackDurationSec();
    this.loopStartSec = cur;
    this.loopEndSec = dur > 0 ? Math.min(dur, cur + loopLen) : cur + loopLen;
    this.loopActive = this.loopEndSec > this.loopStartSec + 0.1;
    this.els.loopBtn?.classList.toggle('active', this.loopActive);
    this.els.loopBtn?.setAttribute('aria-pressed', String(this.loopActive));
    this.syncNativeParams();
    this.drawWaveform();
  }

  seekToSec(sec) {
    const dur = this.getTrackDurationSec();
    const target = dur > 0 ? Math.max(0, Math.min(dur, sec)) : Math.max(0, sec);
    if (this.nativeMode) {
      this.nativeCurrentSec = target;
      this.invoke('player_seek_cmd', { positionSec: target }).catch(() => {});
    } else if (this.audio.src) {
      this.audio.currentTime = target;
    }
    this.updateTimeLabels();
    this.drawWaveform();
  }

  ensureCueArray(track = this.currentTrack) {
    if (!track) return [];
    if (!Array.isArray(track.cuePoints)) {
      track.cuePoints = [];
    }
    return track.cuePoints;
  }

  getCue(slot) {
    const cues = this.ensureCueArray();
    return cues.find((c) => Number(c.slot) === Number(slot)) || null;
  }

  notifyCuesChanged() {
    this.syncCuePads();
    this.drawWaveform();
    if (this.currentTrack) {
      this.onCuesChange(this.currentTrack);
    }
  }

  ensureEditableBeatGrid(track = this.currentTrack) {
    if (!track) return false;
    if (Array.isArray(track.beatGrid) && track.beatGrid.length > 0) return true;
    const bpm = Number(track.bpm || 0);
    if (bpm >= 40 && bpm <= 240) {
      track.beatGrid = [{ positionSec: 0, bpm, beatNumber: 1 }];
      return true;
    }
    return false;
  }

  commitBeatGridEdit(track = this.currentTrack) {
    if (!track) return;
    track.beatGridSource = 'dj';
    if (this.zoom < 2) {
      this.setZoom(4);
    }
    this.updateTrackReadouts();
    this.drawWaveform();
    this.onGridChange(track);
  }

  nudgeBeatGrid(deltaSec) {
    const t = this.currentTrack;
    if (!this.ensureEditableBeatGrid(t)) return;
    t.beatGrid = t.beatGrid.map((m) => ({
      ...m,
      positionSec: Math.max(0, Math.round((Number(m.positionSec || 0) + deltaSec) * 10000) / 10000),
    }));
    this.commitBeatGridEdit(t);
  }

  setBeatGridDownbeatHere() {
    const t = this.currentTrack;
    if (!t) return;
    const pos = Math.max(0, Math.round(this.getCurrentTimeSec() * 1000) / 1000);
    const markerBpm = Array.isArray(t.beatGrid) && t.beatGrid[0]?.bpm > 0 ? t.beatGrid[0].bpm : 0;
    const bpm = Number(t.bpm || 0) >= 40 ? Number(t.bpm) : markerBpm;
    if (bpm < 40 || bpm > 240) return;
    t.bpm = bpm;
    t.beatGrid = [{ positionSec: pos, bpm, beatNumber: 1 }];
    this.commitBeatGridEdit(t);
  }

  scaleBeatGridBpm(factor) {
    const t = this.currentTrack;
    if (!this.ensureEditableBeatGrid(t)) return;
    const curBpm = Number(t.bpm || 0) > 0 ? Number(t.bpm) : Number(t.beatGrid[0]?.bpm || 0);
    const nextBpm = Math.round(curBpm * factor * 100) / 100;
    if (nextBpm < 40 || nextBpm > 240) return;
    t.bpm = nextBpm;
    t.beatGrid = t.beatGrid.map((m) => ({
      ...m,
      bpm: m.bpm > 0 ? Math.round(m.bpm * factor * 100) / 100 : nextBpm,
    }));
    this.commitBeatGridEdit(t);
  }

  addCueAtNextFreeSlot() {
    if (!this.currentTrack) return;
    const used = new Set(this.ensureCueArray().map((c) => Number(c.slot)));
    let target = 7;
    for (let s = 0; s < 8; s++) {
      if (!used.has(s)) {
        target = s;
        break;
      }
    }
    const pos = Math.max(0, Math.round(this.getCurrentTimeSec() * 1000) / 1000);
    this.setCue(target, pos);
  }

  triggerCue(slot) {
    if (!this.currentTrack || slot < 0 || slot > 7) return;
    const existing = this.getCue(slot);
    if (existing) {
      const dur = this.getTrackDurationSec();
      const targetSec = dur > 0 ? Math.min(dur, Math.max(0, existing.positionSec)) : Math.max(0, existing.positionSec);
      this.seekToSec(targetSec);
      return;
    }
    const pos = Math.max(0, Math.round(this.getCurrentTimeSec() * 1000) / 1000);
    this.setCue(slot, pos);
  }

  setCue(slot, positionSec, opts = {}) {
    if (!this.currentTrack || slot < 0 || slot > 7) return;
    const cues = this.ensureCueArray();
    const dur = this.getTrackDurationSec();
    const clamped = dur > 0 ? Math.min(dur, Math.max(0, positionSec)) : Math.max(0, positionSec);
    const cleanPos = Math.round(clamped * 1000) / 1000;
    const idx = cues.findIndex((c) => Number(c.slot) === slot);
    const nextCue = {
      slot,
      positionSec: cleanPos,
      name: (opts.name ?? (idx >= 0 ? cues[idx].name : '')).trim() || `Cue ${slot + 1}`,
      color: opts.color || (idx >= 0 ? cues[idx].color : '') || HOT_CUE_COLORS[slot % HOT_CUE_COLORS.length],
    };
    if (idx >= 0) {
      cues[idx] = nextCue;
    } else {
      cues.push(nextCue);
      cues.sort((a, b) => a.slot - b.slot);
    }
    this.notifyCuesChanged();
  }

  updateCue(slot, patch, shouldNotify = true) {
    if (!this.currentTrack) return;
    const cue = this.getCue(slot);
    if (!cue) return;
    if (typeof patch.positionSec === 'number' && Number.isFinite(patch.positionSec)) {
      const dur = this.getTrackDurationSec();
      const clamped = dur > 0 ? Math.min(dur, Math.max(0, patch.positionSec)) : Math.max(0, patch.positionSec);
      cue.positionSec = Math.round(clamped * 1000) / 1000;
    }
    if (typeof patch.name === 'string') {
      cue.name = patch.name;
    }
    if (typeof patch.color === 'string' && patch.color) {
      cue.color = patch.color;
    }
    if (shouldNotify) {
      this.notifyCuesChanged();
    } else {
      this.drawWaveform();
    }
  }

  removeCue(slot) {
    if (!this.currentTrack) return;
    const cues = this.ensureCueArray();
    const before = cues.length;
    this.currentTrack.cuePoints = cues.filter((c) => Number(c.slot) !== slot);
    if (this.editingCueSlot === slot) {
      this.closeCueEditor();
    }
    if (this.currentTrack.cuePoints.length !== before) {
      this.notifyCuesChanged();
    }
  }

  clearAllCues() {
    if (!this.currentTrack) return;
    const cues = this.ensureCueArray();
    if (!cues.length) return;
    this.currentTrack.cuePoints = [];
    this.closeCueEditor();
    this.notifyCuesChanged();
  }

  async generateAiCues() {
    if (!this.currentTrack || this._aiCuesBusy) return;
    const track = this.currentTrack;
    const busyText = dt('deck.ai_analyzing');
    const preWord = dt('studio.ai_cues_pre');
    this._aiCuesBusy = true;
    if (this.els.aiCuesBtn) {
      this.els.aiCuesBtn.disabled = true;
      this.els.aiCuesBtn.textContent = busyText;
    }
    try {
      const cueSuffix = window.DeduppBridge?.getAutoCueSuffix?.() ?? 'IA';
      const res = await this.invoke('generate_track_ai_cues_cmd', {
        track,
        usbRoot: this.getUsbRoot() || null,
        replaceAiCues: true,
        cueSuffix,
      });
      if (res && Array.isArray(res.cues)) {
        track.cuePoints = res.cues;
        if ((!track.bpm || track.bpm <= 0) && res.detectedBpm > 0) {
          track.bpm = res.detectedBpm;
        }
        if (Array.isArray(res.beatGrid) && res.beatGrid.length && (!Array.isArray(track.beatGrid) || !track.beatGrid.length || res.beatGridSource === 'ia')) {
          track.beatGrid = res.beatGrid;
        }
        if (res.beatGridSource) {
          track.beatGridSource = res.beatGridSource;
        }
        this.updateTrackReadouts();
        this.notifyCuesChanged();
        this.onAiCuesGenerated(res, track);
        this.drawWaveform();
      }
    } catch (err) {
      console.error('AI cues error:', err);
    } finally {
      this._aiCuesBusy = false;
      if (this.els.aiCuesBtn) {
        this.els.aiCuesBtn.innerHTML = `<span class="btn-txt-pre">${preWord}</span>${AI_SPARKLES_ICON_SVG}`;
      }
      this.syncCuePads();
    }
  }

  setZoom(z) {
    const allowed = [1, 2, 4, 8, 16, 32];
    this.zoom = allowed.includes(z) ? z : 1;
    this.els.zoomGroup?.querySelectorAll('[data-wave-zoom]').forEach((btn) => {
      const val = Number(btn.dataset.waveZoom);
      const active = val === this.zoom;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-pressed', String(active));
    });
    this.drawWaveform();
  }

  getVisibleWindow(dur) {
    if (!dur || dur <= 0 || this.zoom <= 1) {
      return { startSec: 0, endSec: dur || 0, spanSec: dur || 0 };
    }
    const spanSec = dur / this.zoom;
    const cur = this.getCurrentTimeSec();
    const startSec = Math.max(0, Math.min(dur - spanSec, cur - spanSec * 0.35));
    return { startSec, endSec: startSec + spanSec, spanSec };
  }

  xRatioToTrackSec(ratio, yOffset, dur) {
    if (!dur || dur <= 0) return 0;
    if (this.zoom > 1 && yOffset !== null && yOffset <= 18) {
      return ratio * dur;
    }
    const { startSec, spanSec } = this.getVisibleWindow(dur);
    return startSec + ratio * spanSec;
  }

  hitTestCueMarker(e) {
    const canvas = this.els.waveCanvas;
    if (!canvas || !this.currentTrack) return null;
    const cues = this.ensureCueArray();
    if (!cues.length) return null;
    const dur = this.getTrackDurationSec();
    if (dur <= 0) return null;
    const rect = canvas.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    if (this.zoom > 1 && y <= 18) {
      return null; // overview strip always scrubs globally
    }
    const { startSec, endSec, spanSec } = this.getVisibleWindow(dur);
    if (spanSec <= 0) return null;

    let bestSlot = null;
    let bestDist = 9;
    for (const cue of cues) {
      if (cue.positionSec < startSec - 0.5 || cue.positionSec > endSec + 0.5) continue;
      const cx = ((cue.positionSec - startSec) / spanSec) * rect.width;
      const d = Math.abs(x - cx);
      if (d <= bestDist) {
        bestDist = d;
        bestSlot = Number(cue.slot);
      }
    }
    return bestSlot;
  }

  mountCueUi() {
    if (this.els.cuePads) {
      this.els.cuePads.innerHTML = '';
      for (let slot = 0; slot < 8; slot++) {
        const pad = document.createElement('div');
        pad.className = 'vfd-cue-pad';
        pad.dataset.slot = String(slot);

        const led = document.createElement('div');
        led.className = 'vfd-cue-led';

        const mainBtn = document.createElement('button');
        mainBtn.type = 'button';
        mainBtn.className = 'vfd-cue-main';
        mainBtn.title = dt('deck.pad_title', { n: slot + 1 });
        mainBtn.innerHTML = `
          <span class="vfd-cue-top">
            <span class="vfd-cue-num">${slot + 1}</span>
            <span class="vfd-cue-time">--:--</span>
          </span>
          <span class="vfd-cue-name">+ CUE</span>
        `;
        mainBtn.addEventListener('click', (e) => {
          if (e.shiftKey) {
            this.removeCue(slot);
          } else {
            this.triggerCue(slot);
          }
        });
        mainBtn.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          if (this.getCue(slot)) {
            this.openCueEditor(slot);
          } else {
            this.triggerCue(slot);
            this.openCueEditor(slot);
          }
        });

        const tools = document.createElement('div');
        tools.className = 'vfd-cue-tools';

        const editBtn = document.createElement('button');
        editBtn.type = 'button';
        editBtn.className = 'vfd-cue-mini';
        editBtn.title = dt('deck.edit_cue_title', { n: slot + 1 });
        editBtn.textContent = '✎';
        editBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          this.openCueEditor(slot);
        });

        const delBtn = document.createElement('button');
        delBtn.type = 'button';
        delBtn.className = 'vfd-cue-mini';
        delBtn.title = `${dt('deck.cue_del')} Cue ${slot + 1}`;
        delBtn.textContent = '×';
        delBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          this.removeCue(slot);
        });

        tools.append(editBtn, delBtn);
        pad.append(led, mainBtn, tools);
        this.els.cuePads.appendChild(pad);
      }
    }

    if (this.els.cueSwatches) {
      this.els.cueSwatches.innerHTML = '';
      for (const hex of HOT_CUE_COLORS) {
        const sw = document.createElement('button');
        sw.type = 'button';
        sw.className = 'vfd-cue-swatch';
        sw.style.background = hex;
        sw.dataset.color = hex;
        sw.title = `Color ${hex}`;
        sw.addEventListener('click', () => {
          if (this.editingCueSlot === null) return;
          this.updateCue(this.editingCueSlot, { color: hex });
          this.syncCueEditor();
        });
        this.els.cueSwatches.appendChild(sw);
      }
    }

    this.els.cueNameInput?.addEventListener('input', (e) => {
      if (this.editingCueSlot === null) return;
      this.updateCue(this.editingCueSlot, { name: e.target.value }, false);
      this.syncCuePads();
    });
    this.els.cueNameInput?.addEventListener('change', () => {
      this.notifyCuesChanged();
    });
    this.els.cueNameInput?.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        this.closeCueEditor();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        this.closeCueEditor();
      }
    });

    this.els.cueNudgeBack?.addEventListener('click', () => {
      const cue = this.editingCueSlot !== null ? this.getCue(this.editingCueSlot) : null;
      if (!cue) return;
      this.updateCue(cue.slot, { positionSec: Math.max(0, cue.positionSec - 0.05) });
      this.seekToSec(cue.positionSec);
    });

    this.els.cueNudgeFwd?.addEventListener('click', () => {
      const cue = this.editingCueSlot !== null ? this.getCue(this.editingCueSlot) : null;
      if (!cue) return;
      this.updateCue(cue.slot, { positionSec: cue.positionSec + 0.05 });
      this.seekToSec(cue.positionSec);
    });

    this.els.cueSnap?.addEventListener('click', () => {
      if (this.editingCueSlot === null) return;
      this.updateCue(this.editingCueSlot, { positionSec: this.getCurrentTimeSec() });
      this.syncCueEditor();
    });

    this.els.cueEditorDel?.addEventListener('click', () => {
      if (this.editingCueSlot !== null) {
        this.removeCue(this.editingCueSlot);
      }
    });
    this.els.cueEditorClose?.addEventListener('click', () => this.closeCueEditor());
  }

  openCueEditor(slot) {
    if (!this.getCue(slot)) return;
    this.editingCueSlot = slot;
    this.syncCueEditor();
    this.syncCuePads();
    this.els.cueNameInput?.focus();
    this.els.cueNameInput?.select();
  }

  closeCueEditor() {
    this.editingCueSlot = null;
    if (this.els.cueEditor) this.els.cueEditor.hidden = true;
    this.syncCuePads();
  }

  syncCueEditor() {
    const ed = this.els.cueEditor;
    if (!ed) return;
    if (this.editingCueSlot === null) {
      ed.hidden = true;
      return;
    }
    const cue = this.getCue(this.editingCueSlot);
    if (!cue) {
      ed.hidden = true;
      this.editingCueSlot = null;
      return;
    }
    ed.hidden = false;
    const color = cue.color || HOT_CUE_COLORS[cue.slot % HOT_CUE_COLORS.length];
    ed.style.setProperty('--cue-color', color);
    if (this.els.cueEditorBadge) {
      this.els.cueEditorBadge.textContent = `PAD ${cue.slot + 1} · ${formatCueTime(cue.positionSec)}`;
    }
    if (this.els.cueNameInput && document.activeElement !== this.els.cueNameInput) {
      this.els.cueNameInput.value = cue.name || '';
    }
    this.els.cueSwatches?.querySelectorAll('.vfd-cue-swatch').forEach((sw) => {
      sw.classList.toggle('active', sw.dataset.color?.toLowerCase() === color.toLowerCase());
    });
  }

  syncCuePads() {
    const container = this.els.cuePads;
    if (!container) return;
    const hasTrack = Boolean(this.currentTrack);
    const allCues = hasTrack ? this.ensureCueArray() : [];
    if (this.els.addCueBtn) {
      this.els.addCueBtn.disabled = !hasTrack;
    }
    if (this.els.aiCuesBtn) {
      this.els.aiCuesBtn.disabled = !hasTrack || Boolean(this._aiCuesBusy);
    }
    if (this.els.clearCuesBtn) {
      this.els.clearCuesBtn.disabled = !hasTrack || allCues.length === 0;
    }
    const pads = container.querySelectorAll('.vfd-cue-pad');
    pads.forEach((pad) => {
      const slot = Number(pad.dataset.slot);
      const cue = hasTrack ? this.getCue(slot) : null;
      const isSet = Boolean(cue);
      const isEnergy = Boolean(cue && isEnergyCueName(cue.name));
      const color = cue?.color || HOT_CUE_COLORS[slot % HOT_CUE_COLORS.length];
      pad.classList.toggle('is-set', isSet);
      pad.classList.toggle('is-energy-cue', isEnergy);
      pad.classList.toggle('is-editing', isSet && this.editingCueSlot === slot);
      pad.style.setProperty('--cue-color', color);

      const mainBtn = pad.querySelector('.vfd-cue-main');
      const timeEl = pad.querySelector('.vfd-cue-time');
      const nameEl = pad.querySelector('.vfd-cue-name');
      if (mainBtn) mainBtn.disabled = !hasTrack;
      if (timeEl) timeEl.textContent = cue ? formatCueTime(cue.positionSec) : '--:--';
      if (nameEl) {
        if (!cue) {
          nameEl.textContent = '+ CUE';
        } else {
          const baseName = cue.name || `Cue ${slot + 1}`;
          nameEl.textContent = isEnergy ? `⚡ ${baseName}` : baseName;
        }
      }
    });
    if (this.editingCueSlot !== null) {
      this.syncCueEditor();
    }
  }

  ensureAudioAnalyser() {
    if (typeof AudioContext === 'undefined' && typeof webkitAudioContext === 'undefined') return;
    try {
      if (!this.analyser) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        this.audioCtx = new Ctx();
        this.analyser = this.audioCtx.createAnalyser();
        this.analyser.fftSize = 128;
        this.analyser.smoothingTimeConstant = 0.78;
        this.sourceNode = this.audioCtx.createMediaElementSource(this.audio);
        this.sourceNode.connect(this.analyser);
        this.analyser.connect(this.audioCtx.destination);
        this.freqData = new Uint8Array(this.analyser.frequencyBinCount);
      }
      if (this.audioCtx?.state === 'suspended') {
        this.audioCtx.resume().catch(() => {});
      }
    } catch {
      this.analyser = null;
    }
  }

  setPitch(pct) {
    this.pitchPct = Math.max(-10, Math.min(10, Number(pct) || 0));
    const rate = 1 + this.pitchPct / 100;
    this.audio.playbackRate = rate;
    this.audio.preservesPitch = this.keyLock;
    if (this.els.pitchSlider) this.els.pitchSlider.value = String(this.pitchPct);
    if (this.els.pitchReadout) {
      const sign = this.pitchPct > 0 ? '+' : '';
      this.els.pitchReadout.textContent = `${sign}${this.pitchPct.toFixed(1)}%`;
    }
    this.syncNativeParams();
    this.updateTrackReadouts();
  }

  async loadTrack(track, autoPlay = true) {
    if (!track) return;
    if (!Array.isArray(track.cuePoints)) track.cuePoints = [];
    this.currentTrack = track;
    this.loopActive = false;
    this.els.loopBtn?.classList.remove('active');
    this.els.loopBtn?.setAttribute('aria-pressed', 'false');
    this.closeCueEditor();
    this.onTrackChange(track);
    this.updateTrackReadouts();
    this.syncCuePads();

    try {
      const previewReq = this.invoke('get_track_preview_data_cmd', {
        trackId: track.id,
        localPath: track.localPath || null,
        usbRoot: this.getUsbRoot() || null,
        usbRelativePath: track.usbRelativePath || null,
      });
      const nativeReq = this.invoke('player_load_track_cmd', {
        trackId: track.id,
        localPath: track.localPath || null,
        usbRoot: this.getUsbRoot() || null,
        usbRelativePath: track.usbRelativePath || null,
        autoPlay,
      });

      const [previewRes, nativeRes] = await Promise.allSettled([previewReq, nativeReq]);
      if (this.currentTrack?.id !== track.id) return; // superseded

      if (!Array.isArray(track.beatGrid) || track.beatGrid.length === 0) {
        this.invoke('preanalyze_studio_tracks_cmd', {
          tracks: [track],
          usbRoot: this.getUsbRoot() || null,
          emitProgress: false,
        })
          .then((list) => {
            const res = Array.isArray(list) ? list[0] : null;
            if (!res || !Array.isArray(res.beatGrid) || !res.beatGrid.length) return;
            if (!Array.isArray(track.beatGrid) || !track.beatGrid.length) {
              track.beatGrid = res.beatGrid;
              if (res.beatGridSource) track.beatGridSource = res.beatGridSource;
            }
            if ((!track.bpm || track.bpm <= 0) && res.detectedBpm > 0) {
              track.bpm = res.detectedBpm;
            }
            this.onGridChange(track);
            if (this.currentTrack?.id === track.id) {
              this.updateTrackReadouts();
              this.drawWaveform();
            }
          })
          .catch(() => {});
      }

      const preview = previewRes.status === 'fulfilled' ? previewRes.value : null;
      if (preview) {
        this.peaks = Array.isArray(preview.peaks) && preview.peaks.length ? preview.peaks : new Array(128).fill(0.25);
        this.waveform = preview.waveform && Array.isArray(preview.waveform.peaks) ? preview.waveform : null;
        this.artworkDataUrl = preview.artworkDataUrl || track.artworkDataUrl || null;
        if ((!track.bpm || track.bpm <= 0) && preview.waveform?.detectedBpm > 0) {
          track.bpm = preview.waveform.detectedBpm;
        }
        this.updateTrackReadouts();
        this.updateArtwork();
      }

      const nativeStatus = nativeRes.status === 'fulfilled' ? nativeRes.value : null;
      if (nativeStatus && nativeStatus.available) {
        this.nativeMode = true;
        this.nativeCurrentSec = nativeStatus.currentSec || 0;
        this.nativeDurationSec = nativeStatus.durationSec || preview?.durationSec || track.durationSec || 0;
        this.audio.pause();
        this.audio.removeAttribute('src');
        this.syncNativeParams();
        this.isPlaying = Boolean(nativeStatus.isPlaying);
        this.syncPlayUi();
        this.updateTimeLabels();
        if (this.isPlaying) this.startLoop();
      } else if (preview?.streamUrl) {
        this.nativeMode = false;
        this.audio.pause();
        this.audio.src = preview.streamUrl;
        this.audio.playbackRate = 1 + this.pitchPct / 100;
        this.audio.preservesPitch = this.keyLock;
        if (autoPlay) {
          this.ensureAudioAnalyser();
          if (this.audioCtx?.state === 'suspended') {
            await this.audioCtx.resume().catch(() => {});
          }
          await this.audio.play().catch(() => {});
        }
      } else {
        this.nativeMode = false;
        this.audio.removeAttribute('src');
        this.audio.load();
      }
      this.drawWaveform();
    } catch {
      this.drawWaveform();
    }
  }

  togglePlay() {
    if (!this.currentTrack) {
      const list = this.getPlaylist();
      if (list.length > 0) this.loadTrack(list[0], true);
      return;
    }
    if (this.nativeMode) {
      const next = !this.isPlaying;
      this.isPlaying = next;
      this.syncPlayUi();
      this.invoke('player_set_playing_cmd', { playing: next })
        .then((st) => {
          if (st) {
            this.nativeCurrentSec = st.currentSec || 0;
            this.nativeDurationSec = st.durationSec || this.nativeDurationSec;
            this.isPlaying = Boolean(st.isPlaying);
            this.syncPlayUi();
          }
        })
        .catch(() => {});
      if (next) this.startLoop();
      return;
    }
    if (!this.audio.src) return;
    if (this.audio.paused) {
      this.ensureAudioAnalyser();
      if (this.audioCtx?.state === 'suspended') {
        this.audioCtx.resume().catch(() => {});
      }
      this.audio.play().catch(() => {});
    } else {
      this.audio.pause();
    }
  }

  seekDelta(sec) {
    if (!this.nativeMode && !this.audio.src) return;
    const dur = this.getTrackDurationSec();
    const next = Math.max(0, Math.min(dur || Infinity, this.getCurrentTimeSec() + sec));
    this.seekToSec(next);
  }

  stepTrack(delta, forcePlay = false) {
    const list = this.getPlaylist();
    if (!list.length) return;
    const curIdx = this.currentTrack ? list.findIndex((t) => t.id === this.currentTrack.id) : -1;
    const nextIdx = curIdx < 0 ? 0 : (curIdx + delta + list.length) % list.length;
    this.loadTrack(list[nextIdx], forcePlay || this.isPlaying);
  }

  stop() {
    if (this.nativeMode) {
      this.invoke('player_set_playing_cmd', { playing: false }).catch(() => {});
    }
    this.audio.pause();
    this.isPlaying = false;
    if (this.rafId) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
    this.syncPlayUi();
    this.drawVuIdle();
  }

  syncPlayUi() {
    if (!this.els.playBtn) return;
    this.els.playBtn.classList.toggle('playing', this.isPlaying);
    this.els.playBtn.setAttribute('aria-pressed', String(this.isPlaying));
    const iconSpan = this.els.playBtn.querySelector('.vfd-play-icon');
    if (iconSpan) {
      iconSpan.textContent = this.isPlaying ? '❚❚' : '▶';
    }
    this.els.deck?.classList.toggle('is-playing', this.isPlaying);
  }

  updateTrackReadouts() {
    const t = this.currentTrack;
    if (!t) {
      if (this.els.title) this.els.title.textContent = dt('deck.empty_title');
      if (this.els.artist) this.els.artist.textContent = dt('deck.empty_subtitle');
      if (this.els.bpm) this.els.bpm.textContent = '--- BPM';
      if (this.els.key) this.els.key.textContent = 'KEY --';
      if (this.els.grid) this.els.grid.hidden = true;
      return;
    }
    if (this.els.title) this.els.title.textContent = t.title || t.filename;
    if (this.els.artist) this.els.artist.textContent = `${t.artist || dt('common.unknown')} · ${t.genre || t.extension || 'AUDIO'}`;
    const effBpm = t.bpm > 0 ? (t.bpm * (1 + this.pitchPct / 100)).toFixed(1) : '---';
    if (this.els.bpm) this.els.bpm.textContent = `${effBpm} BPM`;
    if (this.els.key) this.els.key.textContent = t.musicalKey ? `KEY ${t.musicalKey}` : 'KEY --';
    if (this.els.grid) {
      const hasGrid = Array.isArray(t.beatGrid) && t.beatGrid.length > 0;
      const src = hasGrid ? (t.beatGridSource || 'dj') : (t.bpm >= 55 && t.bpm <= 210 ? 'est' : '');
      if (!src) {
        this.els.grid.hidden = true;
      } else {
        this.els.grid.hidden = false;
        this.els.grid.classList.remove('is-dj', 'is-ia', 'is-est');
        if (src === 'dj') {
          this.els.grid.classList.add('is-dj');
          this.els.grid.textContent = 'GRID DJ';
          this.els.grid.title = dt('deck.grid_dj_title');
        } else if (src === 'ia') {
          this.els.grid.classList.add('is-ia');
          this.els.grid.textContent = 'GRID IA';
          this.els.grid.title = dt('deck.grid_ia_title');
        } else {
          this.els.grid.classList.add('is-est');
          this.els.grid.textContent = 'GRID ~BPM';
          this.els.grid.title = dt('deck.grid_est_title');
        }
      }
    }
    this.updateArtwork();
    this.updateTimeLabels();
  }

  getBeatGridVisibleTicks(startSec, endSec, dur, fallbackBpm) {
    const t = this.currentTrack;
    const markers = Array.isArray(t?.beatGrid) ? t.beatGrid : [];
    const beats = [];
    const spbFallback = fallbackBpm >= 55 && fallbackBpm <= 210 ? 60 / fallbackBpm : 0;

    if (markers.length > 0) {
      // Expand markers (supports both dense per-beat PQTZ arrays & sparse anchor arrays)
      const first = markers[0];
      const firstSpb = first.bpm >= 20 && first.bpm <= 300 ? 60 / first.bpm : spbFallback;
      if (firstSpb > 0 && first.positionSec > startSec) {
        let step = 1;
        while (step <= 2000) {
          const bt = first.positionSec - step * firstSpb;
          if (bt < 0) break;
          if (bt >= startSec && bt <= endSec) {
            const bn = first.beatNumber > 0 ? ((((first.beatNumber - 1 - step) % 4) + 4) % 4) + 1 : 0;
            beats.push({ sec: bt, isBar: bn === 1 || step % 4 === 0 });
          }
          if (bt < startSec) break;
          step++;
        }
      }

      for (let i = 0; i < markers.length; i++) {
        const cur = markers[i];
        const segBpm = cur.bpm >= 20 && cur.bpm <= 300 ? cur.bpm : fallbackBpm;
        const segSpb = segBpm >= 20 && segBpm <= 300 ? 60 / segBpm : spbFallback;
        const nextPos = i + 1 < markers.length ? markers[i + 1].positionSec : dur;

        if (i + 1 < markers.length && segSpb > 0 && nextPos - cur.positionSec <= segSpb * 1.35) {
          if (cur.positionSec >= startSec && cur.positionSec <= endSec) {
            beats.push({ sec: cur.positionSec, isBar: cur.beatNumber === 1 });
          }
          continue;
        }
        if (segSpb <= 0) continue;
        const endLim = i + 1 < markers.length ? Math.min(dur, nextPos - segSpb * 0.35) : Math.min(dur, endSec);
        if (cur.positionSec > endLim) continue;
        const startStep = Math.max(0, Math.floor((startSec - cur.positionSec) / segSpb));
        for (let s = startStep; s < 10000; s++) {
          const bt = cur.positionSec + s * segSpb;
          if (bt > endLim || bt > endSec) break;
          if (bt >= startSec) {
            const bn = cur.beatNumber > 0 ? ((cur.beatNumber - 1 + s) % 4) + 1 : (s % 4) + 1;
            beats.push({ sec: bt, isBar: bn === 1 });
          }
        }
      }
      return beats;
    }

    if (spbFallback > 0) {
      const firstBi = Math.max(0, Math.ceil(startSec / spbFallback));
      for (let bi = firstBi; bi * spbFallback <= endSec && beats.length < 160; bi++) {
        beats.push({ sec: bi * spbFallback, isBar: bi % 4 === 0 });
      }
    }
    return beats;
  }

  updateArtwork() {
    if (!this.els.artwork) return;
    if (this.artworkDataUrl) {
      this.els.artwork.src = this.artworkDataUrl;
      this.els.artwork.hidden = false;
    } else {
      this.els.artwork.removeAttribute('src');
      this.els.artwork.hidden = true;
    }
  }

  updateTimeLabels() {
    const cur = this.getCurrentTimeSec();
    const dur = this.getTrackDurationSec();
    if (this.els.elapsed) this.els.elapsed.textContent = formatTime(cur);
    if (this.els.total) this.els.total.textContent = formatTime(dur);
  }

  startLoop() {
    if (this.rafId) return;
    this._lastTickMs = performance.now();
    const tick = (now) => {
      if (!this.isPlaying) {
        this.rafId = null;
        this.drawVuIdle();
        this.drawWaveform();
        return;
      }

      const dtSec = Math.min(0.1, Math.max(0, (now - this._lastTickMs) / 1000));
      this._lastTickMs = now;

      if (this.nativeMode) {
        const effRate = 1 + this.pitchPct / 100;
        this.nativeCurrentSec += dtSec * effRate;
        if (this.loopActive && this.loopEndSec > this.loopStartSec && this.nativeCurrentSec >= this.loopEndSec) {
          this.nativeCurrentSec = this.loopStartSec;
        }
        this.updateTimeLabels();

        if (!this._statusInFlight && now - this._lastStatusPollMs >= 35) {
          this._statusInFlight = true;
          this._lastStatusPollMs = now;
          this.invoke('player_get_status_cmd')
            .then((st) => {
              if (!st) return;
              if (this.currentTrack && st.trackId === this.currentTrack.id) {
                this.nativeCurrentSec = st.currentSec || 0;
                if (st.durationSec > 0) this.nativeDurationSec = st.durationSec;
                if (Array.isArray(st.vuBands)) this.nativeVuBands = st.vuBands;
                if (st.ended) {
                  this.isPlaying = false;
                  this.syncPlayUi();
                  if (this.autoMix) this.stepTrack(1, true);
                }
              }
            })
            .catch(() => {})
            .finally(() => {
              this._statusInFlight = false;
            });
        }
      }

      this.reelAngle = (this.reelAngle + 2.4 * (1 + this.pitchPct / 100)) % 360;
      if (this.els.reelLeft) this.els.reelLeft.style.transform = `rotate(${this.reelAngle}deg)`;
      if (this.els.reelRight) this.els.reelRight.style.transform = `rotate(${this.reelAngle}deg)`;
      this.drawWaveform();
      this.drawVuFrame();
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }

  isDarkCanvas() {
    return (
      document.documentElement.classList.contains('platform-mac') &&
      Boolean(this._colorSchemeMq?.matches)
    );
  }

  sampleWaveformRange(r0, r1) {
    const wf = this.waveform;
    const peaks = wf?.peaks?.length ? wf.peaks : this.peaks;
    const count = peaks.length || 128;
    const maxIdx = count - 1;
    const f0 = Math.max(0, Math.min(maxIdx, r0 * maxIdx));
    const f1 = Math.max(f0, Math.min(maxIdx, r1 * maxIdx));
    const i0 = Math.floor(f0);
    const i1 = Math.min(maxIdx, Math.floor(f1));

    const hasRms = Boolean(wf?.rms?.length);
    const hasRgb = Boolean(wf?.low?.length && wf?.mid?.length && wf?.high?.length);

    // Zoomed in (< 1 bin per pixel): smooth linear interpolation between adjacent bins
    if (f1 - f0 < 1) {
      const iNext = Math.min(maxIdx, i0 + 1);
      const frac = f0 - i0;
      const lerp = (a, b) => a + (b - a) * frac;
      const p0 = peaks[i0] ?? 0.25;
      const p1 = peaks[iNext] ?? p0;
      const peak = Math.max(0.02, Math.min(1, lerp(p0, p1)));
      const r0v = hasRms ? (wf.rms[i0] ?? p0 * 0.65) : p0 * 0.65;
      const r1v = hasRms ? (wf.rms[iNext] ?? p1 * 0.65) : p1 * 0.65;
      const rms = Math.max(0.015, Math.min(peak, lerp(r0v, r1v)));
      const low = hasRgb ? lerp(wf.low[i0] ?? 180, wf.low[iNext] ?? 180) : 160;
      const mid = hasRgb ? lerp(wf.mid[i0] ?? 160, wf.mid[iNext] ?? 160) : 190;
      const high = hasRgb ? lerp(wf.high[i0] ?? 110, wf.high[iNext] ?? 110) : 130;
      return { peak, rms, low, mid, high };
    }

    // Overview / zoomed out (>= 1 bin per pixel): preserve transient peak max + amplitude-weighted spectrum
    let maxPeak = 0;
    let sumRms = 0;
    let sumWeight = 0;
    let sumLow = 0;
    let sumMid = 0;
    let sumHigh = 0;
    for (let i = i0; i <= i1; i++) {
      const p = peaks[i] ?? 0.25;
      if (p > maxPeak) maxPeak = p;
      const r = hasRms ? (wf.rms[i] ?? p * 0.65) : p * 0.65;
      const weight = Math.max(0.02, p);
      sumRms += r;
      sumWeight += weight;
      if (hasRgb) {
        sumLow += (wf.low[i] ?? 180) * weight;
        sumMid += (wf.mid[i] ?? 160) * weight;
        sumHigh += (wf.high[i] ?? 110) * weight;
      }
    }
    const spanN = Math.max(1, i1 - i0 + 1);
    const peak = Math.max(0.02, Math.min(1, maxPeak));
    const rms = Math.max(0.015, Math.min(peak, sumRms / spanN));
    return {
      peak,
      rms,
      low: hasRgb ? sumLow / sumWeight : 160,
      mid: hasRgb ? sumMid / sumWeight : 190,
      high: hasRgb ? sumHigh / sumWeight : 130,
    };
  }

  bandRgb(low, mid, high, isPlayed, isDark) {
    const sum = low + mid + high || 1;
    // Rekordbox/Serato 3-band spectral RGB:
    // Bass (<200Hz): crimson/orange-red | Mid (200-2.4kHz): emerald green | High (>2.4kHz): electric ice-blue
    const wl = low / sum;
    const wm = mid / sum;
    const wh = high / sum;
    let r = isDark
      ? wl * 255 + wm * 34 + wh * 56
      : wl * 224 + wm * 14 + wh * 12;
    let g = isDark
      ? wl * 66 + wm * 226 + wh * 172
      : wl * 44 + wm * 162 + wh * 116;
    let b = isDark
      ? wl * 32 + wm * 132 + wh * 255
      : wl * 18 + wm * 92 + wh * 224;

    if (isPlayed) {
      if (isDark) {
        r = Math.min(255, r * 1.12 + 18);
        g = Math.min(255, g * 1.06 + 8);
        b = Math.min(255, b * 1.04 + 6);
      } else {
        r = Math.max(0, r * 0.86);
        g = Math.max(0, g * 0.86);
        b = Math.max(0, b * 0.86);
      }
    }
    return `${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}`;
  }

  drawWaveform() {
    const canvas = this.els.waveCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth || 480;
    const h = canvas.clientHeight || 96;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }

    const isDark = this.isDarkCanvas();
    const dur = this.getTrackDurationSec();
    const curSec = this.getCurrentTimeSec();
    const { startSec, endSec, spanSec } = this.getVisibleWindow(dur || 180);
    const topBandH = 18;
    const waveTop = topBandH + 2;
    const waveH = Math.max(28, h - waveTop - 2);
    const midY = waveTop + waveH / 2;
    const effDur = dur > 0 ? dur : 180;
    const stepPx = Math.max(0.5, 1 / dpr);
    const cols = Math.max(80, Math.ceil(w / stepPx));

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    // 1. Top zone: Overview strip when zoomed (>1x), or crisp Time Ruler when 1x
    ctx.fillStyle = isDark ? 'rgba(255, 255, 255, 0.04)' : 'rgba(18, 24, 38, 0.045)';
    ctx.fillRect(0, 0, w, topBandH);

    if (dur > 0 && this.zoom > 1) {
      const ovCols = Math.max(120, Math.min(Math.floor(w * dpr), 640));
      const ovStep = w / ovCols;
      for (let i = 0; i < ovCols; i++) {
        const s = this.sampleWaveformRange(i / ovCols, (i + 1) / ovCols);
        const bh = Math.max(1.5, s.peak * (topBandH - 3));
        const rgb = this.bandRgb(s.low, s.mid, s.high, ((i + 0.5) / ovCols) * dur <= curSec, isDark);
        ctx.fillStyle = `rgba(${rgb}, ${isDark ? 0.78 : 0.84})`;
        ctx.fillRect(i * ovStep, topBandH - bh - 1, ovStep + 0.3, bh);
      }
      const vx0 = (startSec / dur) * w;
      const vw = Math.max(8, (spanSec / dur) * w);
      ctx.fillStyle = isDark ? 'rgba(94, 234, 212, 0.16)' : 'rgba(0, 102, 204, 0.13)';
      ctx.fillRect(vx0, 0, vw, topBandH);
      ctx.strokeStyle = isDark ? 'rgba(94, 234, 212, 0.85)' : 'rgba(0, 102, 204, 0.82)';
      ctx.lineWidth = 1;
      ctx.strokeRect(vx0 + 0.5, 0.5, vw - 1, topBandH - 1);
    } else if (dur > 0) {
      const tickStep = dur <= 90 ? 15 : dur <= 260 ? 30 : 60;
      ctx.font = '600 9px ui-monospace, monospace';
      ctx.textBaseline = 'middle';
      ctx.textAlign = 'left';
      for (let t = tickStep; t < dur - 5; t += tickStep) {
        const tx = (t / dur) * w;
        ctx.fillStyle = isDark ? 'rgba(148, 163, 184, 0.16)' : 'rgba(18, 24, 38, 0.12)';
        ctx.fillRect(tx, topBandH, 1, h - topBandH);
        ctx.fillStyle = isDark ? 'rgba(203, 213, 225, 0.72)' : 'rgba(55, 65, 81, 0.78)';
        ctx.fillText(formatTime(t), tx + 3, topBandH / 2);
      }
    }

    // Center symmetry axis + structural divider
    ctx.fillStyle = isDark ? 'rgba(94, 234, 212, 0.22)' : 'rgba(18, 24, 38, 0.14)';
    ctx.fillRect(0, topBandH, w, 1);
    ctx.fillStyle = isDark ? 'rgba(148, 163, 184, 0.22)' : 'rgba(18, 24, 38, 0.14)';
    ctx.fillRect(0, midY, w, 1);

    // Zoomed time markers (rendered underneath wave; crisp BeatGrid rendered over wave below)
    if (dur > 0 && this.zoom > 1) {
      const secStep = this.zoom >= 16 ? 1 : this.zoom >= 8 ? 2 : this.zoom >= 4 ? 5 : 10;
      const firstTick = Math.ceil(startSec / secStep) * secStep;
      ctx.font = '600 9px ui-monospace, monospace';
      ctx.textBaseline = 'bottom';
      ctx.textAlign = 'left';
      for (let t = firstTick; t < endSec; t += secStep) {
        const gx = ((t - startSec) / spanSec) * w;
        ctx.fillStyle = isDark ? 'rgba(148, 163, 184, 0.14)' : 'rgba(18, 24, 38, 0.10)';
        ctx.fillRect(gx, waveTop, 1, waveH);
        ctx.fillStyle = isDark ? 'rgba(203, 213, 225, 0.56)' : 'rgba(55, 65, 81, 0.65)';
        ctx.fillText(formatTime(t), gx + 3, h - 2);
      }
    }

    // 2. High-DPI Continuous 3-Band Spectral Waveform (Rekordbox/Serato layered peaks + RMS + treble crest)
    const drawW = stepPx + 0.28;
    const maxWaveAmp = waveH - 4;
    for (let i = 0; i < cols; i++) {
      const colRatio0 = i / cols;
      const colRatio1 = (i + 1) / cols;
      const tSec0 = startSec + colRatio0 * spanSec;
      const tSec1 = startSec + colRatio1 * spanSec;
      const r0 = Math.max(0, Math.min(1, tSec0 / effDur));
      const r1 = Math.max(r0, Math.min(1, tSec1 / effDur));
      const bin = this.sampleWaveformRange(r0, r1);

      const x = i * stepPx;
      const tMid = (tSec0 + tSec1) * 0.5;
      const isPlayed = dur > 0 && tMid <= curSec;
      const isHover =
        this.hoverRatio !== null &&
        (this.hoverY === null || this.hoverY > topBandH || this.zoom === 1) &&
        Math.abs((colRatio0 + colRatio1) * 0.5 - this.hoverRatio) < 0.005;
      const rgb = this.bandRgb(bin.low, bin.mid, bin.high, isPlayed, isDark);

      const peakH = Math.max(1.5, bin.peak * maxWaveAmp);
      const rmsH = Math.max(1.2, bin.rms * maxWaveAmp);

      // Outer transient peak silhouette
      ctx.fillStyle = isHover
        ? (isDark ? 'rgba(255, 255, 255, 0.92)' : 'rgba(18, 24, 38, 0.85)')
        : `rgba(${rgb}, ${isPlayed ? (isDark ? 0.54 : 0.44) : (isDark ? 0.42 : 0.34)})`;
      ctx.fillRect(x, midY - peakH / 2, drawW, peakH);

      // Dense RMS body
      ctx.fillStyle = isHover
        ? (isDark ? '#ffffff' : '#0f172a')
        : `rgba(${rgb}, ${isPlayed ? 0.96 : (isDark ? 0.84 : 0.88)})`;
      ctx.fillRect(x, midY - rmsH / 2, drawW, rmsH);

      // Subtle treble transient shimmer (hi-hats / claps)
      if (!isHover && bin.high > 160 && bin.high >= bin.low * 0.85) {
        const hiH = Math.max(1, rmsH * 0.42);
        ctx.fillStyle = isDark
          ? `rgba(186, 238, 255, ${isPlayed ? 0.52 : 0.38})`
          : `rgba(10, 110, 224, ${isPlayed ? 0.45 : 0.35})`;
        ctx.fillRect(x, midY - hiH / 2, drawW, hiH);
      }
    }

    // 2b. Crisp BeatGrid overlay (visible downbeat 1.1 bars + beat ticks on top of waveform when zoomed)
    if (dur > 0 && this.zoom > 1) {
      const trackBpm = this.currentTrack?.bpm || 0;
      const ticks = this.getBeatGridVisibleTicks(startSec, endSec, dur, trackBpm);
      if (ticks.length > 0 && ticks.length <= 120) {
        const hasRealGrid = Array.isArray(this.currentTrack?.beatGrid) && this.currentTrack.beatGrid.length > 0;
        for (const tick of ticks) {
          const bx = ((tick.sec - startSec) / spanSec) * w;
          if (tick.isBar) {
            ctx.fillStyle = hasRealGrid
              ? (isDark ? 'rgba(248, 250, 252, 0.52)' : 'rgba(15, 23, 42, 0.48)')
              : (isDark ? 'rgba(248, 250, 252, 0.30)' : 'rgba(15, 23, 42, 0.28)');
            ctx.fillRect(bx, waveTop, 1.25, waveH);
            // Red downbeat marker at top edge of bar 1.1 (Rekordbox / Engine / Serato convention)
            ctx.fillStyle = hasRealGrid ? '#ef4444' : 'rgba(239, 68, 68, 0.55)';
            ctx.fillRect(bx - 1.5, waveTop, 4, 5);
          } else {
            ctx.fillStyle = hasRealGrid
              ? (isDark ? 'rgba(255, 255, 255, 0.22)' : 'rgba(15, 23, 42, 0.18)')
              : (isDark ? 'rgba(255, 255, 255, 0.12)' : 'rgba(15, 23, 42, 0.10)');
            ctx.fillRect(bx, waveTop, 1, waveH);
          }
        }
      }
    }

    // 3. Active 4-Beat Loop Highlight + Hot Cue Markers + Flags
    if (dur > 0 && this.loopActive && this.loopEndSec > this.loopStartSec) {
      const lx0 = Math.max(0, Math.min(w, ((this.loopStartSec - startSec) / spanSec) * w));
      const lx1 = Math.max(0, Math.min(w, ((this.loopEndSec - startSec) / spanSec) * w));
      if (lx1 > lx0) {
        ctx.fillStyle = isDark ? 'rgba(251, 191, 36, 0.16)' : 'rgba(217, 119, 6, 0.16)';
        ctx.fillRect(lx0, waveTop, lx1 - lx0, waveH);
        ctx.strokeStyle = isDark ? 'rgba(251, 191, 36, 0.72)' : 'rgba(217, 119, 6, 0.78)';
        ctx.lineWidth = 1;
        ctx.strokeRect(lx0 + 0.5, waveTop + 0.5, Math.max(1, lx1 - lx0 - 1), waveH - 1);
      }
    }

    if (dur > 0 && this.currentTrack && Array.isArray(this.currentTrack.cuePoints)) {
      const sorted = [...this.currentTrack.cuePoints].sort((a, b) => a.slot - b.slot);
      ctx.font = 'bold 9px ui-monospace, monospace';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      for (const cue of sorted) {
        if (cue.slot < 0 || cue.slot > 7 || !Number.isFinite(cue.positionSec)) continue;
        const color = cue.color || HOT_CUE_COLORS[cue.slot % HOT_CUE_COLORS.length];
        const isActive = this.hoverCueSlot === cue.slot || this.draggingCueSlot === cue.slot;

        // Overview mini cue pin when zoomed
        if (this.zoom > 1) {
          const ox = Math.max(2, Math.min(w - 2, (cue.positionSec / dur) * w));
          ctx.fillStyle = color;
          ctx.fillRect(ox - 1, 1, 2, topBandH - 2);
        }

        if (cue.positionSec < startSec || cue.positionSec > endSec) continue;
        const cx = Math.max(7, Math.min(w - 7, ((cue.positionSec - startSec) / spanSec) * w));

        // Vertical cue line across detail wave
        ctx.fillStyle = color;
        ctx.fillRect(cx - (isActive ? 1.5 : 1), waveTop - 1, isActive ? 3 : 2, waveH + 1);

        // Top flag badge with pad digit 1..8
        const fw = isActive ? 15 : 13;
        const fh = 12;
        const fy = this.zoom > 1 ? waveTop + 1 : 1;
        ctx.beginPath();
        ctx.roundRect(cx - fw / 2, fy, fw, fh, 3);
        ctx.fill();
        if (isActive) {
          ctx.strokeStyle = '#ffffff';
          ctx.lineWidth = 1.2;
          ctx.stroke();
        }
        ctx.fillStyle = '#ffffff';
        ctx.fillText(String(cue.slot + 1), cx, fy + fh / 2 + 0.5);
      }
    }

    // 4. Playhead Needle
    if (dur > 0) {
      const needleColor = isDark ? '#fbbf24' : '#d9530f';
      if (this.zoom > 1) {
        const opx = (curSec / dur) * w;
        ctx.fillStyle = needleColor;
        ctx.fillRect(opx - 1, 0, 2, topBandH);
      }
      if (curSec >= startSec && curSec <= endSec) {
        const px = ((curSec - startSec) / spanSec) * w;
        ctx.fillStyle = isDark ? 'rgba(0, 0, 0, 0.45)' : 'rgba(255, 255, 255, 0.7)';
        ctx.fillRect(px - 2, this.zoom > 1 ? waveTop : 0, 4, this.zoom > 1 ? waveH + 2 : h);
        ctx.fillStyle = needleColor;
        ctx.fillRect(px - 1, this.zoom > 1 ? waveTop : 0, 2, this.zoom > 1 ? waveH + 2 : h);
      }
    }

    // 5. Hover Scrub Timestamp Pill
    if (dur > 0 && this.hoverRatio !== null) {
      const hoverSec = this.xRatioToTrackSec(this.hoverRatio, this.hoverY, dur);
      const label = formatCueTime(hoverSec);
      const hx = Math.max(24, Math.min(w - 24, this.hoverRatio * w));
      ctx.font = 'bold 9.5px ui-monospace, monospace';
      const pillW = 44;
      const pillH = 14;
      const pillY = h - pillH - 2;
      ctx.fillStyle = isDark ? 'rgba(10, 16, 20, 0.92)' : 'rgba(255, 255, 255, 0.94)';
      ctx.beginPath();
      ctx.roundRect(hx - pillW / 2, pillY, pillW, pillH, 4);
      ctx.fill();
      ctx.strokeStyle = isDark ? 'rgba(94, 234, 212, 0.65)' : 'rgba(0, 102, 204, 0.48)';
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.fillStyle = isDark ? '#eef7f6' : '#12141a';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(label, hx, pillY + pillH / 2 + 0.5);
    }

    ctx.restore();
  }

  drawVuIdle() {
    const canvas = this.els.vuCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth || 130;
    const h = canvas.clientHeight || 40;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);
    const isDark = this.isDarkCanvas();
    const bars = 12;
    const bw = (w - (bars - 1) * 2) / bars;
    for (let i = 0; i < bars; i++) {
      ctx.fillStyle = isDark ? 'rgba(148,163,184,0.18)' : 'rgba(18,24,38,0.14)';
      ctx.fillRect(i * (bw + 2), h - 4, bw, 4);
    }
    ctx.restore();
  }

  drawVuFrame() {
    const canvas = this.els.vuCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth || 130;
    const h = canvas.clientHeight || 40;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    let hasLive = false;
    if (this.nativeMode && Array.isArray(this.nativeVuBands)) {
      hasLive = this.nativeVuBands.some((v) => v > 0.005);
    } else if (this.analyser && this.freqData) {
      this.analyser.getByteFrequencyData(this.freqData);
      hasLive = this.freqData.some((v) => v > 0);
    }

    const bars = 12;
    const bw = (w - (bars - 1) * 2) / bars;
    const nowSec = performance.now() / 1000;
    for (let i = 0; i < bars; i++) {
      let val = 0.25;
      if (this.nativeMode && hasLive) {
        val = Math.min(1, Math.max(0.06, (this.nativeVuBands[i] || 0) * 1.05));
      } else if (hasLive && this.freqData) {
        const bin = Math.min(this.freqData.length - 1, Math.floor((i / bars) * (this.freqData.length * 0.75)));
        val = this.freqData[bin] / 255;
      } else {
        // Fallback animated energy pulse synced to peak index
        const dur = this.getTrackDurationSec() || 180;
        const pIdx = Math.floor((this.getCurrentTimeSec() / Math.max(1, dur)) * this.peaks.length) % this.peaks.length;
        const base = this.peaks[pIdx] || 0.5;
        val = Math.min(1, Math.max(0.12, base * (0.55 + 0.45 * Math.sin(nowSec * 9 + i * 0.7))));
      }
      const bh = Math.max(3, val * (h - 2));
      const isDark = this.isDarkCanvas();
      ctx.fillStyle = val > 0.8
        ? (isDark ? '#f43f5e' : '#d9263e')
        : val > 0.55
          ? (isDark ? '#fbbf24' : '#d97706')
          : (isDark ? '#34d399' : '#168a46');
      ctx.fillRect(i * (bw + 2), h - bh, bw, bh);
    }
    ctx.restore();
  }
}

export function formatTime(seconds) {
  if (!Number.isFinite(seconds) || seconds <= 0) return '00:00';
  const s = Math.floor(seconds);
  const mins = Math.floor(s / 60);
  const secs = s % 60;
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

function formatCueTime(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return '00:00';
  const mins = Math.floor(seconds / 60);
  const rem = seconds - mins * 60;
  const whole = Math.floor(rem);
  const tenths = Math.floor((rem - whole) * 10);
  return `${String(mins).padStart(2, '0')}:${String(whole).padStart(2, '0')}.${tenths}`;
}
