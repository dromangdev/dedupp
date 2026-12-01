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
      playBtn: document.getElementById('vfd-btn-play'),
      prevBtn: document.getElementById('vfd-btn-prev'),
      nextBtn: document.getElementById('vfd-btn-next'),
      back15Btn: document.getElementById('vfd-btn-back15'),
      fwd15Btn: document.getElementById('vfd-btn-fwd15'),
      autoMixBtn: document.getElementById('vfd-btn-automix'),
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

    this.els.playBtn?.addEventListener('click', () => this.togglePlay());
    this.els.prevBtn?.addEventListener('click', () => this.stepTrack(-1));
    this.els.nextBtn?.addEventListener('click', () => this.stepTrack(1));
    this.els.back15Btn?.addEventListener('click', () => this.seekDelta(-15));
    this.els.fwd15Btn?.addEventListener('click', () => this.seekDelta(15));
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
      this.audio.volume = pct / 100;
      if (this.els.volReadout) this.els.volReadout.textContent = `${Math.round(pct)}%`;
    });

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
          const steps = [1, 2, 4, 8];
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
        if (!this.audio.src) return;
        const rect = this.els.waveCanvas.getBoundingClientRect();
        const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
        const y = e.clientY - rect.top;
        const dur = this.getTrackDurationSec();
        if (dur > 0) {
          this.audio.currentTime = this.xRatioToTrackSec(ratio, y, dur);
          this.updateTimeLabels();
          this.drawWaveform();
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

  getTrackDurationSec() {
    if (Number.isFinite(this.audio.duration) && this.audio.duration > 0) {
      return this.audio.duration;
    }
    return this.currentTrack?.durationSec || 0;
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
    const pos = Math.max(0, Math.round((this.audio.currentTime || 0) * 1000) / 1000);
    this.setCue(target, pos);
  }

  triggerCue(slot) {
    if (!this.currentTrack || slot < 0 || slot > 7) return;
    const existing = this.getCue(slot);
    if (existing) {
      const dur = this.getTrackDurationSec();
      const targetSec = dur > 0 ? Math.min(dur, Math.max(0, existing.positionSec)) : Math.max(0, existing.positionSec);
      if (this.audio.src) {
        this.audio.currentTime = targetSec;
        this.updateTimeLabels();
        this.drawWaveform();
      }
      return;
    }
    const pos = Math.max(0, Math.round((this.audio.currentTime || 0) * 1000) / 1000);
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

  setZoom(z) {
    const allowed = [1, 2, 4, 8];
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
    const cur = this.audio.currentTime || 0;
    const startSec = Math.max(0, Math.min(dur - spanSec, cur - spanSec * 0.35));
    return { startSec, endSec: startSec + spanSec, spanSec };
  }

  xRatioToTrackSec(ratio, yOffset, dur) {
    if (!dur || dur <= 0) return 0;
    if (this.zoom > 1 && yOffset !== null && yOffset <= 15) {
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
    if (this.zoom > 1 && y <= 15) {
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
      if (this.audio.src) this.audio.currentTime = cue.positionSec;
    });

    this.els.cueNudgeFwd?.addEventListener('click', () => {
      const cue = this.editingCueSlot !== null ? this.getCue(this.editingCueSlot) : null;
      if (!cue) return;
      this.updateCue(cue.slot, { positionSec: cue.positionSec + 0.05 });
      if (this.audio.src) this.audio.currentTime = cue.positionSec;
    });

    this.els.cueSnap?.addEventListener('click', () => {
      if (this.editingCueSlot === null) return;
      this.updateCue(this.editingCueSlot, { positionSec: this.audio.currentTime || 0 });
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
    if (this.els.addCueBtn) {
      this.els.addCueBtn.disabled = !hasTrack;
    }
    const pads = container.querySelectorAll('.vfd-cue-pad');
    pads.forEach((pad) => {
      const slot = Number(pad.dataset.slot);
      const cue = hasTrack ? this.getCue(slot) : null;
      const isSet = Boolean(cue);
      const color = cue?.color || HOT_CUE_COLORS[slot % HOT_CUE_COLORS.length];
      pad.classList.toggle('is-set', isSet);
      pad.classList.toggle('is-editing', isSet && this.editingCueSlot === slot);
      pad.style.setProperty('--cue-color', color);

      const mainBtn = pad.querySelector('.vfd-cue-main');
      const timeEl = pad.querySelector('.vfd-cue-time');
      const nameEl = pad.querySelector('.vfd-cue-name');
      if (mainBtn) mainBtn.disabled = !hasTrack;
      if (timeEl) timeEl.textContent = cue ? formatCueTime(cue.positionSec) : '--:--';
      if (nameEl) nameEl.textContent = cue ? (cue.name || `Cue ${slot + 1}`) : '+ CUE';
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
    if (this.els.pitchSlider) this.els.pitchSlider.value = String(this.pitchPct);
    if (this.els.pitchReadout) {
      const sign = this.pitchPct > 0 ? '+' : '';
      this.els.pitchReadout.textContent = `${sign}${this.pitchPct.toFixed(1)}%`;
    }
    this.updateTrackReadouts();
  }

  async loadTrack(track, autoPlay = true) {
    if (!track) return;
    if (!Array.isArray(track.cuePoints)) track.cuePoints = [];
    this.currentTrack = track;
    this.closeCueEditor();
    this.onTrackChange(track);
    this.updateTrackReadouts();
    this.syncCuePads();

    try {
      const preview = await this.invoke('get_track_preview_data_cmd', {
        trackId: track.id,
        localPath: track.localPath || null,
        usbRoot: this.getUsbRoot() || null,
        usbRelativePath: track.usbRelativePath || null,
      });

      if (this.currentTrack?.id !== track.id) return; // superseded
      this.peaks = Array.isArray(preview.peaks) && preview.peaks.length ? preview.peaks : new Array(128).fill(0.25);
      this.waveform = preview.waveform && Array.isArray(preview.waveform.peaks) ? preview.waveform : null;
      this.artworkDataUrl = preview.artworkDataUrl || track.artworkDataUrl || null;
      this.updateArtwork();

      if (preview.streamUrl) {
        const wasPlaying = autoPlay;
        this.audio.pause();
        this.audio.src = preview.streamUrl;
        this.audio.playbackRate = 1 + this.pitchPct / 100;
        if (wasPlaying) {
          this.ensureAudioAnalyser();
          if (this.audioCtx?.state === 'suspended') {
            await this.audioCtx.resume().catch(() => {});
          }
          await this.audio.play().catch(() => {});
        }
      } else {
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
    if (!this.audio.src) return;
    const dur = this.audio.duration || this.currentTrack?.durationSec || 0;
    const next = Math.max(0, Math.min(dur || Infinity, (this.audio.currentTime || 0) + sec));
    this.audio.currentTime = next;
    this.updateTimeLabels();
    this.drawWaveform();
  }

  stepTrack(delta, forcePlay = false) {
    const list = this.getPlaylist();
    if (!list.length) return;
    const curIdx = this.currentTrack ? list.findIndex((t) => t.id === this.currentTrack.id) : -1;
    const nextIdx = curIdx < 0 ? 0 : (curIdx + delta + list.length) % list.length;
    this.loadTrack(list[nextIdx], forcePlay || this.isPlaying);
  }

  stop() {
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
    const cur = this.audio.currentTime || 0;
    const dur = Number.isFinite(this.audio.duration) && this.audio.duration > 0
      ? this.audio.duration
      : (this.currentTrack?.durationSec || 0);
    if (this.els.elapsed) this.els.elapsed.textContent = formatTime(cur);
    if (this.els.total) this.els.total.textContent = formatTime(dur);
  }

  startLoop() {
    if (this.rafId) return;
    const tick = () => {
      if (!this.isPlaying) {
        this.rafId = null;
        this.drawVuIdle();
        this.drawWaveform();
        return;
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

  sampleWaveformBin(normRatio) {
    const wf = this.waveform;
    const peaks = wf?.peaks?.length ? wf.peaks : this.peaks;
    const count = peaks.length || 128;
    const pos = Math.max(0, Math.min(count - 1, normRatio * (count - 1)));
    const idx = Math.floor(pos);
    const peak = Math.max(0.03, Math.min(1, peaks[idx] || 0.25));
    const rms = wf?.rms?.length ? Math.max(0.02, Math.min(peak, wf.rms[idx] || peak * 0.65)) : peak * 0.65;
    const low = wf?.low?.length ? (wf.low[idx] ?? 180) : 160;
    const mid = wf?.mid?.length ? (wf.mid[idx] ?? 160) : 190;
    const high = wf?.high?.length ? (wf.high[idx] ?? 110) : 130;
    return { peak, rms, low, mid, high };
  }

  bandRgb(low, mid, high, isPlayed) {
    const sum = low + mid + high || 1;
    // Pioneer/Serato 3-band spectral RGB mix: warm orange-red kicks, mint-gold vocals/synths, ice-blue hats
    const wl = low / sum;
    const wm = mid / sum;
    const wh = high / sum;
    let r = Math.round(wl * 255 + wm * 42 + wh * 96);
    let g = Math.round(wl * 88 + wm * 224 + wh * 176);
    let b = Math.round(wl * 30 + wm * 168 + wh * 255);
    if (isPlayed) {
      r = Math.min(255, Math.round(r * 1.12 + 24));
      g = Math.min(255, Math.round(g * 0.94));
      b = Math.max(20, Math.round(b * 0.78));
    }
    return `${r}, ${g}, ${b}`;
  }

  drawWaveform() {
    const canvas = this.els.waveCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth || 480;
    const h = canvas.clientHeight || 74;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    const dur = this.getTrackDurationSec();
    const curSec = this.audio.currentTime || 0;
    const { startSec, endSec, spanSec } = this.getVisibleWindow(dur || 180);
    const topBandH = 15;
    const waveTop = topBandH + 2;
    const waveH = Math.max(24, h - waveTop - 2);
    const midY = waveTop + waveH / 2;

    // 1. Top zone: Overview strip when zoomed (>1x), or crisp Time Ruler when 1x
    ctx.fillStyle = 'rgba(255, 255, 255, 0.03)';
    ctx.fillRect(0, 0, w, topBandH);

    if (dur > 0 && this.zoom > 1) {
      const ovBars = Math.min(180, Math.floor(w / 3));
      const ovStep = w / ovBars;
      for (let i = 0; i < ovBars; i++) {
        const s = this.sampleWaveformBin(i / ovBars);
        const bh = Math.max(2, s.peak * (topBandH - 3));
        const rgb = this.bandRgb(s.low, s.mid, s.high, (i / ovBars) * dur <= curSec);
        ctx.fillStyle = `rgba(${rgb}, 0.65)`;
        ctx.fillRect(i * ovStep, topBandH - bh - 1, Math.max(1.2, ovStep - 0.5), bh);
      }
      // Highlight visible zoom viewport bracket
      const vx0 = (startSec / dur) * w;
      const vw = Math.max(8, (spanSec / dur) * w);
      ctx.fillStyle = 'rgba(94, 234, 212, 0.16)';
      ctx.fillRect(vx0, 0, vw, topBandH);
      ctx.strokeStyle = 'rgba(94, 234, 212, 0.78)';
      ctx.lineWidth = 1;
      ctx.strokeRect(vx0 + 0.5, 0.5, vw - 1, topBandH - 1);
    } else if (dur > 0) {
      const tickStep = dur <= 90 ? 15 : dur <= 260 ? 30 : 60;
      ctx.font = '600 9px ui-monospace, monospace';
      ctx.textBaseline = 'middle';
      ctx.textAlign = 'left';
      for (let t = tickStep; t < dur - 5; t += tickStep) {
        const tx = (t / dur) * w;
        ctx.fillStyle = 'rgba(148, 163, 184, 0.16)';
        ctx.fillRect(tx, topBandH, 1, h - topBandH);
        ctx.fillStyle = 'rgba(186, 204, 214, 0.58)';
        ctx.fillText(formatTime(t), tx + 3, topBandH / 2);
      }
    }

    // Center symmetry axis + subtle structural divider
    ctx.fillStyle = 'rgba(94, 234, 212, 0.18)';
    ctx.fillRect(0, topBandH, w, 1);
    ctx.fillStyle = 'rgba(148, 163, 184, 0.2)';
    ctx.fillRect(0, midY, w, 1);

    // Subtle vertical sub-grid in zoomed view
    if (dur > 0 && this.zoom > 1) {
      const secStep = this.zoom >= 8 ? 2 : this.zoom >= 4 ? 5 : 10;
      const firstTick = Math.ceil(startSec / secStep) * secStep;
      ctx.font = '600 9px ui-monospace, monospace';
      ctx.textBaseline = 'bottom';
      ctx.textAlign = 'left';
      for (let t = firstTick; t < endSec; t += secStep) {
        const gx = ((t - startSec) / spanSec) * w;
        ctx.fillStyle = 'rgba(148, 163, 184, 0.12)';
        ctx.fillRect(gx, waveTop, 1, waveH);
        ctx.fillStyle = 'rgba(186, 204, 214, 0.45)';
        ctx.fillText(formatTime(t), gx + 3, h - 2);
      }
    }

    // 2. Main Symmetrical Mirrored 3-Band Spectral Waveform
    const colStride = 2.6;
    const cols = Math.max(48, Math.floor(w / colStride));
    const slotW = w / cols;
    const barW = Math.max(1.5, slotW - 0.7);
    const effDur = dur > 0 ? dur : 180;

    for (let i = 0; i < cols; i++) {
      const colRatio = i / cols;
      const tSec = startSec + colRatio * spanSec;
      const normRatio = Math.max(0, Math.min(1, tSec / effDur));
      const bin = this.sampleWaveformBin(normRatio);

      const x = i * slotW;
      const isPlayed = dur > 0 && tSec <= curSec;
      const isHover = this.hoverRatio !== null && (this.hoverY === null || this.hoverY > topBandH || this.zoom === 1) && Math.abs(colRatio - this.hoverRatio) < 0.008;
      const rgb = this.bandRgb(bin.low, bin.mid, bin.high, isPlayed);

      const peakH = Math.max(2, bin.peak * (waveH - 4));
      const rmsH = Math.max(1.5, bin.rms * (waveH - 4));

      // Outer transient peak silhouette
      ctx.fillStyle = isHover
        ? 'rgba(255, 255, 255, 0.92)'
        : `rgba(${rgb}, ${isPlayed ? 0.44 : 0.34})`;
      ctx.fillRect(x, midY - peakH / 2, barW, peakH);

      // Inner dense RMS core
      ctx.fillStyle = isHover
        ? '#ffffff'
        : `rgba(${rgb}, ${isPlayed ? 0.95 : 0.78})`;
      ctx.fillRect(x, midY - rmsH / 2, barW, rmsH);
    }

    // 3. Hot Cue Markers + Flags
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
      if (this.zoom > 1) {
        const opx = (curSec / dur) * w;
        ctx.fillStyle = '#fbbf24';
        ctx.fillRect(opx - 1, 0, 2, topBandH);
      }
      if (curSec >= startSec && curSec <= endSec) {
        const px = ((curSec - startSec) / spanSec) * w;
        ctx.fillStyle = '#fbbf24';
        ctx.fillRect(px - 1, this.zoom > 1 ? waveTop : 0, 2, this.zoom > 1 ? waveH + 2 : h);
      }
    }

    // 5. Hover Scrub Timestamp Pill
    if (dur > 0 && this.hoverRatio !== null) {
      const hoverSec = this.xRatioToTrackSec(this.hoverRatio, this.hoverY, dur);
      const label = formatCueTime(hoverSec);
      const hx = Math.max(24, Math.min(w - 24, this.hoverRatio * w));
      ctx.font = 'bold 9.5px ui-monospace, monospace';
      const pillW = 42;
      const pillH = 13;
      const pillY = h - pillH - 2;
      ctx.fillStyle = 'rgba(10, 16, 20, 0.88)';
      ctx.beginPath();
      ctx.roundRect(hx - pillW / 2, pillY, pillW, pillH, 4);
      ctx.fill();
      ctx.strokeStyle = 'rgba(94, 234, 212, 0.65)';
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.fillStyle = '#eef7f6';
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
    const bars = 12;
    const bw = (w - (bars - 1) * 2) / bars;
    for (let i = 0; i < bars; i++) {
      ctx.fillStyle = 'rgba(148,163,184,0.18)';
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
    if (this.analyser && this.freqData) {
      this.analyser.getByteFrequencyData(this.freqData);
      hasLive = this.freqData.some((v) => v > 0);
    }

    const bars = 12;
    const bw = (w - (bars - 1) * 2) / bars;
    const nowSec = performance.now() / 1000;
    for (let i = 0; i < bars; i++) {
      let val = 0.25;
      if (hasLive) {
        const bin = Math.min(this.freqData.length - 1, Math.floor((i / bars) * (this.freqData.length * 0.75)));
        val = this.freqData[bin] / 255;
      } else {
        // Fallback animated energy pulse synced to peak index
        const dur = this.audio.duration || this.currentTrack?.durationSec || 180;
        const pIdx = Math.floor(((this.audio.currentTime || 0) / Math.max(1, dur)) * this.peaks.length) % this.peaks.length;
        const base = this.peaks[pIdx] || 0.5;
        val = Math.min(1, Math.max(0.12, base * (0.55 + 0.45 * Math.sin(nowSec * 9 + i * 0.7))));
      }
      const bh = Math.max(3, val * (h - 2));
      ctx.fillStyle = val > 0.8 ? '#f43f5e' : val > 0.55 ? '#fbbf24' : '#34d399';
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
