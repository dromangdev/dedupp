// Camelot Wheel, Harmonic Compatibility & BPM Energy Curve Renderer

export const CAMELOT_COLORS = {
  '1A': '#0f766e', '1B': '#0d9488',
  '2A': '#0369a1', '2B': '#0284c7',
  '3A': '#1d4ed8', '3B': '#2563eb',
  '4A': '#6d28d9', '4B': '#7c3aed',
  '5A': '#a21caf', '5B': '#c026d3',
  '6A': '#be123c', '6B': '#e11d48',
  '7A': '#c2410c', '7B': '#ea580c',
  '8A': '#a16207', '8B': '#ca8a04',
  '9A': '#4d7c0f', '9B': '#65a30d',
  '10A': '#15803d', '10B': '#16a34a',
  '11A': '#047857', '11B': '#059669',
  '12A': '#0e7490', '12B': '#0891b2',
};

const ALIAS_TO_CAMELOT = {
  '1A': '1A', '6M': '1A', 'ABM': '1A', 'G#M': '1A',
  '2A': '2A', '7M': '2A', 'EBM': '2A', 'D#M': '2A',
  '3A': '3A', '8M': '3A', 'BBM': '3A', 'A#M': '3A',
  '4A': '4A', '9M': '4A', 'FM': '4A',
  '5A': '5A', '10M': '5A', 'CM': '5A',
  '6A': '6A', '11M': '6A', 'GM': '6A',
  '7A': '7A', '12M': '7A', 'DM': '7A',
  '8A': '8A', '1M': '8A', 'AM': '8A',
  '9A': '9A', '2M': '9A', 'EM': '9A',
  '10A': '10A', '3M': '10A', 'BM': '10A',
  '11A': '11A', '4M': '11A', 'F#M': '11A', 'GBM': '11A',
  '12A': '12A', '5M': '12A', 'C#M': '12A', 'DBM': '12A',
  '1B': '1B', '6D': '1B', 'B': '1B',
  '2B': '2B', '7D': '2B', 'F#': '2B', 'GB': '2B', 'FS': '2B',
  '3B': '3B', '8D': '3B', 'C#': '3B', 'DB': '3B',
  '4B': '4B', '9D': '4B', 'G#': '4B', 'AB': '4B',
  '5B': '5B', '10D': '5B', 'D#': '5B', 'EB': '5B',
  '6B': '6B', '11D': '6B', 'A#': '6B', 'BB': '6B',
  '7B': '7B', '12D': '7B', 'F': '7B',
  '8B': '8B', '1D': '8B', 'C': '8B',
  '9B': '9B', '2D': '9B', 'G': '9B',
  '10B': '10B', '3D': '10B', 'D': '10B',
  '11B': '11B', '4D': '11B', 'A': '11B',
  '12B': '12B', '5D': '12B', 'E': '12B',
};

export function normalizeToCamelot(raw) {
  if (!raw) return '';
  let clean = String(raw)
    .replaceAll('♯', '#')
    .replaceAll('♭', 'b')
    .trim()
    .toUpperCase()
    .replace(/[\s_-]+/g, '');
  if (!clean) return '';
  if (/^0\d[ABDM]$/.test(clean)) clean = clean.slice(1);
  if (clean.endsWith('MINOR')) clean = clean.slice(0, -5) + 'M';
  else if (clean.endsWith('MIN')) clean = clean.slice(0, -3) + 'M';
  else if (clean.endsWith('MAJOR')) clean = clean.slice(0, -5);
  else if (clean.endsWith('MAJ')) clean = clean.slice(0, -3);
  return ALIAS_TO_CAMELOT[clean] || raw.trim();
}

export function parseCamelot(raw) {
  const code = normalizeToCamelot(raw);
  const m = /^(\d{1,2})([AB])$/.exec(code);
  if (!m) return null;
  const num = Number(m[1]);
  const mode = m[2];
  if (num < 1 || num > 12) return null;
  const color = CAMELOT_COLORS[code] || '#93c5fd';
  return { code, num, mode, color };
}

export function isBpmCompatible(refBpm, targetBpm, pctTolerance = 0.06) {
  if (!refBpm || !targetBpm || refBpm <= 0 || targetBpm <= 0) return false;
  const candidates = [targetBpm, targetBpm * 2, targetBpm * 0.5];
  return candidates.some((b) => Math.abs(b - refBpm) / refBpm <= pctTolerance);
}

/**
 * Computes Camelot harmonic compatibility between a reference track and a target track.
 * Returns { score: 0..4, label, camelot, bpmOk }
 */
export function evaluateHarmonicMatch(refTrack, targetTrack) {
  const refKey = parseCamelot(refTrack?.musicalKey);
  const tgtKey = parseCamelot(targetTrack?.musicalKey);
  const bpmOk = isBpmCompatible(refTrack?.bpm, targetTrack?.bpm);

  if (!refKey || !tgtKey) {
    return { score: bpmOk ? 1 : 0, relation: bpmOk ? 'bpm' : 'none', camelot: tgtKey, bpmOk };
  }

  let keyScore = 0;
  let relation = 'none';
  const diff = Math.abs(refKey.num - tgtKey.num);
  const dist = Math.min(diff, 12 - diff);

  if (refKey.num === tgtKey.num && refKey.mode === tgtKey.mode) {
    keyScore = 3;
    relation = 'exact';
  } else if (refKey.num === tgtKey.num && refKey.mode !== tgtKey.mode) {
    keyScore = 2;
    relation = 'relative';
  } else if (dist === 1 && refKey.mode === tgtKey.mode) {
    keyScore = 2;
    relation = 'adjacent';
  } else if (dist === 2 && refKey.mode === tgtKey.mode) {
    keyScore = 1;
    relation = 'energy';
  }

  return {
    score: keyScore + (bpmOk ? 1 : 0),
    keyScore,
    relation,
    camelot: tgtKey,
    bpmOk,
  };
}

/**
 * Nearest-neighbor harmonic + BPM DJ setlist orderer.
 */
export function sortTracksHarmonically(tracks, anchorId = null) {
  if (!Array.isArray(tracks) || tracks.length <= 2) return [...tracks];
  const remaining = [...tracks];
  let startIdx = anchorId ? remaining.findIndex((t) => t.id === anchorId) : -1;
  if (startIdx < 0) {
    // Pick lowest non-zero BPM or first track
    startIdx = 0;
    let lowest = Infinity;
    remaining.forEach((t, i) => {
      if (t.bpm > 0 && t.bpm < lowest) {
        lowest = t.bpm;
        startIdx = i;
      }
    });
  }

  const ordered = [remaining.splice(startIdx, 1)[0]];
  while (remaining.length > 0) {
    const prev = ordered[ordered.length - 1];
    let bestIdx = 0;
    let bestCost = Infinity;

    for (let i = 0; i < remaining.length; i++) {
      const cand = remaining[i];
      const match = evaluateHarmonicMatch(prev, cand);
      let cost = (4 - match.keyScore) * 10;
      if (prev.bpm > 0 && cand.bpm > 0) {
        const directDiff = Math.abs(cand.bpm - prev.bpm);
        const halfDiff = Math.abs(cand.bpm * 0.5 - prev.bpm);
        const dblDiff = Math.abs(cand.bpm * 2 - prev.bpm);
        cost += Math.min(directDiff, halfDiff, dblDiff) * 0.8;
        if (cand.bpm < prev.bpm - 4) cost += 2; // gentle upward energy bias
      }
      if (cost < bestCost) {
        bestCost = cost;
        bestIdx = i;
      }
    }
    ordered.push(remaining.splice(bestIdx, 1)[0]);
  }
  return ordered;
}

export function renderCamelotBadgeHtml(rawKey) {
  if (!rawKey) return '<span class="studio-muted">—</span>';
  const parsed = parseCamelot(rawKey);
  if (!parsed) {
    return `<span class="camelot-pill camelot-pill--raw">${escapeBadgeText(rawKey)}</span>`;
  }
  return `<span class="camelot-pill" style="--camelot-c:${parsed.color};border-color:${parsed.color};color:${parsed.color};background:${parsed.color}16;">${parsed.code}</span>`;
}

function escapeBadgeText(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

/**
 * Draws the smooth BPM & Camelot Key Trajectory curve inside <canvas>.
 */
export function renderEnergyCurve(canvas, tracks, selectedTrackId = null) {
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const isDark =
    document.documentElement.classList.contains('platform-mac') &&
    Boolean(window.matchMedia?.('(prefers-color-scheme: dark)').matches);

  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = canvas.clientWidth || 560;
  const h = canvas.clientHeight || 86;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);

  if (!tracks || tracks.length === 0) {
    canvas._curvePts = [];
    ctx.fillStyle = isDark ? 'rgba(169, 186, 196, 0.75)' : 'rgba(63, 68, 80, 0.75)';
    ctx.font = '12px "JetBrains Mono", ui-monospace, monospace';
    const emptyMsg = window.DeduppI18n?.t('studio.curve_empty') || 'NO SIGNAL // ADD TRACKS TO PLOT BPM / CAMELOT CURVE';
    ctx.fillText(emptyMsg, 14, h / 2 + 4);
    ctx.restore();
    return;
  }

  const bpms = tracks.map((t) => (t.bpm > 0 ? t.bpm : null));
  const validBpms = bpms.filter((b) => b !== null);
  const minBpm = validBpms.length ? Math.min(...validBpms) - 4 : 110;
  const maxBpm = validBpms.length ? Math.max(...validBpms) + 4 : 140;
  const span = Math.max(8, maxBpm - minBpm);

  const padX = 22;
  const padY = 17;
  const innerW = Math.max(20, w - padX * 2);
  const innerH = Math.max(20, h - padY * 2);

  // Oscilloscope reticle guides
  ctx.strokeStyle = isDark ? 'rgba(94, 234, 212, 0.12)' : 'rgba(18, 24, 38, 0.10)';
  ctx.lineWidth = 1;
  [0.25, 0.5, 0.75].forEach((ratio) => {
    const gy = padY + innerH * ratio;
    ctx.beginPath();
    ctx.moveTo(padX, gy);
    ctx.lineTo(w - padX, gy);
    ctx.stroke();
  });

  const strokeAccent = isDark ? '#5eead4' : '#006d9c';
  const pts = tracks.map((t, i) => {
    const x = tracks.length === 1 ? w / 2 : padX + (i / (tracks.length - 1)) * innerW;
    const b = t.bpm > 0 ? t.bpm : (minBpm + maxBpm) / 2;
    const norm = (b - minBpm) / span;
    const y = padY + innerH * (1 - norm);
    const cam = parseCamelot(t.musicalKey);
    return { x, y, bpm: t.bpm, color: cam ? cam.color : strokeAccent, code: cam ? cam.code : '', track: t };
  });
  canvas._curvePts = pts;

  // Area gradient under curve
  const grad = ctx.createLinearGradient(0, padY, 0, h - padY);
  grad.addColorStop(0, isDark ? 'rgba(94, 234, 212, 0.32)' : 'rgba(0, 109, 156, 0.22)');
  grad.addColorStop(1, isDark ? 'rgba(94, 234, 212, 0.02)' : 'rgba(0, 109, 156, 0.02)');

  ctx.beginPath();
  ctx.moveTo(pts[0].x, h - padY);
  pts.forEach((p) => ctx.lineTo(p.x, p.y));
  ctx.lineTo(pts[pts.length - 1].x, h - padY);
  ctx.closePath();
  ctx.fillStyle = grad;
  ctx.fill();

  // Stroke polyline
  ctx.beginPath();
  ctx.moveTo(pts[0].x, pts[0].y);
  for (let i = 1; i < pts.length; i++) {
    const xc = (pts[i - 1].x + pts[i].x) / 2;
    const yc = (pts[i - 1].y + pts[i].y) / 2;
    ctx.quadraticCurveTo(pts[i - 1].x, pts[i - 1].y, xc, yc);
  }
  ctx.lineTo(pts[pts.length - 1].x, pts[pts.length - 1].y);
  ctx.strokeStyle = strokeAccent;
  ctx.lineWidth = 2;
  ctx.stroke();

  // Nodes colored by Camelot key with high-contrast rings
  pts.forEach((p) => {
    const isSel = selectedTrackId && p.track.id === selectedTrackId;
    ctx.beginPath();
    ctx.arc(p.x, p.y, isSel ? 6 : 4, 0, Math.PI * 2);
    ctx.fillStyle = isSel ? '#e65119' : p.color;
    ctx.fill();
    ctx.strokeStyle = isSel ? '#ffffff' : (isDark ? 'rgba(255, 255, 255, 0.72)' : 'rgba(18, 24, 38, 0.55)');
    ctx.lineWidth = isSel ? 2 : 1;
    ctx.stroke();
    if ((p.bpm > 0 && tracks.length <= 18) || isSel) {
      ctx.fillStyle = isDark ? '#e2f5f3' : '#12141a';
      ctx.font = '700 9.5px "JetBrains Mono", ui-monospace, monospace';
      const label = p.bpm > 0 ? `${Math.round(p.bpm)}` : p.code;
      ctx.fillText(label, p.x - 10, Math.max(11, p.y - 8));
    }
  });

  ctx.restore();
}
