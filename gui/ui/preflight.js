// Dedupp Pre-Flight Cabina Controller
// Cross-platform Hardware, Filesystem, Corrupt Decode, FFT Acoustic, USBANLZ & Tag/WAV Readiness Suite
import { showToast } from './notifications.js';

const PF_STRINGS = {
  es: {
    tab_preflight: 'Pre-Flight Cabina',
    usb_label: 'Unidad USB o Carpeta:',
    browse_btn: 'Examinar…',
    scope_label: 'Alcance del chequeo:',
    scope_all: 'Todo el USB completo',
    scope_active_set: 'Setlist abierto en Studio',
    acoustic_label: 'Auditoría acústica FFT (Falsos lossless, Clipping & Volumen)',
    run_btn: 'Ejecutar Pre-Flight',
    running_btn: 'Analizando…',
    converting_btn: 'Convirtiendo WAV 24-bit…',
    checking_db_btn: 'Comprobando USB y bases DJ…',
    cancel_btn: 'Cancelar',
    profile_heading: 'Cabina / Equipo DJ Destino:',
    prof_nxs2_desc: 'Estándar estricto de club: FAT32 / HFS+ · Máx. 48 kHz / 24-bit',
    prof_3000_desc: 'Pioneer moderno: FAT32 / exFAT · Máx. 96 kHz / 24-bit',
    prof_denon_desc: 'Prime 4 / SC6000: FAT32 / exFAT · FLAC/OGG hasta 192 kHz',
    prof_laptop_desc: 'Cualquier FS · Foco en acústica FFT, audio corrupto y tags',
    verdict_ready: 'CLUB-READY',
    verdict_warn: 'CON ADVERTENCIAS',
    verdict_danger: 'NO APTO CABINA',
    stat_crit: 'Críticos Cabina',
    stat_warn: 'Advertencias',
    stat_fft: 'Acústica FFT',
    stat_tags: 'Tags / Metadatos',
    filter_all: 'Todos',
    filter_crit: '⛔ Críticos',
    filter_warn: '⚠️ Advertencias',
    filter_fft: '🔊 Acústica FFT',
    filter_meta: '🏷️ Metadatos',
    filter_ok: '✅ Aptos',
    search_ph: 'Filtrar por pista, archivo o diagnóstico…',
    th_status: 'Estado',
    th_track: 'Pista / Ruta USB',
    th_spec: 'Formato / Spec',
    th_acoustic: 'Acústica FFT',
    th_diag: 'Diagnóstico & Solución',
    th_actions: 'Acciones',
    sev_critical: '⛔ CRÍTICO',
    sev_warning: '⚠️ AVISO',
    sev_info: 'ℹ️ INFO',
    sev_ok: '✅ OK',
    no_issues_row: 'Apto para cabina sin incidencias',
    no_clip: 'Sin clip',
    peak_word: 'Pico',
    empty_title: 'Tu USB, a prueba de cabina antes del bolo',
    empty_desc: 'Elige tu equipo destino arriba (CDJ-2000NXS2, CDJ-3000, Denon Prime o Portátil) y pulsa Ejecutar Pre-Flight. Detecta FAT32/exFAT, sample rates E-8305, archivos corruptos, USBANLZ, carátulas pesadas y falsos lossless.',
    no_matches: 'No hay pistas que coincidan con este filtro.',
    trunc_note: 'Mostrando {n} de {tot} pistas filtradas. Usa el buscador para acotar.',
    fix_all_tags: 'Auto-reparar Artista/Título',
    convert_all_wav: 'Convertir a WAV 24b CDJ',
    convert_row_btn: '🔄 WAV 24b',
    convert_row_title: 'Convertir a WAV 24-bit compatible con cabina (guarda copia de seguridad)',
    clean_junk: 'Limpiar archivos basura',
    clean_rb: 'Limpiar Cabina Rekordbox',
    clean_eng: 'Limpiar Engine DJ',
    export_md: 'Informe .MD',
    export_json: 'Informe .JSON',
    audition_play: 'Escuchar',
    audition_pause: 'Pausar',
    reveal_title: 'Mostrar en carpeta',
    free_word: 'libres',
    orphans_word: 'huérfanas',
    reds_word: 'rojas',
    tracks_word: 'pistas',
    junk_word: 'basura',
    rms_mean: 'RMS medio',
    explainer_ok: '✅ Todo verificado para cabina: sistema de archivos, formatos y audio correctos.',
    explainer_issues: 'Resumen del porqué: {crit} bloqueo(s) críticos (ej. 32-bit/96kHz/corrupto impiden cargar en CDJ) y {warn} aviso(s) preventivos ({fft} acústica FFT · {tags} metadatos/BPM · revisa la columna Diagnóstico a la derecha).',
    toast_select_usb: 'Selecciona una unidad USB o carpeta primero.',
    toast_saved: 'Informe guardado en',
    toast_converted: 'Convertidas {n} pistas a WAV 24-bit CDJ (backup en {b}). Lista actualizada.',
    toast_tags_fixed: 'Reparadas {n} pistas ({e} errores). Lista actualizada.',
    toast_junk_cleaned: 'Eliminados {n} archivos basura ({s}).',
  },
  en: {
    tab_preflight: 'Booth Pre-Flight',
    usb_label: 'USB Drive or Folder:',
    browse_btn: 'Browse…',
    scope_label: 'Audit scope:',
    scope_all: 'Entire USB Drive',
    scope_active_set: 'Active Studio Setlist',
    acoustic_label: 'FFT Acoustic Audit (Fake lossless, Clipping & Volume)',
    run_btn: 'Run Pre-Flight',
    running_btn: 'Analyzing…',
    converting_btn: 'Converting to 24-bit WAV…',
    checking_db_btn: 'Checking USB & DJ databases…',
    cancel_btn: 'Cancel',
    profile_heading: 'Target Booth Hardware:',
    prof_nxs2_desc: 'Strict club standard: FAT32 / HFS+ · Max 48 kHz / 24-bit',
    prof_3000_desc: 'Modern Pioneer: FAT32 / exFAT · Max 96 kHz / 24-bit',
    prof_denon_desc: 'Prime 4 / SC6000: FAT32 / exFAT · FLAC/OGG up to 192 kHz',
    prof_laptop_desc: 'Any FS · Focus on FFT acoustics, corrupt files & tags',
    verdict_ready: 'CLUB-READY',
    verdict_warn: 'WARNINGS',
    verdict_danger: 'NOT BOOTH-READY',
    stat_crit: 'Booth Blockers',
    stat_warn: 'Warnings',
    stat_fft: 'FFT Acoustic',
    stat_tags: 'Tags / Metadata',
    filter_all: 'All',
    filter_crit: '⛔ Critical',
    filter_warn: '⚠️ Warnings',
    filter_fft: '🔊 FFT Acoustic',
    filter_meta: '🏷️ Metadata',
    filter_ok: '✅ Ready',
    search_ph: 'Filter by track, file, or diagnosis…',
    th_status: 'Status',
    th_track: 'Track / USB Path',
    th_spec: 'Codec / Spec',
    th_acoustic: 'FFT Acoustic',
    th_diag: 'Diagnosis & Fix',
    th_actions: 'Actions',
    sev_critical: '⛔ CRITICAL',
    sev_warning: '⚠️ WARN',
    sev_info: 'ℹ️ INFO',
    sev_ok: '✅ OK',
    no_issues_row: 'Booth-ready with zero issues',
    no_clip: 'No clip',
    peak_word: 'Peak',
    empty_title: 'Club-proof your USB before the gig',
    empty_desc: 'Pick target booth hardware above (CDJ-2000NXS2, CDJ-3000, Denon Prime, or Laptop) and click Run Pre-Flight. Audits FAT32/exFAT, sample rates, corrupt streams, USBANLZ, heavy artwork, and fake lossless.',
    no_matches: 'No tracks match the current filter.',
    trunc_note: 'Showing {n} of {tot} filtered tracks. Use search to narrow results.',
    fix_all_tags: 'Auto-fix Artist/Title',
    convert_all_wav: 'Convert to 24b CDJ WAV',
    convert_row_btn: '🔄 WAV 24b',
    convert_row_title: 'Convert cleanly to booth-compatible 24-bit PCM WAV (backup saved first)',
    clean_junk: 'Clean junk files',
    clean_rb: 'Clean Rekordbox DB',
    clean_eng: 'Clean Engine DJ DB',
    export_md: 'Report .MD',
    export_json: 'Report .JSON',
    audition_play: 'Listen',
    audition_pause: 'Pause',
    reveal_title: 'Reveal in folder',
    free_word: 'free',
    orphans_word: 'orphans',
    reds_word: 'red',
    tracks_word: 'tracks',
    junk_word: 'junk',
    rms_mean: 'Median RMS',
    explainer_ok: '✅ Everything verified booth-ready: filesystem, codecs, and audio streams passed.',
    explainer_issues: 'Score breakdown: {crit} booth blocker(s) (e.g. 32-bit/96kHz/corrupt won’t play on CDJ) and {warn} warning(s) ({fft} FFT acoustics · {tags} metadata/BPM · see Diagnosis column on the right).',
    toast_select_usb: 'Select a USB drive or folder first.',
    toast_saved: 'Report saved to',
    toast_converted: 'Converted {n} tracks to 24-bit CDJ WAV (backup in {b}). List updated.',
    toast_tags_fixed: 'Fixed {n} tracks ({e} errors). List updated.',
    toast_junk_cleaned: 'Removed {n} junk files ({s}).',
  },
  fr: {
    tab_preflight: 'Pre-Flight Régie',
    usb_label: 'Clé USB ou Dossier :',
    browse_btn: 'Parcourir…',
    scope_label: 'Portée de l’audit :',
    scope_all: 'Clé USB complète',
    scope_active_set: 'Setlist actif Studio',
    acoustic_label: 'Audit acoustique FFT (Faux lossless, Clipping & Volume)',
    run_btn: 'Lancer Pre-Flight',
    running_btn: 'Analyse…',
    converting_btn: 'Conversion WAV 24-bit…',
    checking_db_btn: 'Vérification USB et bases DJ…',
    cancel_btn: 'Annuler',
    profile_heading: 'Matériel Régie Cible :',
    prof_nxs2_desc: 'Standard club strict : FAT32 / HFS+ · Max 48 kHz / 24-bit',
    prof_3000_desc: 'Pioneer récent : FAT32 / exFAT · Max 96 kHz / 24-bit',
    prof_denon_desc: 'Prime 4 / SC6000 : FAT32 / exFAT · FLAC/OGG jusqu’à 192 kHz',
    prof_laptop_desc: 'Tout FS · Focus sur acoustique FFT, corrompus et tags',
    verdict_ready: 'PRÊT CLUB',
    verdict_warn: 'AVERTISSEMENTS',
    verdict_danger: 'NON COMPATIBLE',
    stat_crit: 'Bloquants Régie',
    stat_warn: 'Avertissements',
    stat_fft: 'Acoustique FFT',
    stat_tags: 'Tags / Métadonnées',
    filter_all: 'Tous',
    filter_crit: '⛔ Critiques',
    filter_warn: '⚠️ Avertissements',
    filter_fft: '🔊 Acoustique FFT',
    filter_meta: '🏷️ Métadonnées',
    filter_ok: '✅ Prêts',
    search_ph: 'Filtrer par piste, fichier ou diagnostic…',
    th_status: 'État',
    th_track: 'Piste / Chemin USB',
    th_spec: 'Format / Spec',
    th_acoustic: 'Acoustique FFT',
    th_diag: 'Diagnostic & Solution',
    th_actions: 'Actions',
    sev_critical: '⛔ CRITIQUE',
    sev_warning: '⚠️ AVIS',
    sev_info: 'ℹ️ INFO',
    sev_ok: '✅ OK',
    no_issues_row: 'Prêt pour régie sans anomalie',
    no_clip: 'Sans clip',
    peak_word: 'Crête',
    empty_title: 'Vérifiez votre clé USB avant le set',
    empty_desc: 'Choisissez le matériel cible ci-dessus et cliquez sur Lancer Pre-Flight : FAT32/exFAT, fréquence d’échantillonnage, fichiers corrompus, USBANLZ, pochettes lourdes et faux lossless.',
    no_matches: 'Aucune piste ne correspond à ce filtre.',
    trunc_note: 'Affichage de {n} sur {tot} pistes filtrées. Utilisez la recherche pour affiner.',
    fix_all_tags: 'Auto-réparer Artiste/Titre',
    convert_all_wav: 'Convertir en WAV 24b CDJ',
    convert_row_btn: '🔄 WAV 24b',
    convert_row_title: 'Convertir en WAV PCM 24-bit compatible CDJ (sauvegarde incluse)',
    clean_junk: 'Nettoyer fichiers inutiles',
    clean_rb: 'Nettoyer Rekordbox',
    clean_eng: 'Nettoyer Engine DJ',
    export_md: 'Rapport .MD',
    export_json: 'Rapport .JSON',
    audition_play: 'Écouter',
    audition_pause: 'Pause',
    reveal_title: 'Afficher dans le dossier',
    free_word: 'libres',
    orphans_word: 'orphelines',
    reds_word: 'rouges',
    tracks_word: 'pistes',
    junk_word: 'inutiles',
    rms_mean: 'RMS moyen',
    explainer_ok: '✅ Tout est prêt pour la régie : système de fichiers, formats et audio valides.',
    explainer_issues: 'Détail du score : {crit} bloquant(s) régie (ex. 32-bit/96kHz/corrompu rejeté par CDJ) et {warn} avertissement(s) ({fft} acoustique FFT · {tags} tags/BPM · voir colonne Diagnostic à droite).',
    toast_select_usb: 'Sélectionnez d’abord une clé USB ou un dossier.',
    toast_saved: 'Rapport enregistré dans',
    toast_converted: '{n} pistes converties en WAV 24-bit CDJ (sauvegarde dans {b}). Liste mise à jour.',
    toast_tags_fixed: '{n} pistes réparées ({e} erreurs). Liste mise à jour.',
    toast_junk_cleaned: '{n} fichiers inutiles supprimés ({s}).',
  },
};

const SEV_RANK = { critical: 3, warning: 2, info: 1, ok: 0 };

function getBridge() {
  return window.DeduppBridge || null;
}

function getLang() {
  return getBridge()?.getCurrentLang?.() || 'es';
}

function pt(key, vars = null) {
  const lang = getLang();
  let s = PF_STRINGS[lang]?.[key] || PF_STRINGS.es[key] || key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      s = s.replaceAll(`{${k}}`, String(v));
    }
  }
  return s;
}

function esc(val) {
  return String(val ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function fmtBytes(bytes) {
  const b = Number(bytes) || 0;
  if (b >= 1024 ** 3) return `${(b / 1024 ** 3).toFixed(2)} GB`;
  if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(1)} MB`;
  if (b >= 1024) return `${(b / 1024).toFixed(0)} KB`;
  return `${b} B`;
}

function fmtTimeSec(sec) {
  const s = Math.max(0, Math.floor(Number(sec) || 0));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

async function invokeCmd(cmd, args = {}) {
  const bridge = getBridge();
  if (bridge?.invoke) return bridge.invoke(cmd, args);
  if (window.__TAURI__?.core?.invoke) return window.__TAURI__.core.invoke(cmd, args);
  if (window.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke(cmd, args);
  throw new Error('Tauri IPC not available');
}

class PreflightController {
  constructor() {
    this.profile = 'cdj-2000nxs2';
    this.activeFilter = 'all';
    this.searchQuery = '';
    this.sortCol = 'severity';
    this.sortDir = 'descending';
    this.isRunning = false;
    this.report = null;
    this.fsInfo = null;
    this.auditionPath = null;
    this.auditionPlaying = false;
    this.auditionTimer = null;
    this.scopeOptions = [];
    this.cachedScopeRoot = null;
    this.backendScopes = [];
  }

  init() {
    this.bindControls();
    this.bindEvents();
    this.setupProgressRingFallback();
    this.applyLanguage();
    this.syncUsbSelect();
    this.refreshScopeOptions();
  }

  setupProgressRingFallback() {
    // Visual ring updates --pf-ring-value explicitly alongside semantic <progress>.
  }

  bindControls() {
    const usbSel = document.getElementById('pf-usb-select');
    usbSel?.addEventListener('change', () => {
      const val = usbSel.value;
      if (val) {
        getBridge()?.setRootPath?.(val);
        this.refreshFilesystemBanner();
        this.loadUsbScopesFromBackend(val);
      }
    });

    document.getElementById('pf-btn-browse')?.addEventListener('click', async () => {
      try {
        const current = usbSel?.value || getBridge()?.getCurrentRootPath?.() || null;
        const picked = await invokeCmd('browse_folder', { basePath: current });
        if (picked) {
          getBridge()?.setRootPath?.(picked);
          this.syncUsbSelect(picked);
          this.refreshFilesystemBanner();
          this.loadUsbScopesFromBackend(picked);
        }
      } catch (err) {
        showToast(String(err), 'error');
      }
    });

    document.querySelectorAll('.pf-profile-pad').forEach((btn) => {
      btn.addEventListener('click', () => {
        const next = btn.dataset.profile;
        if (!next || next === this.profile) return;
        this.profile = next;
        document.querySelectorAll('.pf-profile-pad').forEach((b) => {
          b.setAttribute('aria-pressed', String(b === btn));
        });
        this.refreshFilesystemBanner();
      });
    });

    document.getElementById('pf-btn-run')?.addEventListener('click', () => {
      this.runPreflight();
    });

    document.getElementById('pf-btn-cancel')?.addEventListener('click', () => {
      invokeCmd('cancel_preflight_cmd').catch(() => {});
    });

    document.querySelectorAll('.pf-filter-pill').forEach((pill) => {
      pill.addEventListener('click', () => {
        this.activeFilter = pill.dataset.pfFilter || 'all';
        document.querySelectorAll('.pf-filter-pill').forEach((p) => {
          const active = p === pill;
          p.classList.toggle('is-active', active);
          p.setAttribute('aria-pressed', String(active));
        });
        this.renderTable();
      });
    });

    document.querySelectorAll('.pf-sort-btn').forEach((btn) => {
      btn.addEventListener('click', () => {
        const col = btn.dataset.pfSort;
        if (!col) return;
        if (this.sortCol === col) {
          this.sortDir = this.sortDir === 'descending' ? 'ascending' : 'descending';
        } else {
          this.sortCol = col;
          this.sortDir = col === 'track' ? 'ascending' : 'descending';
        }
        document.querySelectorAll('.pf-sort-btn').forEach((b) => {
          if (b.dataset.pfSort === this.sortCol) {
            b.setAttribute('aria-sort', this.sortDir);
          } else {
            b.removeAttribute('aria-sort');
          }
        });
        this.renderTable();
      });
    });

    document.getElementById('pf-search-input')?.addEventListener('input', (e) => {
      this.searchQuery = (e.target.value || '').trim().toLowerCase();
      this.renderTable();
    });

    document.getElementById('pf-btn-export-md')?.addEventListener('click', () => {
      this.exportReport('md');
    });
    document.getElementById('pf-btn-export-json')?.addEventListener('click', () => {
      this.exportReport('json');
    });

    document.getElementById('pf-player-toggle')?.addEventListener('click', async () => {
      if (!this.auditionPath) return;
      try {
        const st = await invokeCmd('player_set_playing_cmd', { playing: !this.auditionPlaying });
        this.auditionPlaying = Boolean(st?.is_playing ?? st?.playing);
        this.updateAuditionUi(st);
        this.renderTable();
      } catch (err) {
        showToast(String(err), 'error');
      }
    });

    document.getElementById('pf-player-seek-slider')?.addEventListener('input', async (e) => {
      const sec = Number(e.target.value) || 0;
      try {
        const st = await invokeCmd('player_seek_cmd', { positionSec: sec });
        this.updateAuditionUi(st);
      } catch (_) {}
    });

    document.getElementById('pf-player-close')?.addEventListener('click', async () => {
      try {
        await invokeCmd('player_set_playing_cmd', { playing: false });
      } catch (_) {}
      this.stopAuditionPolling();
      this.auditionPath = null;
      this.auditionPlaying = false;
      const bar = document.getElementById('pf-player-bar');
      if (bar) bar.hidden = true;
      this.renderTable();
    });
  }

  bindEvents() {
    window.addEventListener('dedupp-workspace-changed', (e) => {
      if (e.detail?.workspace === 'preflight') {
        window.scrollTo({ top: 0, behavior: 'auto' });
        this.syncUsbSelect();
        const root = document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
        if (root && root !== this.cachedScopeRoot) {
          this.loadUsbScopesFromBackend(root);
        } else {
          this.refreshScopeOptions();
        }
        this.refreshFilesystemBanner();
      }
    });

    window.addEventListener('dedupp-lang-changed', () => {
      this.applyLanguage();
      this.refreshFilesystemBanner();
    });

    window.addEventListener('dedupp-usb-mutated', () => {
      const root = document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
      if (root) {
        this.loadUsbScopesFromBackend(root);
        if (this.report) this.refreshFilesystemBanner();
      }
    });

    const mainDriveSelect = document.getElementById('drive-select');
    if (mainDriveSelect) {
      const onDriveSync = () => {
        this.syncUsbSelect();
        this.refreshFilesystemBanner();
        const root = document.getElementById('pf-usb-select')?.value;
        if (root && root !== this.cachedScopeRoot) {
          this.loadUsbScopesFromBackend(root);
        }
      };
      mainDriveSelect.addEventListener('change', onDriveSync);
      const mo = new MutationObserver(onDriveSync);
      mo.observe(mainDriveSelect, { childList: true });
    }

    if (window.__TAURI__?.event?.listen) {
      window.__TAURI__.event.listen('preflight-progress', (event) => {
        this.handleProgress(event.payload);
      }).catch(() => {});
    }
  }

  syncUsbSelect(overridePath = null) {
    const mainSelect = document.getElementById('drive-select');
    const pfSelect = document.getElementById('pf-usb-select');
    if (!pfSelect) return;

    const current = overridePath || getBridge()?.getCurrentRootPath?.() || mainSelect?.value || '';
    pfSelect.innerHTML = '';

    if (mainSelect && mainSelect.options.length > 0) {
      for (const opt of mainSelect.options) {
        if (!opt.value) continue;
        const copy = document.createElement('option');
        copy.value = opt.value;
        copy.textContent = opt.textContent;
        pfSelect.appendChild(copy);
      }
    }

    if (current && ![...pfSelect.options].some((o) => o.value === current)) {
      const custom = document.createElement('option');
      custom.value = current;
      custom.textContent = `📁 ${current}`;
      pfSelect.appendChild(custom);
    }

    if (current) {
      pfSelect.value = current;
    }
  }

  async loadUsbScopesFromBackend(rootDir) {
    if (!rootDir) return;
    this.cachedScopeRoot = rootDir;
    try {
      const list = await invokeCmd('list_usb_preflight_scopes_cmd', { rootDir });
      if (this.cachedScopeRoot === rootDir) {
        this.backendScopes = Array.isArray(list) ? list : [];
        this.refreshScopeOptions();
      }
    } catch (_) {
      this.backendScopes = [];
      this.refreshScopeOptions();
    }
  }

  refreshScopeOptions() {
    const scopeSel = document.getElementById('pf-scope-select');
    if (!scopeSel) return;
    const prev = scopeSel.value || 'all';
    const studio = window.DeduppStudio;

    this.scopeOptions = [{ id: 'all', label: pt('scope_all'), paths: null }];

    if (studio?.playlistTracks?.length) {
      const paths = studio.playlistTracks
        .map((tr) => tr.localPath || (studio.usbSummary?.rootPath && tr.usbRelativePath
          ? `${studio.usbSummary.rootPath.replace(/\/$/, '')}/${tr.usbRelativePath}`
          : null))
        .filter(Boolean);
      if (paths.length > 0) {
        const title = studio.playlistTitle || 'Studio';
        this.scopeOptions.push({
          id: 'studio-active',
          label: `${pt('scope_active_set')}: ${title} (${paths.length})`,
          paths,
        });
      }
    }

    if (this.backendScopes.length > 0) {
      for (const sc of this.backendScopes) {
        this.scopeOptions.push({
          id: sc.id,
          label: `[${sc.source}] ${sc.name} (${sc.trackCount})`,
          paths: sc.trackPaths || [],
        });
      }
    } else if (studio?.usbSummary?.playlists?.length && studio?.usbSummary?.tracks?.length) {
      const trackById = new Map(studio.usbSummary.tracks.map((t) => [t.id, t]));
      const rootClean = (studio.usbSummary.rootPath || '').replace(/\/$/, '');
      for (const pl of studio.usbSummary.playlists) {
        const paths = [];
        for (const ref of pl.trackRefs || []) {
          const tr = trackById.get(ref.trackId);
          if (!tr) continue;
          const abs = tr.localPath || (tr.usbRelativePath && rootClean ? `${rootClean}/${tr.usbRelativePath}` : null);
          if (abs) paths.push(abs);
        }
        if (paths.length > 0) {
          this.scopeOptions.push({
            id: `pl:${pl.id}`,
            label: `${pl.name} (${paths.length})`,
            paths,
          });
        }
      }
    }

    scopeSel.innerHTML = '';
    for (const opt of this.scopeOptions) {
      const el = document.createElement('option');
      el.value = opt.id;
      el.textContent = opt.label;
      scopeSel.appendChild(el);
    }
    if ([...scopeSel.options].some((o) => o.value === prev)) {
      scopeSel.value = prev;
    }
  }

  async refreshFilesystemBanner() {
    const rootDir = document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
    const banner = document.getElementById('pf-fs-banner');
    if (!banner || !rootDir) return;
    try {
      const fsInfo = await invokeCmd('detect_usb_filesystem_cmd', {
        rootDir,
        profile: this.profile,
        lang: getLang(),
      });
      this.fsInfo = fsInfo;
      banner.hidden = false;
      banner.classList.remove('is-ok', 'is-warn', 'is-critical');
      if (fsInfo.severity === 'critical') banner.classList.add('is-critical');
      else if (fsInfo.severity === 'warning') banner.classList.add('is-warn');
      else banner.classList.add('is-ok');

      const chip = document.getElementById('pf-fs-chip');
      const msg = document.getElementById('pf-fs-msg');
      if (chip) chip.textContent = fsInfo.fsType || 'USB';
      if (msg) msg.textContent = fsInfo.message || '';
    } catch (_) {
      banner.hidden = true;
    }
  }

  handleProgress(prog) {
    if (!prog) return;
    const bar = document.getElementById('pf-progress-bar');
    const txt = document.getElementById('pf-progress-text');
    const file = document.getElementById('pf-progress-file');
    const pct = document.getElementById('pf-progress-pct');

    if (prog.total > 0) {
      const ratio = Math.min(100, Math.round((prog.current / prog.total) * 100));
      if (bar) {
        bar.max = prog.total;
        bar.value = prog.current;
      }
      if (pct) pct.textContent = `${prog.current} / ${prog.total} (${ratio}%)`;
    } else {
      bar?.removeAttribute('value');
      if (pct) pct.textContent = '…';
    }
    if (txt) {
      txt.textContent = prog.stage === 'converting'
        ? pt('converting_btn')
        : prog.stage === 'filesystem'
          ? pt('checking_db_btn')
          : pt('running_btn');
    }
    if (file) file.textContent = prog.currentFile || '';
  }

  async runPreflight() {
    if (this.isRunning) return;
    const rootDir = document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
    if (!rootDir) {
      showToast(pt('toast_select_usb'), 'warning');
      return;
    }

    const scopeId = document.getElementById('pf-scope-select')?.value || 'all';
    const scopeObj = this.scopeOptions.find((o) => o.id === scopeId);
    const runAcoustic = Boolean(document.getElementById('pf-opt-acoustic')?.checked);

    this.isRunning = true;
    const runBtn = document.getElementById('pf-btn-run');
    const progCard = document.getElementById('pf-progress-card');
    const progBar = document.getElementById('pf-progress-bar');
    if (runBtn) runBtn.disabled = true;
    if (progCard) progCard.hidden = false;
    progBar?.removeAttribute('value');

    try {
      const report = await invokeCmd('run_cabina_preflight_cmd', {
        rootDir,
        profile: this.profile,
        runAcoustic,
        targetPaths: scopeObj?.paths || null,
        scopeLabel: scopeObj?.label || null,
        lang: getLang(),
      });
      this.report = report;
      this.renderReport();
      this.updateTabBadge();
      getBridge()?.playDedupeSound?.(report.verdict === 'CLUB_READY' ? 'success' : 'warning');
      getBridge()?.appendLog?.(
        `🩺 Pre-Flight (${report.profileLabel}): ${report.readinessScore}/100 · ${report.totalTracksChecked} ${pt('tracks_word')} (${report.criticalTracksCount} ${pt('stat_crit')}, ${report.warningTracksCount} ${pt('stat_warn')}).`,
        true,
      );
    } catch (err) {
      const msg = String(err || 'Pre-Flight error');
      if (!msg.toLowerCase().includes('cancel')) {
        showToast(msg, 'error');
      }
    } finally {
      this.isRunning = false;
      if (runBtn) runBtn.disabled = false;
      if (progCard) progCard.hidden = true;
    }
  }

  updateTabBadge() {
    const badge = document.getElementById('pf-tab-badge');
    if (!badge || !this.report) return;
    const issuesTotal = this.report.criticalTracksCount + (this.report.filesystem.severity === 'critical' ? 1 : 0);
    badge.hidden = false;
    badge.classList.remove('is-ready', 'is-warn', 'is-danger');
    if (issuesTotal > 0 || this.report.verdict === 'NOT_READY') {
      badge.classList.add('is-danger');
      badge.textContent = issuesTotal > 0 ? String(issuesTotal) : '!';
    } else if (this.report.warningTracksCount > 0) {
      badge.classList.add('is-warn');
      badge.textContent = String(this.report.warningTracksCount);
    } else {
      badge.classList.add('is-ready');
      badge.textContent = '✓';
    }
  }

  renderReport({ preserveScroll = false } = {}) {
    const r = this.report;
    if (!r) return;
    const tableWrap = document.getElementById('pf-table-wrap');
    const prevScroll = preserveScroll && tableWrap ? tableWrap.scrollTop : 0;

    const hero = document.getElementById('pf-hero-grid');
    if (hero) hero.hidden = false;

    const ring = document.getElementById('pf-score-ring');
    const ringVisual = document.getElementById('pf-score-ring-visual');
    const scoreNum = document.getElementById('pf-ring-num');
    const verdictPill = document.getElementById('pf-verdict-pill');
    const explainerEl = document.getElementById('pf-score-explainer');

    const cls = r.verdict === 'CLUB_READY' ? 'is-ready' : r.verdict === 'NOT_READY' ? 'is-danger' : 'is-warn';
    if (ring) {
      ring.setAttribute('value', String(r.readinessScore));
      ring.setAttribute('aria-valuetext', `${r.readinessScore} / 100`);
    }
    if (ringVisual) {
      ringVisual.classList.remove('is-ready', 'is-warn', 'is-danger');
      ringVisual.classList.add(cls);
      ringVisual.style.setProperty('--pf-ring-value', String(r.readinessScore));
    }
    if (scoreNum) scoreNum.textContent = String(r.readinessScore);
    if (explainerEl) {
      explainerEl.textContent = (r.criticalTracksCount === 0 && r.warningTracksCount === 0 && r.filesystem.severity !== 'critical')
        ? pt('explainer_ok')
        : pt('explainer_issues', {
          crit: r.criticalTracksCount,
          warn: r.warningTracksCount,
          fft: r.acousticDefectsCount,
          tags: r.metadataIssuesCount,
        });
    }
    if (verdictPill) {
      verdictPill.classList.remove('is-ready', 'is-warn', 'is-danger');
      verdictPill.classList.add(cls);
      verdictPill.textContent = r.verdict === 'CLUB_READY'
        ? pt('verdict_ready')
        : r.verdict === 'NOT_READY'
          ? pt('verdict_danger')
          : pt('verdict_warn');
    }

    document.getElementById('pf-stat-crit-val').textContent = String(r.criticalTracksCount);
    document.getElementById('pf-stat-warn-val').textContent = String(r.warningTracksCount);
    document.getElementById('pf-stat-fft-val').textContent = String(r.acousticDefectsCount);
    document.getElementById('pf-stat-tags-val').textContent = String(r.metadataIssuesCount);

    const chipsEl = document.getElementById('pf-health-chips');
    const fixesEl = document.getElementById('pf-quick-fixes');
    if (chipsEl) {
      const chips = [];
      const fsCls = r.filesystem.severity === 'critical' ? 'is-danger' : r.filesystem.severity === 'warning' ? 'is-warn' : 'is-ok';
      chips.push(`<span class="pf-health-chip ${fsCls}" title="${esc(r.filesystem.message)}">💾 FS: ${esc(r.filesystem.fsType)}</span>`);

      if (r.diskSpace) {
        const freeB = r.diskSpace.free_bytes ?? r.diskSpace.freeBytes ?? 0;
        const totB = r.diskSpace.total_bytes ?? r.diskSpace.totalBytes ?? 0;
        const freePct = totB > 0 ? Math.round((freeB / totB) * 100) : 0;
        const dsCls = freePct < 5 ? 'is-warn' : 'is-ok';
        chips.push(`<span class="pf-health-chip ${dsCls}">📦 ${esc(r.diskSpace.free_formatted || fmtBytes(freeB))} ${pt('free_word')} (${freePct}%)</span>`);
      }

      if (r.dbHealth.hasRekordboxPdb) {
        const miss = r.dbHealth.rekordboxMissingCount;
        chips.push(`<span class="pf-health-chip ${miss > 0 ? 'is-danger' : 'is-ok'}">💿 Rekordbox: ${r.dbHealth.rekordboxTotalTracks} ${pt('tracks_word')} · ${miss} ${pt('orphans_word')}</span>`);
      }
      if (r.dbHealth.hasEngineDj) {
        const miss = r.dbHealth.engineMissingCount;
        chips.push(`<span class="pf-health-chip ${miss > 0 ? 'is-danger' : 'is-ok'}">🎧 Engine DJ: ${r.dbHealth.engineTotalTracks} ${pt('tracks_word')} · ${miss} ${pt('reds_word')}</span>`);
      }
      if (r.dbHealth.hasSerato) chips.push(`<span class="pf-health-chip is-ok">🎚️ Serato</span>`);
      if (r.dbHealth.hasTraktor) chips.push(`<span class="pf-health-chip is-ok">🎛️ Traktor</span>`);
      if (r.dbHealth.junkFilesCount > 0) {
        chips.push(`<span class="pf-health-chip is-warn">🧹 ${r.dbHealth.junkFilesCount} ${pt('junk_word')} (._* / .DS_Store)</span>`);
      }
      if (typeof r.medianRmsDb === 'number') {
        chips.push(`<span class="pf-health-chip">🔊 ${pt('rms_mean')}: ${r.medianRmsDb.toFixed(1)} dBFS</span>`);
      }
      chipsEl.innerHTML = chips.join('');
    }

    if (fixesEl) {
      const btns = [];
      if (r.convertableAudioCount > 0) {
        btns.push(`<button type="button" id="pf-action-convert-all" class="mac-btn pf-btn-convert">🔄 ${esc(pt('convert_all_wav'))} (${r.convertableAudioCount})</button>`);
      }
      if (r.fixableTagsCount > 0) {
        btns.push(`<button type="button" id="pf-action-fix-tags" class="mac-btn">✨ ${esc(pt('fix_all_tags'))} (${r.fixableTagsCount})</button>`);
      }
      if (r.dbHealth.junkFilesCount > 0) {
        btns.push(`<button type="button" id="pf-action-clean-junk" class="mac-btn">🧹 ${esc(pt('clean_junk'))} (${r.dbHealth.junkFilesCount})</button>`);
      }
      if (r.dbHealth.rekordboxMissingCount > 0) {
        btns.push(`<button type="button" id="pf-action-rb-clean" class="mac-btn mac-btn-rekordbox">💿 ${esc(pt('clean_rb'))} (${r.dbHealth.rekordboxMissingCount})</button>`);
      }
      if (r.dbHealth.engineMissingCount > 0) {
        btns.push(`<button type="button" id="pf-action-eng-clean" class="mac-btn mac-btn-engine">🎧 ${esc(pt('clean_eng'))} (${r.dbHealth.engineMissingCount})</button>`);
      }
      fixesEl.innerHTML = btns.join('');

      document.getElementById('pf-action-convert-all')?.addEventListener('click', () => this.convertAllCompatibleWav());
      document.getElementById('pf-action-fix-tags')?.addEventListener('click', () => this.fixAllTags());
      document.getElementById('pf-action-clean-junk')?.addEventListener('click', () => this.cleanJunk());
      document.getElementById('pf-action-rb-clean')?.addEventListener('click', () => {
        document.getElementById('btn-rekordbox-clean')?.click();
      });
      document.getElementById('pf-action-eng-clean')?.addEventListener('click', () => {
        document.getElementById('btn-engine-clean')?.click();
      });
    }

    const toolbar = document.getElementById('pf-results-toolbar');
    if (toolbar) toolbar.hidden = false;

    this.updateFilterCounts();
    this.renderTable();
    if (preserveScroll && tableWrap) {
      tableWrap.scrollTop = prevScroll;
    } else {
      window.scrollTo({ top: 0, behavior: 'auto' });
    }
  }

  trackMatchesFilter(tr, filter) {
    if (filter === 'all') return true;
    if (filter === 'critical') return tr.overallSeverity === 'critical';
    if (filter === 'warning') return tr.overallSeverity === 'warning' || tr.overallSeverity === 'critical';
    if (filter === 'fft') {
      return tr.issues.some((i) => i.category === 'acoustic-quality' || i.category === 'loudness-outlier');
    }
    if (filter === 'metadata') {
      return tr.issues.some((i) => i.category === 'metadata-missing');
    }
    if (filter === 'ok') {
      return tr.overallSeverity === 'ok' || tr.overallSeverity === 'info';
    }
    return true;
  }

  updateFilterCounts() {
    const tracks = this.report?.tracks || [];
    const setCount = (id, count) => {
      const el = document.getElementById(id);
      if (el) el.textContent = String(count);
    };
    setCount('pf-cnt-all', tracks.length);
    setCount('pf-cnt-crit', tracks.filter((t) => this.trackMatchesFilter(t, 'critical')).length);
    setCount('pf-cnt-warn', tracks.filter((t) => this.trackMatchesFilter(t, 'warning')).length);
    setCount('pf-cnt-fft', tracks.filter((t) => this.trackMatchesFilter(t, 'fft')).length);
    setCount('pf-cnt-meta', tracks.filter((t) => this.trackMatchesFilter(t, 'metadata')).length);
    setCount('pf-cnt-ok', tracks.filter((t) => this.trackMatchesFilter(t, 'ok')).length);
  }

  sortRows(rows) {
    const dir = this.sortDir === 'ascending' ? 1 : -1;
    const col = this.sortCol;
    return [...rows].sort((a, b) => {
      let cmp = 0;
      if (col === 'severity') {
        cmp = (SEV_RANK[a.overallSeverity] || 0) - (SEV_RANK[b.overallSeverity] || 0);
        if (cmp === 0) cmp = a.filename.localeCompare(b.filename);
        else cmp *= dir;
        return cmp;
      }
      if (col === 'track') {
        const ta = (a.artist && a.title ? `${a.artist} ${a.title}` : a.filename).toLowerCase();
        const tb = (b.artist && b.title ? `${b.artist} ${b.title}` : b.filename).toLowerCase();
        return ta.localeCompare(tb) * dir;
      }
      if (col === 'spec') {
        cmp = (a.sampleRateHz - b.sampleRateHz) || ((a.bitDepth || 0) - (b.bitDepth || 0));
        return cmp * dir;
      }
      if (col === 'acoustic') {
        const ra = a.acoustic?.rms_db ?? -999;
        const rb = b.acoustic?.rms_db ?? -999;
        return (ra - rb) * dir;
      }
      return 0;
    });
  }

  renderTable() {
    const emptyBox = document.getElementById('pf-empty-box');
    const tableWrap = document.getElementById('pf-table-wrap');
    const tbody = document.getElementById('pf-table-tbody');
    if (!tbody || !tableWrap || !emptyBox) return;

    if (!this.report) {
      emptyBox.hidden = false;
      tableWrap.hidden = true;
      return;
    }

    const q = this.searchQuery;
    const filtered = this.report.tracks.filter((tr) => {
      if (!this.trackMatchesFilter(tr, this.activeFilter)) return false;
      if (!q) return true;
      const hay = `${tr.filename} ${tr.relPath} ${tr.title || ''} ${tr.artist || ''} ${tr.issues.map((i) => i.message).join(' ')}`.toLowerCase();
      return hay.includes(q);
    });

    const rows = this.sortRows(filtered);
    emptyBox.hidden = true;
    tableWrap.hidden = false;

    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="6" style="text-align:center;padding:24px;color:var(--ink-tertiary);">${esc(pt('no_matches'))}</td></tr>`;
      return;
    }

    const maxRender = 400;
    const visible = rows.slice(0, maxRender);
    const html = visible.map((tr) => {
      const sevCls = tr.overallSeverity === 'critical'
        ? 'is-critical'
        : tr.overallSeverity === 'warning'
          ? 'is-warning'
          : tr.overallSeverity === 'info'
            ? 'is-info'
            : 'is-ok';
      const sevTxt = tr.overallSeverity === 'critical'
        ? pt('sev_critical')
        : tr.overallSeverity === 'warning'
          ? pt('sev_warning')
          : tr.overallSeverity === 'info'
            ? pt('sev_info')
            : pt('sev_ok');

      const srKhz = (tr.sampleRateHz / 1000).toFixed(tr.sampleRateHz % 1000 === 0 ? 0 : 1);
      const depthStr = tr.bitDepth ? `${tr.bitDepth}b/` : '';
      const brStr = tr.isLossless ? 'Lossless' : `${tr.bitrateKbps || '?'}k`;
      const bpmKey = [
        tr.bpm ? `${tr.bpm.toFixed(1)} BPM` : '— BPM',
        tr.musicalKey || '—',
      ].join(' · ');

      const acHtml = tr.acoustic
        ? `<div class="pf-spec-mono">${(tr.acoustic.cutoff_hz / 1000).toFixed(1)} kHz · ${(tr.acoustic.rms_db ?? -99).toFixed(1)} dB</div>
           <div class="pf-track-rel">${esc(pt('peak_word'))} ${tr.acoustic.peak_db.toFixed(1)} dB · ${tr.acoustic.clipped_per_million >= 10 ? `${Math.round(tr.acoustic.clipped_per_million)} clip/M` : esc(pt('no_clip'))}</div>`
        : `<span class="pf-spec-mono" style="opacity:0.7;">—</span>`;

      const diagHtml = tr.issues.length > 0
        ? `<ul class="pf-issues-list">${tr.issues.map((iss) => `
            <li class="pf-issue-item">
              <span class="pf-issue-msg">${esc(iss.message)}</span>
              <span class="pf-issue-sug">${esc(iss.suggestion)}</span>
            </li>`).join('')}</ul>`
        : `<span style="color:var(--mint);font-weight:600;">${esc(pt('no_issues_row'))}</span>`;

      const titleDisplay = tr.artist && tr.title
        ? `${tr.artist} — ${tr.title}`
        : tr.title || tr.filename;
      const isPlayingThis = this.auditionPath === tr.path && this.auditionPlaying;
      const canFixRow = Boolean(tr.suggestedArtist && tr.suggestedTitle);

      return `
        <tr>
          <td data-label="${esc(pt('th_status'))}">
            <span class="pf-sev-badge ${sevCls}">${esc(sevTxt)}</span>
          </td>
          <th scope="row">
            <div class="pf-track-title">${esc(titleDisplay)}</div>
            <div class="pf-track-rel">${esc(tr.relPath)} · ${esc(bpmKey)}</div>
          </th>
          <td data-label="${esc(pt('th_spec'))}">
            <div class="pf-spec-mono">${esc(tr.extension.toUpperCase())} · ${esc(depthStr)}${srKhz} kHz</div>
            <div class="pf-track-rel">${esc(brStr)} · ${fmtBytes(tr.fileSizeBytes)}</div>
          </td>
          <td data-label="${esc(pt('th_acoustic'))}">${acHtml}</td>
          <td data-label="${esc(pt('th_diag'))}">${diagHtml}</td>
          <td data-label="${esc(pt('th_actions'))}">
            <div class="pf-row-actions">
              <button type="button" class="mac-btn mac-btn-xs" data-pf-play="${esc(tr.path)}" title="${esc(isPlayingThis ? pt('audition_pause') : pt('audition_play'))}">
                ${isPlayingThis ? '⏸' : '▶'}
              </button>
              ${tr.canConvertCdjWav ? `<button type="button" class="mac-btn mac-btn-xs pf-btn-convert" data-pf-convert="${esc(tr.path)}" title="${esc(pt('convert_row_title'))}">${esc(pt('convert_row_btn'))}</button>` : ''}
              ${canFixRow ? `<button type="button" class="mac-btn mac-btn-xs" data-pf-fix="${esc(tr.path)}" title="Auto-tag: ${esc(tr.suggestedArtist)} — ${esc(tr.suggestedTitle)}">✨ Fix</button>` : ''}
              <button type="button" class="mac-btn mac-btn-xs" data-pf-reveal="${esc(tr.path)}" title="${esc(pt('reveal_title'))}">📂</button>
            </div>
          </td>
        </tr>`;
    }).join('');

    const tailNote = rows.length > maxRender
      ? `<tr><td colspan="6" style="text-align:center;padding:10px;color:var(--ink-tertiary);font-family:var(--font-mono);font-size:11px;">${esc(pt('trunc_note', { n: maxRender, tot: rows.length }))}</td></tr>`
      : '';

    tbody.innerHTML = html + tailNote;

    tbody.querySelectorAll('[data-pf-play]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const p = btn.dataset.pfPlay;
        const tr = this.report.tracks.find((x) => x.path === p);
        if (tr) this.toggleAudition(tr);
      });
    });

    tbody.querySelectorAll('[data-pf-convert]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const p = btn.dataset.pfConvert;
        if (p) this.convertTracks([p]);
      });
    });

    tbody.querySelectorAll('[data-pf-fix]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const p = btn.dataset.pfFix;
        const tr = this.report.tracks.find((x) => x.path === p);
        if (tr) this.fixSingleTag(tr);
      });
    });

    tbody.querySelectorAll('[data-pf-reveal]').forEach((btn) => {
      btn.addEventListener('click', () => {
        invokeCmd('reveal_in_file_manager_cmd', { path: btn.dataset.pfReveal }).catch((err) => {
          showToast(String(err), 'error');
        });
      });
    });
  }

  async toggleAudition(tr) {
    if (this.auditionPath === tr.path) {
      try {
        const st = await invokeCmd('player_set_playing_cmd', { playing: !this.auditionPlaying });
        this.auditionPlaying = Boolean(st?.is_playing ?? st?.playing);
        this.updateAuditionUi(st);
        this.renderTable();
      } catch (err) {
        showToast(String(err), 'error');
      }
      return;
    }

    try {
      const bar = document.getElementById('pf-player-bar');
      const titleEl = document.getElementById('pf-player-title');
      const subEl = document.getElementById('pf-player-sub');
      if (bar) bar.hidden = false;
      if (titleEl) titleEl.textContent = tr.artist && tr.title ? `${tr.artist} — ${tr.title}` : tr.filename;
      if (subEl) subEl.textContent = `${tr.extension.toUpperCase()} · ${(tr.sampleRateHz / 1000).toFixed(1)} kHz · ${tr.relPath}`;

      const st = await invokeCmd('player_load_track_cmd', {
        trackId: `pf:${tr.relPath}`,
        localPath: tr.path,
        usbRoot: null,
        usbRelativePath: null,
        autoPlay: true,
      });
      this.auditionPath = tr.path;
      this.auditionPlaying = Boolean(st?.is_playing ?? st?.playing);
      this.updateAuditionUi(st);
      this.startAuditionPolling();
      this.renderTable();
    } catch (err) {
      showToast(String(err), 'error');
    }
  }

  updateAuditionUi(st) {
    const toggleBtn = document.getElementById('pf-player-toggle');
    const slider = document.getElementById('pf-player-seek-slider');
    const timeEl = document.getElementById('pf-player-time');
    const playing = Boolean(st?.is_playing ?? st?.playing);
    const curSec = Number(st?.current_sec ?? st?.positionSec ?? 0);
    const durSec = Number(st?.duration_sec ?? st?.durationSec ?? 0);
    if (toggleBtn) toggleBtn.textContent = playing ? '⏸' : '▶';
    if (slider && durSec > 0) {
      slider.max = String(durSec);
      slider.value = String(curSec);
    }
    if (timeEl) {
      timeEl.textContent = `${fmtTimeSec(curSec)} / ${fmtTimeSec(durSec)}`;
    }
  }

  startAuditionPolling() {
    this.stopAuditionPolling();
    this.auditionTimer = setInterval(async () => {
      if (!this.auditionPath) return;
      try {
        const st = await invokeCmd('player_get_status_cmd');
        const wasPlaying = this.auditionPlaying;
        this.auditionPlaying = Boolean(st?.is_playing ?? st?.playing);
        this.updateAuditionUi(st);
        if (wasPlaying !== this.auditionPlaying) {
          this.renderTable();
        }
      } catch (_) {}
    }, 350);
  }

  stopAuditionPolling() {
    if (this.auditionTimer) {
      clearInterval(this.auditionTimer);
      this.auditionTimer = null;
    }
  }

  async convertAllCompatibleWav() {
    if (!this.report) return;
    const paths = this.report.tracks.filter((t) => t.canConvertCdjWav).map((t) => t.path);
    if (paths.length === 0) return;
    await this.convertTracks(paths);
  }

  async applyIncrementalTrackUpdates(replacedPaths, newPathsToAudit) {
    if (!this.report) return;
    const rootDir = this.report.rootPath || document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
    if (!rootDir || !newPathsToAudit.length) return;

    const runAcoustic = Boolean(document.getElementById('pf-opt-acoustic')?.checked);
    const updatedList = await invokeCmd('reaudit_preflight_tracks_cmd', {
      rootDir,
      profile: this.profile,
      runAcoustic,
      lang: getLang(),
      paths: newPathsToAudit,
    });

    const removeSet = new Set([...(replacedPaths || []), ...(newPathsToAudit || [])]);
    const remaining = (this.report.tracks || []).filter((t) => !removeSet.has(t.path));
    const merged = [...remaining, ...(Array.isArray(updatedList) ? updatedList : [])];

    await this.refreshReportAggregatesAndRender(merged);
  }

  async refreshReportAggregatesAndRender(tracks) {
    if (!this.report) return;
    const r = this.report;
    r.tracks = tracks;
    r.totalTracksChecked = tracks.length;
    r.criticalTracksCount = tracks.filter((t) => t.overallSeverity === 'critical').length;
    r.warningTracksCount = tracks.filter((t) => t.overallSeverity === 'warning').length;
    r.infoTracksCount = tracks.filter((t) => t.overallSeverity === 'info').length;
    r.readyTracksCount = tracks.filter((t) => t.overallSeverity === 'ok' || t.overallSeverity === 'info').length;
    r.acousticDefectsCount = tracks.filter((t) =>
      t.issues.some((i) => i.category === 'acoustic-quality' || i.category === 'loudness-outlier')
    ).length;
    r.metadataIssuesCount = tracks.filter((t) =>
      t.issues.some((i) => i.category === 'metadata-missing')
    ).length;
    r.fixableTagsCount = tracks.filter((t) => t.suggestedArtist && t.suggestedTitle).length;
    r.convertableAudioCount = tracks.filter((t) => t.canConvertCdjWav).length;

    try {
      const scoreSummary = await invokeCmd('recompute_preflight_score_cmd', {
        filesystem: r.filesystem,
        diskSpace: r.diskSpace || null,
        dbHealth: r.dbHealth,
        profile: r.profile,
        totalTracks: r.totalTracksChecked,
        criticalTracks: r.criticalTracksCount,
        warningTracks: r.warningTracksCount,
      });
      if (scoreSummary) {
        r.readinessScore = scoreSummary.readinessScore;
        r.verdict = scoreSummary.verdict;
      }
    } catch (_) {}

    this.renderReport({ preserveScroll: true });
    this.updateTabBadge();
  }

  async convertTracks(paths) {
    if (this.isRunning || !paths.length) return;
    const rootDir = this.report?.rootPath || document.getElementById('pf-usb-select')?.value || getBridge()?.getCurrentRootPath?.();
    if (!rootDir) return;

    const maxSr = this.profile === 'cdj-2000nxs2' ? 48000 : this.profile === 'cdj-3000' ? 48000 : 48000;
    const progCard = document.getElementById('pf-progress-card');
    const progBar = document.getElementById('pf-progress-bar');
    this.isRunning = true;
    if (progCard) progCard.hidden = false;
    progBar?.removeAttribute('value');

    try {
      const res = await invokeCmd('convert_preflight_tracks_cmd', {
        rootDir,
        paths,
        maxSampleRateHz: maxSr,
      });
      if (res.convertedCount > 0) {
        showToast(
          pt('toast_converted', { n: res.convertedCount, b: res.backupDir || '_dj_usb_sync_backup' }),
          res.failedCount > 0 ? 'warning' : 'success',
        );
        const outPaths = Array.isArray(res.outputPaths) && res.outputPaths.length > 0 ? res.outputPaths : paths;
        await this.applyIncrementalTrackUpdates(paths, outPaths);
      } else {
        showToast(res.errors?.[0] || 'Conversion failed', 'error');
      }
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      this.isRunning = false;
      if (progCard) progCard.hidden = true;
    }
  }

  async fixSingleTag(tr) {
    if (!tr.suggestedArtist || !tr.suggestedTitle) return;
    try {
      const res = await invokeCmd('fix_preflight_tags_cmd', {
        fixes: [{ path: tr.path, artist: tr.suggestedArtist, title: tr.suggestedTitle }],
      });
      if (res.fixedCount > 0) {
        showToast(`Tags: ${tr.suggestedArtist} — ${tr.suggestedTitle}`, 'success');
        await this.applyIncrementalTrackUpdates([tr.path], [tr.path]);
      } else {
        showToast(res.errors?.[0] || 'Error', 'error');
      }
    } catch (err) {
      showToast(String(err), 'error');
    }
  }

  async fixAllTags() {
    if (!this.report) return;
    const fixes = this.report.tracks
      .filter((tr) => tr.suggestedArtist && tr.suggestedTitle)
      .map((tr) => ({ path: tr.path, artist: tr.suggestedArtist, title: tr.suggestedTitle }));
    if (fixes.length === 0) return;

    try {
      const res = await invokeCmd('fix_preflight_tags_cmd', { fixes });
      showToast(
        pt('toast_tags_fixed', { n: res.fixedCount, e: res.failedCount }),
        res.failedCount ? 'warning' : 'success',
      );
      if (res.fixedCount > 0) {
        const touched = fixes.map((f) => f.path);
        await this.applyIncrementalTrackUpdates(touched, touched);
      }
    } catch (err) {
      showToast(String(err), 'error');
    }
  }

  async cleanJunk() {
    const paths = this.report?.dbHealth?.junkFilePaths || [];
    if (paths.length === 0) return;
    try {
      const res = await invokeCmd('clean_usb_junk_cmd', { paths });
      showToast(pt('toast_junk_cleaned', { n: res.removedCount, s: fmtBytes(res.freedBytes) }), 'success');
      if (this.report?.dbHealth) {
        this.report.dbHealth.junkFilesCount = 0;
        this.report.dbHealth.junkFilesBytes = 0;
        this.report.dbHealth.junkFilePaths = [];
        await this.refreshReportAggregatesAndRender(this.report.tracks);
      }
    } catch (err) {
      showToast(String(err), 'error');
    }
  }

  async exportReport(ext) {
    if (!this.report) return;
    const r = this.report;
    let content = '';
    if (ext === 'json') {
      content = JSON.stringify(r, null, 2);
    } else {
      const lines = [
        `# ${pt('tab_preflight')} — ${r.profileLabel}`,
        `- **USB**: \`${r.rootPath}\``,
        `- **${pt('scope_label')}** ${r.scopeLabel}`,
        `- **Score**: **${r.readinessScore}/100** (${r.verdict})`,
        `- **FS**: ${r.filesystem.fsType} — ${r.filesystem.message}`,
        `- **Summary**: ${r.totalTracksChecked} ${pt('tracks_word')} · ${r.criticalTracksCount} ${pt('stat_crit')} · ${r.warningTracksCount} ${pt('stat_warn')} · ${r.acousticDefectsCount} ${pt('stat_fft')} · ${r.metadataIssuesCount} ${pt('stat_tags')}`,
        '',
        '## Diagnostics',
      ];
      const flagged = r.tracks.filter((t) => t.issues.length > 0);
      if (flagged.length === 0) {
        lines.push(`- ✅ ${pt('no_issues_row')}`);
      } else {
        for (const tr of flagged) {
          lines.push(`- **[${tr.overallSeverity.toUpperCase()}]** \`${tr.relPath}\` (${tr.extension.toUpperCase()} ${tr.sampleRateHz} Hz)`);
          for (const iss of tr.issues) {
            lines.push(`  - ${iss.message} → _${iss.suggestion}_`);
          }
        }
      }
      content = lines.join('\n');
    }

    try {
      const saved = await invokeCmd('export_preflight_report_cmd', {
        defaultFilename: `preflight_${r.profile}`,
        content,
        extension: ext,
      });
      if (saved) showToast(`${pt('toast_saved')} ${saved}`, 'success');
    } catch (err) {
      showToast(String(err), 'error');
    }
  }

  applyLanguage() {
    const map = [
      ['#tab-preflight .ws-tab-label', pt('tab_preflight')],
      ['label[for="pf-usb-select"]', pt('usb_label')],
      ['#pf-btn-browse', pt('browse_btn')],
      ['label[for="pf-scope-select"]', pt('scope_label')],
      ['#pf-opt-acoustic-label', pt('acoustic_label')],
      ['#pf-btn-run-txt', pt('run_btn')],
      ['#pf-btn-cancel', pt('cancel_btn')],
      ['#pf-profiles-heading', pt('profile_heading')],
      ['#pf-prof-nxs2-desc', pt('prof_nxs2_desc')],
      ['#pf-prof-3000-desc', pt('prof_3000_desc')],
      ['#pf-prof-denon-desc', pt('prof_denon_desc')],
      ['#pf-prof-laptop-desc', pt('prof_laptop_desc')],
      ['#pf-stat-crit-lbl', pt('stat_crit')],
      ['#pf-stat-warn-lbl', pt('stat_warn')],
      ['#pf-stat-fft-lbl', pt('stat_fft')],
      ['#pf-stat-tags-lbl', pt('stat_tags')],
      ['#pf-filter-all-txt', pt('filter_all')],
      ['#pf-filter-crit-txt', pt('filter_crit')],
      ['#pf-filter-warn-txt', pt('filter_warn')],
      ['#pf-filter-fft-txt', pt('filter_fft')],
      ['#pf-filter-meta-txt', pt('filter_meta')],
      ['#pf-filter-ok-txt', pt('filter_ok')],
      ['#pf-th-status', pt('th_status')],
      ['#pf-th-track', pt('th_track')],
      ['#pf-th-spec', pt('th_spec')],
      ['#pf-th-acoustic', pt('th_acoustic')],
      ['#pf-th-diag', pt('th_diag')],
      ['#pf-th-actions', pt('th_actions')],
      ['#pf-empty-title', pt('empty_title')],
      ['#pf-empty-desc', pt('empty_desc')],
      ['#pf-btn-export-md', pt('export_md')],
      ['#pf-btn-export-json', pt('export_json')],
    ];
    for (const [sel, txt] of map) {
      const el = document.querySelector(sel);
      if (el) el.textContent = txt;
    }
    const searchInp = document.getElementById('pf-search-input');
    if (searchInp) searchInp.placeholder = pt('search_ph');
    this.refreshScopeOptions();
    if (this.report) this.renderReport();
  }
}

window.addEventListener('DOMContentLoaded', () => {
  const pf = new PreflightController();
  pf.init();
  window.DeduppPreflight = pf;
});
