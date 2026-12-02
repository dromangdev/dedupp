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

export function isEnergyCueName(name) {
  const trimmed = String(name || '').trim();
  if (!trimmed) return false;
  return /^energy(?:\s*:?\s*\d+)?$/i.test(trimmed);
}

export class WaveformDeckController {
  constructor(invokeFn, options = {}) {
    this.invoke = invokeFn;
    this.onTrackChange = options.onTrackChange || (() => {});
    this.onCuesChange = options.onCuesChange || options.onTrackChange || (() => {});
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
    this.volume = 0.9;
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
      clearEnergyBtn: document.getElementById('vfd-btn-clear-energy'),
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

    this.els.playBtn?.addEventListener('click', () => this.togglePlay());
    this.els.prevBtn?.addEventListener('click', () => this.stepTrack(-1));
    this.els.nextBtn?.addEventListener('click', () => this.stepTrack(1));
    this.els.back15Btn?.addEventListener('click', () => this.seekDelta(-15));
    this.els.fwd15Btn?.addEventListener('click', () => this.seekDelta(15));
    this.els.clearEnergyBtn?.addEventListener('click', () => this.clearEnergyCues());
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
      this.audio.volume = this.volume;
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

  clearEnergyCues() {
    if (!this.currentTrack) return;
    const cues = this.ensureCueArray();
    const filtered = cues.filter((c) => !isEnergyCueName(c.name));
    if (filtered.length === cues.length) return;
    this.currentTrack.cuePoints = filtered;
    if (this.editingCueSlot !== null && !this.getCue(this.editingCueSlot)) {
      this.closeCueEditor();
    }
    this.notifyCuesChanged();
  }

  clearAllCues() {
    if (!this.currentTrack) return;
    const cues = this.ensureCueArray();
    if (!cues.length) return;
    this.currentTrack.cuePoints = [];
    this.closeCueEditor();
    this.notifyCuesChanged();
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
        mainBtn.title = `Pad ${slot + 1} (Tecla ${slot + 1}) · Shift+Clic para borrar`;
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
        editBtn.title = `Editar Cue ${slot + 1}`;
        editBtn.textContent = '✎';
        editBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          this.openCueEditor(slot);
        });

        const delBtn = document.createElement('button');
        delBtn.type = 'button';
        delBtn.className = 'vfd-cue-mini';
        delBtn.title = `Borrar Cue ${slot + 1}`;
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
    const hasEnergyCues = allCues.some((c) => isEnergyCueName(c.name));
    if (this.els.addCueBtn) {
      this.els.addCueBtn.disabled = !hasTrack;
    }
    if (this.els.clearEnergyBtn) {
      this.els.clearEnergyBtn.disabled = !hasTrack || !hasEnergyCues;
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
      if (this.els.title) this.els.title.textContent = 'DECK VACÍO — SELECCIONA UNA PISTA';
      if (this.els.artist) this.els.artist.textContent = 'Haz clic en ▶ en cualquier fila o arrastra archivos';
      if (this.els.bpm) this.els.bpm.textContent = '--- BPM';
      if (this.els.key) this.els.key.textContent = 'KEY --';
      return;
    }
    if (this.els.title) this.els.title.textContent = t.title || t.filename;
    if (this.els.artist) this.els.artist.textContent = `${t.artist || 'Unknown'} · ${t.genre || t.extension || 'AUDIO'}`;
    const effBpm = t.bpm > 0 ? (t.bpm * (1 + this.pitchPct / 100)).toFixed(1) : '---';
    if (this.els.bpm) this.els.bpm.textContent = `${effBpm} BPM`;
    if (this.els.key) this.els.key.textContent = t.musicalKey ? `KEY ${t.musicalKey}` : 'KEY --';
    this.updateArtwork();
    this.updateTimeLabels();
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

    // Beatgrid & zoomed time markers
    if (dur > 0 && this.zoom > 1) {
      const trackBpm = this.currentTrack?.bpm || 0;
      if (trackBpm >= 60 && trackBpm <= 210) {
        const beatSec = 60 / trackBpm;
        const beatSpan = spanSec / beatSec;
        if (beatSpan <= 96) {
          const firstBeatIdx = Math.ceil(startSec / beatSec);
          for (let bi = firstBeatIdx; bi * beatSec <= endSec; bi++) {
            const bx = ((bi * beatSec - startSec) / spanSec) * w;
            const isBar = bi % 4 === 0;
            ctx.fillStyle = isBar
              ? (isDark ? 'rgba(255, 255, 255, 0.22)' : 'rgba(18, 24, 38, 0.22)')
              : (isDark ? 'rgba(255, 255, 255, 0.08)' : 'rgba(18, 24, 38, 0.08)');
            ctx.fillRect(bx, waveTop, 1, waveH);
          }
        }
      }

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
        val = Math.min(1, Math.max(0.06, (this.nativeVuBands[i] || 0) * 1.6));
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
