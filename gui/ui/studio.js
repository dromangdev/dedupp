// Dedupp Playlist Studio & Multi-Format USB Export Suite
import {
  evaluateHarmonicMatch,
  normalizeToCamelot,
  renderCamelotBadgeHtml,
  renderEnergyCurve,
  sortTracksHarmonically,
} from './harmonic.js';
import { showToast } from './notifications.js';
import { attachPlaylistDragReorder } from './drag_reorder.js';
import { attachSortableHeaders } from './sortable_table.js';
import { AI_SPARKLES_ICON_SVG, WaveformDeckController, formatTime } from './waveform_deck.js';

const FORMAT_DEFS = [
  { id: 'rekordbox-pdb', label: 'Rekordbox USB', sub: 'export.pdb + USBANLZ (CDJ/XDJ)', badge: 'REK PDB' },
  { id: 'rekordbox-xml', label: 'Rekordbox XML', sub: 'rekordbox.xml (Desktop)', badge: 'REK XML' },
  { id: 'enginedj', label: 'Engine DJ / Denon', sub: 'Engine Library/Database2/m.db', badge: 'ENG' },
  { id: 'serato', label: 'Serato DJ', sub: '_Serato_/database V2 + .crate', badge: 'SER' },
  { id: 'traktor', label: 'Traktor Pro', sub: 'Traktor/collection.nml', badge: 'TRK' },
  { id: 'm3u8', label: 'M3U8 / VirtualDJ', sub: 'Playlists/*.m3u8 + VirtualDJ XML', badge: 'M3U8' },
];

const STUDIO_STRINGS = {
  es: {
    tab_dedupe: 'Limpieza & Duplicados',
    tab_studio: 'Playlist Studio & USB',
    usb_target: 'USB Destino',
    usb_rescan: 'Reescanear USB',
    usb_scanning: 'Escaneando librería USB…',
    no_usb: 'Selecciona una unidad USB o carpeta en la barra superior para analizar playlists.',
    explorer_playlists: 'Listas',
    explorer_tracks: 'Pistas USB',
    explorer_map: 'Mapa USB',
    search_playlists_ph: 'Filtrar playlists existentes en el USB...',
    search_tracks_ph: 'Buscar pistas, artista o tonalidad...',
    formats_heading: 'Formatos DJ de Destino en USB',
    standalone_label: 'Exportar suelto:',
    title_ph: 'Nombre de la playlist...',
    dropzone_text: '➕ Arrastra archivos o carpetas de audio desde Finder/Explorador o haz clic aquí para añadir pistas',
    th_track: 'Pista / Artista',
    th_key: 'Clave',
    th_duration: 'Duración',
    th_status: 'Estado',
    th_actions: 'Acciones',
    load_editor: 'Abrir en editor',
    append_editor: '+ Añadir al set',
    add_audio: 'Añadir canciones',
    import_list: 'Importar lista',
    sort_harmonic: 'Orden Armónico',
    ai_cues_pre: 'Auto',
    ai_cues_post: 'todas',
    ai_cues_all_title: 'Generar Auto CUE IA (A–H) para TODAS las canciones de la playlist actual conservando tus cues manuales',
    ai_cues_deck_title: 'Detectar con IA los puntos A–H y transients solo para la pista cargada en el deck (respeta tus cues manuales)',
    ai_cues_row_title: 'Auto CUE IA para esta pista',
    edit_track_title: 'Editar metadatos',
    remove_track_title: 'Quitar de la lista',
    clear_cues_btn: 'Limpiar cues',
    add_cue_btn: '+ Cue aquí',
    filter_setlist_ph: 'Filtrar setlist...',
    dedupe_pl: 'Quitar duplicados',
    clear_pl: 'Vaciar',
    export_usb: 'Analizar y Exportar al USB',
    backup_label: 'Backup automático antes de escribir (_dj_usb_sync_backup)',
    empty_playlist: 'Arrastra archivos de audio aquí o carga una playlist del USB para empezar.',
    in_usb: 'En USB',
    copy_local: 'Copiar al USB',
    conflict_title: 'Revisión Previa y Resolución de Conflictos',
    conflict_confirm: 'Confirmar y Exportar al USB',
    progress_title: 'Exportación Multi-Formato al USB',
    progress_close: 'Cerrar',
    edit_heading: 'Editar Metadatos de Pista',
    cancel: 'Cancelar',
    save: 'Guardar cambios',
  },
  en: {
    tab_dedupe: 'Dedupe & Cleaner',
    tab_studio: 'Playlist Studio & USB',
    usb_target: 'Target USB',
    usb_rescan: 'Rescan USB',
    usb_scanning: 'Scanning USB library…',
    no_usb: 'Select a USB drive or folder above to inspect playlists and libraries.',
    explorer_playlists: 'Playlists',
    explorer_tracks: 'USB Tracks',
    explorer_map: 'USB Map',
    search_playlists_ph: 'Filter playlists on USB...',
    search_tracks_ph: 'Search tracks, artist, or key...',
    formats_heading: 'Target DJ Formats on USB',
    standalone_label: 'Standalone export:',
    title_ph: 'Playlist name...',
    dropzone_text: '➕ Drag audio files or folders here or click to browse',
    th_track: 'Track / Artist',
    th_key: 'Key',
    th_duration: 'Duration',
    th_status: 'Status',
    th_actions: 'Actions',
    load_editor: 'Open in editor',
    append_editor: '+ Append to set',
    add_audio: 'Add audio files',
    import_list: 'Import playlist',
    sort_harmonic: 'Harmonic Sort',
    ai_cues_pre: 'Auto',
    ai_cues_post: 'all',
    ai_cues_all_title: 'Generate AI Auto CUE (A–H) for ALL tracks in the current playlist preserving your manual cues',
    ai_cues_deck_title: 'AI-detect A–H Hot Cues and transients for the track loaded in the deck (keeps manual cues)',
    ai_cues_row_title: 'AI Auto CUE for this track',
    edit_track_title: 'Edit metadata',
    remove_track_title: 'Remove from playlist',
    clear_cues_btn: 'Clear cues',
    add_cue_btn: '+ Cue here',
    filter_setlist_ph: 'Filter setlist...',
    dedupe_pl: 'Dedupe setlist',
    clear_pl: 'Clear',
    export_usb: 'Analyze & Export to USB',
    backup_label: 'Auto backup databases before write (_dj_usb_sync_backup)',
    empty_playlist: 'Drop audio files here or load a USB playlist to get started.',
    in_usb: 'On USB',
    copy_local: 'Copy to USB',
    conflict_title: 'Pre-Export Review & Conflict Resolution',
    conflict_confirm: 'Confirm & Write to USB',
    progress_title: 'Multi-Format USB Export',
    progress_close: 'Close',
    edit_heading: 'Edit Track Metadata',
    cancel: 'Cancel',
    save: 'Save changes',
  },
  fr: {
    tab_dedupe: 'Nettoyage & Doublons',
    tab_studio: 'Playlist Studio & USB',
    usb_target: 'Clé USB Cible',
    usb_rescan: 'Rescanner USB',
    usb_scanning: 'Analyse de la clé USB…',
    no_usb: 'Sélectionnez une clé USB ou un dossier pour analyser les playlists.',
    explorer_playlists: 'Listes',
    explorer_tracks: 'Pistes USB',
    explorer_map: 'Carte USB',
    search_playlists_ph: 'Filtrer les playlists USB...',
    search_tracks_ph: 'Rechercher pistes, artiste ou tonalité...',
    formats_heading: 'Formats DJ Cibles sur USB',
    standalone_label: 'Export isolé :',
    title_ph: 'Nom de la playlist...',
    dropzone_text: '➕ Glissez des fichiers ou dossiers audio ici ou cliquez pour ajouter',
    th_track: 'Piste / Artiste',
    th_key: 'Tonalité',
    th_duration: 'Durée',
    th_status: 'État',
    th_actions: 'Actions',
    load_editor: 'Ouvrir',
    append_editor: '+ Ajouter',
    add_audio: 'Ajouter audio',
    import_list: 'Importer liste',
    sort_harmonic: 'Tri Harmonique',
    ai_cues_pre: 'Auto',
    ai_cues_post: 'toutes',
    ai_cues_all_title: "Générer l'Auto CUE IA (A–H) pour TOUTES les pistes de la playlist en conservant vos cues manuels",
    ai_cues_deck_title: 'Détecter par IA les points A–H et transitoires pour la piste du deck (conserve les cues manuels)',
    ai_cues_row_title: 'Auto CUE IA pour cette piste',
    edit_track_title: 'Modifier métadonnées',
    remove_track_title: 'Retirer de la liste',
    clear_cues_btn: 'Effacer cues',
    add_cue_btn: '+ Cue ici',
    filter_setlist_ph: 'Filtrer setlist...',
    dedupe_pl: 'Dédupliquer',
    clear_pl: 'Vider',
    export_usb: 'Analyser & Exporter vers USB',
    backup_label: 'Sauvegarde auto avant écriture (_dj_usb_sync_backup)',
    empty_playlist: 'Déposez des fichiers audio ici ou chargez une playlist USB.',
    in_usb: 'Sur USB',
    copy_local: 'Copier sur USB',
    conflict_title: 'Revue Pré-Export & Résolution des Conflits',
    conflict_confirm: 'Confirmer et Écrire',
    progress_title: 'Export Multi-Formats vers USB',
    progress_close: 'Fermer',
    edit_heading: 'Modifier les Métadonnées',
    cancel: 'Annuler',
    save: 'Enregistrer',
  },
};

function runWithViewTransition(updateFn) {
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  if (!reduced && typeof document.startViewTransition === 'function') {
    return document.startViewTransition(updateFn);
  }
  updateFn();
  return null;
}

function getBridge() {
  return window.DeduppBridge || null;
}

function st(key) {
  const lang = getBridge()?.getCurrentLang?.() || 'es';
  return (STUDIO_STRINGS[lang] || STUDIO_STRINGS.es)[key] || STUDIO_STRINGS.es[key] || key;
}

function escapeHtml(raw) {
  return String(raw ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function splitFileExtension(filename) {
  const str = String(filename || '');
  const idx = str.lastIndexOf('.');
  if (idx <= 0 || idx === str.length - 1) return { stem: str, ext: '' };
  return { stem: str.slice(0, idx), ext: str.slice(idx) };
}

function formatBytesHuman(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let u = 0;
  while (val >= 1024 && u < units.length - 1) {
    val /= 1024;
    u++;
  }
  return `${u === 0 ? val : val.toFixed(1)} ${units[u]}`;
}

function trackMatchKeyJs(tr) {
  const base = String(tr.filename || '').trim().toLowerCase();
  if (tr.fileSize > 0) return `fn:${base}|sz:${tr.fileSize}`;
  const art = String(tr.artist || '').trim().toLowerCase();
  const tit = String(tr.title || '').trim().toLowerCase();
  if (art && tit && art !== 'desconocido' && art !== 'unknown artist') {
    return `at:${art}::${tit}`;
  }
  return `fn:${base}`;
}

class StudioController {
  constructor() {
    this.activeWorkspace = 'dedupe';
    this.usbSummary = null;
    this.isScanningUsb = false;
    this.needsUsbRefresh = true;
    this.activeExplorerTab = 'playlists';

    this.playlistTitle = 'Mi Setlist DJ';
    this.playlistTracks = [];
    this.selectedFormats = new Set(['rekordbox-pdb', 'enginedj', 'm3u8']);
    this.createBackup = true;
    this.cuesMode = 'include-all';

    this.editingTrackId = null;
    this.tapTimes = [];
    this.lastConflicts = [];
    this.strategyOverrides = new Map();
    this.isExporting = false;
    this.explorerSelectedPlIds = new Set();
    this.transferState = {
      sourceRoot: '',
      targetRoot: '',
      sourceSummary: null,
      selectedIds: new Set(),
      mode: 'selection',
      selectedTypes: new Set(),
      destMode: 'keep-source',
      destFormats: new Set(['rekordbox-pdb', 'enginedj', 'm3u8']),
      conflictStrategy: 'rename',
      cuesMode: 'include-all',
      skipMissing: true,
      createBackup: true,
    };

    this.deck = null;
    this.dragCleanup = null;
    this.sortCleanup = null;
    this._uidSeq = 0;
    this.cancelRequested = false;
    this.progressLogCount = 0;
    this._lastProgressLogMsg = '';
    this.isTransferScanning = false;
  }

  nextTrackUid(prefix = 'ed') {
    this._uidSeq += 1;
    return `${prefix}:${Date.now()}:${this._uidSeq}`;
  }

  get invoke() {
    return async (cmd, args = {}) => {
      const bridge = getBridge();
      if (bridge?.invoke) return bridge.invoke(cmd, args);
      if (window.__TAURI__?.core?.invoke) return window.__TAURI__.core.invoke(cmd, args);
      if (window.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke(cmd, args);
      throw new Error('Tauri IPC no disponible.');
    };
  }

  init() {
    this.bindTabs();
    this.bindExplorerTabs();
    this.bindToolbarAndActions();
    this.bindDialogs();
    this.renderFormatPads();

    this.deck = new WaveformDeckController(this.invoke, {
      getPlaylist: () => this.playlistTracks,
      getUsbRoot: () => getBridge()?.getCurrentRootPath?.() || '',
      onTrackChange: () => {
        this.renderPlaylistTable();
        this.drawCurve();
      },
      onCuesChange: (updatedTrack) => {
        this.syncTrackCuesAcrossLists(updatedTrack);
        this.renderPlaylistTable();
      },
      onAiCuesGenerated: (res, track) => {
        this.drawCurve();
        const cnt = res?.generatedCount || 0;
        const bpmNote = res?.detectedBpm && track?.bpm === res.detectedBpm ? ` · ${res.detectedBpm.toFixed(1)} BPM` : '';
        if (cnt > 0) {
          showToast(`IA: ${cnt} Hot Cues detectados${bpmNote}`, 'success');
        } else {
          showToast('Los cues existentes se mantienen (sin huecos libres para IA).', 'info');
        }
      },
      onAudioError: (track) => {
        const ext = (track?.filename || '').split('.').pop()?.toUpperCase() || '';
        showToast(
          `No se pudo reproducir la preescucha de ${track?.filename || 'la pista'} (${ext || 'formato no soportado por el motor web'}).`,
          'warning',
        );
      },
    });
    this.deck.mount();

    this.setupTauriEvents();
    this.syncUsbSelectFromMain();

    window.addEventListener('dedupp-root-changed', (e) => {
      this.syncUsbSelectFromMain();
      this.needsUsbRefresh = true;
      if (this.activeWorkspace === 'studio' && e.detail?.path) {
        this.scanUsb(e.detail.path);
      }
    });

    window.addEventListener('dedupp-usb-mutated', () => {
      this.needsUsbRefresh = true;
      if (this.activeWorkspace === 'studio') {
        const root = getBridge()?.getCurrentRootPath?.();
        if (root) this.scanUsb(root);
      }
    });

    window.addEventListener('dedupp-lang-changed', () => {
      this.applyLanguage();
    });

    window.matchMedia?.('(prefers-color-scheme: dark)').addEventListener?.('change', () => {
      this.drawCurve();
    });

    // Global Deck + Search shortcuts when in Studio
    window.addEventListener('keydown', (e) => {
      if (this.activeWorkspace !== 'studio') return;
      if (document.querySelector('dialog[open]')) return;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        document.getElementById('studio-filter-setlist')?.focus();
        return;
      }
      const active = document.activeElement;
      const tag = active?.tagName;
      if (
        tag === 'INPUT' ||
        tag === 'TEXTAREA' ||
        tag === 'SELECT' ||
        tag === 'BUTTON' ||
        tag === 'A' ||
        active?.isContentEditable ||
        active?.closest?.('[role="tab"], [role="button"], [role="slider"]')
      ) {
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        this.deck?.togglePlay();
      } else if (e.code === 'ArrowLeft' && !e.altKey) {
        e.preventDefault();
        this.deck?.seekDelta(-15);
      } else if (e.code === 'ArrowRight' && !e.altKey) {
        e.preventDefault();
        this.deck?.seekDelta(15);
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && /^[1-8]$/.test(e.key)) {
        const slot = Number(e.key) - 1;
        e.preventDefault();
        if (e.shiftKey) {
          this.deck?.removeCue(slot);
        } else {
          this.deck?.triggerCue(slot);
        }
      }
    });

    this.applyLanguage();
    this.renderPlaylistTable();
    this.drawCurve();
  }

  async setupTauriEvents() {
    if (!window.__TAURI__?.event?.listen) return;
    try {
      await window.__TAURI__.event.listen('studio-files-dropped', async (event) => {
        if (this.activeWorkspace !== 'studio') return;
        const paths = Array.isArray(event.payload) ? event.payload : [];
        if (!paths.length) return;
        await this.addLocalPaths(paths);
      });
      await window.__TAURI__.event.listen('studio-export-progress', (event) => {
        this.updateExportProgressModal(event.payload);
      });
      await window.__TAURI__.event.listen('studio-scan-progress', (event) => {
        const prog = event.payload;
        if (!prog?.message) return;
        if (this.isTransferScanning) {
          const meta = document.getElementById('transfer-source-meta');
          if (meta) meta.textContent = prog.message;
        }
        if (this.isScanningUsb) {
          const summaryEl = document.getElementById('studio-usb-telemetry');
          if (summaryEl) {
            summaryEl.innerHTML = `<div class="studio-loading-row"><span class="mac-spinner"></span><span>${escapeHtml(prog.message)}</span></div>`;
          }
        }
      });
    } catch (err) {
      console.warn('Studio Tauri event listener:', err);
    }
  }

  bindTabs() {
    const tablist = document.getElementById('workspace-tablist');
    if (!tablist) return;
    const tabs = [...tablist.querySelectorAll('[role="tab"]')];

    const activate = (tab, moveFocus = false) => {
      const targetId = tab.dataset.panel;
      this.activeWorkspace =
        targetId === 'workspace-studio'
          ? 'studio'
          : targetId === 'workspace-preflight'
            ? 'preflight'
            : 'dedupe';

      runWithViewTransition(() => {
        tabs.forEach((t) => {
          const active = t === tab;
          t.setAttribute('aria-selected', String(active));
          t.tabIndex = active ? 0 : -1;
          const panel = document.getElementById(t.dataset.panel);
          if (panel) panel.hidden = !active;
        });
      });
      if (moveFocus) tab.focus();

      window.dispatchEvent(
        new CustomEvent('dedupp-workspace-changed', {
          detail: { workspace: this.activeWorkspace },
        }),
      );

      if (this.activeWorkspace === 'studio') {
        this.syncUsbSelectFromMain();
        const root = getBridge()?.getCurrentRootPath?.();
        if (root && (this.needsUsbRefresh || !this.usbSummary || this.usbSummary.rootPath !== root)) {
          this.scanUsb(root);
        } else {
          this.drawCurve();
          this.deck?.drawWaveform();
        }
      }
    };

    tabs.forEach((tab) => {
      tab.addEventListener('click', () => activate(tab));
    });

    tablist.addEventListener('keydown', (e) => {
      const idx = tabs.indexOf(document.activeElement);
      if (idx < 0) return;
      let nextIdx = -1;
      if (e.key === 'ArrowRight') nextIdx = (idx + 1) % tabs.length;
      else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + tabs.length) % tabs.length;
      else if (e.key === 'Home') nextIdx = 0;
      else if (e.key === 'End') nextIdx = tabs.length - 1;
      if (nextIdx >= 0) {
        e.preventDefault();
        activate(tabs[nextIdx], true);
      }
    });
  }

  bindExplorerTabs() {
    const tablist = document.getElementById('studio-explorer-tablist');
    if (!tablist) return;
    const tabs = [...tablist.querySelectorAll('[role="tab"]')];

    const activate = (tab, moveFocus = false) => {
      this.activeExplorerTab = tab.dataset.expTab || 'playlists';
      tabs.forEach((t) => {
        const active = t === tab;
        t.setAttribute('aria-selected', String(active));
        t.tabIndex = active ? 0 : -1;
        const panel = document.getElementById(t.dataset.panel);
        if (panel) panel.hidden = !active;
      });
      if (moveFocus) tab.focus();
    };

    tabs.forEach((t) => t.addEventListener('click', () => activate(t)));
    tablist.addEventListener('keydown', (e) => {
      const idx = tabs.indexOf(document.activeElement);
      if (idx < 0) return;
      let nextIdx = -1;
      if (e.key === 'ArrowRight') nextIdx = (idx + 1) % tabs.length;
      else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + tabs.length) % tabs.length;
      else if (e.key === 'Home') nextIdx = 0;
      else if (e.key === 'End') nextIdx = tabs.length - 1;
      if (nextIdx >= 0) {
        e.preventDefault();
        activate(tabs[nextIdx], true);
      }
    });
  }

  syncUsbSelectFromMain() {
    const mainSelect = document.getElementById('drive-select');
    const studioSelect = document.getElementById('studio-usb-select');
    if (!mainSelect || !studioSelect) return;

    studioSelect.innerHTML = '';
    for (const opt of mainSelect.options) {
      const cloned = document.createElement('option');
      cloned.value = opt.value;
      cloned.textContent = opt.textContent;
      studioSelect.appendChild(cloned);
    }
    const cur = getBridge()?.getCurrentRootPath?.() || mainSelect.value;
    if (cur) {
      if (![...studioSelect.options].some((o) => o.value === cur)) {
        const customOpt = document.createElement('option');
        customOpt.value = cur;
        customOpt.textContent = `📁 ${cur}`;
        studioSelect.appendChild(customOpt);
      }
      studioSelect.value = cur;
    }
  }

  bindToolbarAndActions() {
    const studioSelect = document.getElementById('studio-usb-select');
    studioSelect?.addEventListener('change', () => {
      const next = studioSelect.value;
      if (!next) return;
      getBridge()?.setRootPath?.(next);
      this.scanUsb(next);
    });

    document.getElementById('studio-btn-rescan')?.addEventListener('click', () => {
      const root = getBridge()?.getCurrentRootPath?.() || studioSelect?.value;
      if (root) this.scanUsb(root);
      else showToast(st('no_usb'), 'warning');
    });

    document.getElementById('studio-btn-usb-transfer')?.addEventListener('click', () => {
      this.openUsbTransferDialog();
    });
    document.getElementById('studio-btn-transfer-selected')?.addEventListener('click', () => {
      this.openUsbTransferDialog(this.explorerSelectedPlIds.size > 0 ? 'selection' : null);
    });
    document.getElementById('studio-pl-select-all')?.addEventListener('click', () => {
      const filtered = this.getFilteredExplorerPlaylists();
      for (const pl of filtered) this.explorerSelectedPlIds.add(pl.id);
      this.renderExplorerPlaylists();
    });
    document.getElementById('studio-pl-select-none')?.addEventListener('click', () => {
      this.explorerSelectedPlIds.clear();
      this.renderExplorerPlaylists();
    });

    document.getElementById('studio-search-playlists')?.addEventListener('input', () => {
      this.renderExplorerPlaylists();
    });
    document.getElementById('studio-search-usb-tracks')?.addEventListener('input', () => {
      this.renderExplorerTracks();
    });
    document.getElementById('studio-filter-setlist')?.addEventListener('input', () => {
      this.renderPlaylistTable();
    });

    const curveCanvas = document.getElementById('studio-energy-canvas');
    const curveTip = document.getElementById('studio-curve-tooltip');
    if (curveCanvas) {
      const findNearestNode = (e) => {
        const pts = curveCanvas._curvePts || [];
        if (!pts.length) return null;
        const rect = curveCanvas.getBoundingClientRect();
        const mx = e.clientX - rect.left;
        let best = null;
        let bestDist = Infinity;
        for (const p of pts) {
          const d = Math.abs(p.x - mx);
          if (d < bestDist) {
            bestDist = d;
            best = p;
          }
        }
        return bestDist <= 28 ? best : null;
      };
      curveCanvas.addEventListener('pointermove', (e) => {
        const hit = findNearestNode(e);
        if (hit && curveTip) {
          curveTip.hidden = false;
          const bpmStr = hit.bpm > 0 ? `${hit.bpm.toFixed(1)} BPM` : '-- BPM';
          const keyStr = hit.code || hit.track.musicalKey || '--';
          curveTip.textContent = `${hit.track.title} · ${bpmStr} · ${keyStr}`;
        } else if (curveTip) {
          curveTip.hidden = true;
        }
      });
      curveCanvas.addEventListener('pointerleave', () => {
        if (curveTip) curveTip.hidden = true;
      });
      curveCanvas.addEventListener('click', (e) => {
        const hit = findNearestNode(e);
        if (hit?.track) {
          this.deck?.loadTrack(hit.track, true);
        }
      });
    }

    const titleInput = document.getElementById('studio-playlist-title');
    titleInput?.addEventListener('input', () => {
      this.playlistTitle = titleInput.value;
    });

    document.getElementById('studio-btn-add-audio')?.addEventListener('click', () => this.pickAudioFiles());
    document.getElementById('studio-dropzone')?.addEventListener('click', () => this.pickAudioFiles());
    document.getElementById('studio-dropzone')?.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        this.pickAudioFiles();
      }
    });

    document.getElementById('studio-btn-import-pl')?.addEventListener('click', () => this.pickAndImportPlaylist());
    document.getElementById('studio-btn-harmonic-sort')?.addEventListener('click', () => this.handleHarmonicSort());
    document.getElementById('studio-btn-ai-cues')?.addEventListener('click', () => this.generatePlaylistAiCues());
    document.getElementById('studio-btn-dedupe-pl')?.addEventListener('click', () => this.dedupePlaylist());
    document.getElementById('studio-btn-clear-pl')?.addEventListener('click', () => {
      this.playlistTracks = [];
      this.renderPlaylistTable();
      this.drawCurve();
      showToast('Editor de playlist vaciado', 'info');
    });

    document.querySelectorAll('[data-standalone-ext]').forEach((btn) => {
      btn.addEventListener('click', () => this.exportStandalone(btn.dataset.standaloneExt));
    });

    const backupCheck = document.getElementById('studio-backup-check');
    backupCheck?.addEventListener('change', () => {
      this.createBackup = Boolean(backupCheck.checked);
    });

    document.getElementById('studio-btn-export')?.addEventListener('click', () => this.startExportReview());

    // Bind sortable table headers once
    const table = document.getElementById('studio-playlist-table');
    if (table) {
      this.sortCleanup = attachSortableHeaders(table, {
        getOrderIds: (tbody) =>
          [...tbody.querySelectorAll('tr.studio-row')].map((r) => r.dataset.trackId).filter(Boolean),
        onSorted: (orderedIds) => {
          this.reorderTracksByIdList(orderedIds);
        },
        announce: (msg) => this.announceStatus(msg),
      });
    }

    const tbody = document.getElementById('studio-playlist-tbody');
    if (tbody) {
      this.dragCleanup = attachPlaylistDragReorder(tbody, {
        getRowId: (row) => row.dataset.trackId,
        onReordered: (orderedIds) => {
          // Clear active sort header highlight since manual drag defines custom order
          document
            .querySelectorAll('#studio-playlist-table thead th[aria-sort]')
            .forEach((h) => h.removeAttribute('aria-sort'));
          this.reorderTracksByIdList(orderedIds);
        },
        announce: (msg) => this.announceStatus(msg),
      });
    }
  }

  bindDialogs() {
    const setupDialogReset = (dlg, allowBackdropClose = true) => {
      if (!dlg) return;
      dlg.addEventListener('close', () => {
        dlg.returnValue = '';
      });
      if (allowBackdropClose) {
        let downOutside = false;
        dlg.addEventListener('pointerdown', (e) => {
          const r = dlg.getBoundingClientRect();
          downOutside =
            e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
        });
        dlg.addEventListener('pointerup', (e) => {
          const r = dlg.getBoundingClientRect();
          const upOutside =
            e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
          if (downOutside && upOutside) dlg.close('cancel');
          downOutside = false;
        });
      }
    };

    const trackDlg = document.getElementById('studio-track-dialog');
    setupDialogReset(trackDlg, true);
    document.getElementById('edit-track-close')?.addEventListener('click', () => trackDlg?.close('cancel'));
    document.getElementById('edit-track-cancel')?.addEventListener('click', () => trackDlg?.close('cancel'));
    document.getElementById('edit-track-tap-bpm')?.addEventListener('click', () => this.handleTapBpm());
    document.getElementById('edit-track-form')?.addEventListener('submit', (e) => {
      e.preventDefault();
      this.saveTrackEdit();
      trackDlg?.close('save');
    });

    const conflictDlg = document.getElementById('studio-conflict-dialog');
    setupDialogReset(conflictDlg, true);
    document.getElementById('conflict-close')?.addEventListener('click', () => conflictDlg?.close('cancel'));
    document.getElementById('conflict-cancel')?.addEventListener('click', () => conflictDlg?.close('cancel'));
    document.getElementById('conflict-confirm')?.addEventListener('click', () => {
      conflictDlg?.close('confirm');
      this.executeExport();
    });

    const progressDlg = document.getElementById('studio-progress-dialog');
    setupDialogReset(progressDlg, false);
    progressDlg?.addEventListener('cancel', (e) => {
      if (this.isExporting) {
        e.preventDefault();
        this.requestCancelOperation();
      }
    });
    document.getElementById('studio-progress-cancel')?.addEventListener('click', () => {
      this.requestCancelOperation();
    });
    document.getElementById('studio-progress-close')?.addEventListener('click', () => {
      if (!this.isExporting) progressDlg?.close();
    });

    const transferDlg = document.getElementById('studio-usb-transfer-dialog');
    setupDialogReset(transferDlg, true);
    document.getElementById('transfer-close')?.addEventListener('click', () => transferDlg?.close('cancel'));
    document.getElementById('transfer-cancel')?.addEventListener('click', () => transferDlg?.close('cancel'));
    this.bindUsbTransferDialogEvents(transferDlg);
  }

  announceStatus(msg) {
    const live = document.getElementById('studio-live-status');
    if (live) live.textContent = msg;
  }

  async scanUsb(rootPath) {
    if (!rootPath || this.isScanningUsb) return;
    this.isScanningUsb = true;
    const summaryEl = document.getElementById('studio-usb-telemetry');
    if (summaryEl) {
      summaryEl.innerHTML = `<div class="studio-loading-row"><span class="mac-spinner"></span><span>${escapeHtml(st('usb_scanning'))}</span></div>`;
    }
    try {
      const res = await this.invoke('scan_usb_studio_cmd', { rootDir: rootPath });
      this.usbSummary = res;
      this.needsUsbRefresh = false;
      this.renderUsbSummary();
      this.renderExplorerPlaylists();
      this.renderExplorerTracks();
      this.renderExplorerMap();
      this.renderPlaylistTable(); // refresh "On USB" badges
      getBridge()?.appendLog?.(
        `Playlist Studio: USB '${res.driveLabel}' escaneado (${res.audioFilesCount} pistas, ${res.existingPlaylists.length} listas, ${res.detectedFormats.length} formatos).`
      );
    } catch (err) {
      if (summaryEl) {
        summaryEl.innerHTML = `<p class="studio-muted">⚠ ${escapeHtml(String(err))}</p>`;
      }
      showToast(`Error escaneando USB: ${err}`, 'error');
    } finally {
      this.isScanningUsb = false;
    }
  }

  renderUsbSummary() {
    const telemetryEl = document.getElementById('studio-usb-telemetry');
    const warnEl = document.getElementById('studio-app-warning');
    if (!telemetryEl) return;
    const s = this.usbSummary;
    if (!s) {
      telemetryEl.innerHTML = `<p class="studio-muted">${escapeHtml(st('no_usb'))}</p>`;
      if (warnEl) warnEl.hidden = true;
      return;
    }

    if (warnEl) {
      const openApps = [];
      if (s.engineRunning) openApps.push('Engine DJ');
      if (s.rekordboxRunning) openApps.push('Rekordbox');
      if (openApps.length) {
        warnEl.hidden = false;
        warnEl.textContent = `⚠️ ${openApps.join(' / ')} está ejecutándose. Ciérralo antes de exportar para evitar bloqueos de base de datos.`;
      } else {
        warnEl.hidden = true;
      }
    }

    const badges = FORMAT_DEFS.map((fd) => {
      const found = s.detectedFormats.includes(fd.id);
      return `<span class="studio-fmt-chip ${found ? 'is-detected' : ''}">${fd.badge}</span>`;
    }).join('');

    telemetryEl.innerHTML = `
      <div class="usb-tele-metrics">
        <div class="usb-tele-stat"><strong>${s.audioFilesCount}</strong><span>Pistas USB</span></div>
        <div class="usb-tele-stat"><strong>${s.existingPlaylists.length}</strong><span>Listas DJ</span></div>
        <div class="usb-tele-stat"><strong>${formatBytesHuman(s.totalAudioBytes)}</strong><span>Audio total</span></div>
        <div class="usb-tele-stat"><strong>${s.detectedFormats.length}/6</strong><span>Formatos</span></div>
      </div>
      <div class="usb-tele-formats">${badges}</div>
    `;
  }

  getFilteredExplorerPlaylists() {
    const playlists = this.usbSummary?.existingPlaylists || [];
    const q = (document.getElementById('studio-search-playlists')?.value || '').trim().toLowerCase();
    return q
      ? playlists.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            (p.folderPath || '').toLowerCase().includes(q) ||
            p.format.toLowerCase().includes(q)
        )
      : playlists;
  }

  updateExplorerSelectionBadge() {
    const el = document.getElementById('studio-pl-sel-count');
    if (el) {
      el.textContent = `${this.explorerSelectedPlIds.size} seleccionada${this.explorerSelectedPlIds.size === 1 ? '' : 's'}`;
    }
  }

  renderExplorerPlaylists() {
    const listEl = document.getElementById('studio-explorer-playlists');
    if (!listEl) return;
    const playlists = this.usbSummary?.existingPlaylists || [];
    const validIds = new Set(playlists.map((p) => p.id));
    for (const id of [...this.explorerSelectedPlIds]) {
      if (!validIds.has(id)) this.explorerSelectedPlIds.delete(id);
    }
    this.updateExplorerSelectionBadge();

    const filtered = this.getFilteredExplorerPlaylists();
    if (!filtered.length) {
      listEl.innerHTML = `<p class="studio-muted">${playlists.length ? 'Sin coincidencias para el filtro.' : 'No se detectaron playlists en este USB todavía.'}</p>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((pl) => {
        const def = FORMAT_DEFS.find((d) => d.id === pl.format);
        const isChecked = this.explorerSelectedPlIds.has(pl.id);
        return `
          <div class="explorer-card" data-pl-id="${escapeHtml(pl.id)}">
            <label class="explorer-pl-check-label" title="Marcar para exportar a otro USB">
              <input type="checkbox" class="explorer-pl-check" data-pl-id="${escapeHtml(pl.id)}" ${isChecked ? 'checked' : ''} aria-label="Seleccionar ${escapeHtml(pl.name)}" />
            </label>
            <div class="explorer-card-main">
              <div class="explorer-card-title" title="${escapeHtml(pl.name)}">
                <span class="studio-fmt-chip is-detected">${escapeHtml(def?.badge || pl.format)}</span>
                <span class="explorer-name">${escapeHtml(pl.name)}</span>
              </div>
              <div class="explorer-card-meta">${pl.tracks.length} pistas${pl.folderPath ? ` · ${escapeHtml(pl.folderPath)}` : ''}</div>
            </div>
            <div class="explorer-card-actions">
              <button type="button" class="mac-btn mac-btn-xs" data-pl-action="load" data-pl-id="${escapeHtml(pl.id)}" title="${escapeHtml(st('load_editor'))}">Abrir</button>
              <button type="button" class="mac-btn mac-btn-xs" data-pl-action="append" data-pl-id="${escapeHtml(pl.id)}" title="${escapeHtml(st('append_editor'))}">+</button>
            </div>
          </div>
        `;
      })
      .join('');

    listEl.querySelectorAll('.explorer-pl-check').forEach((chk) => {
      chk.addEventListener('change', () => {
        if (chk.checked) this.explorerSelectedPlIds.add(chk.dataset.plId);
        else this.explorerSelectedPlIds.delete(chk.dataset.plId);
        this.updateExplorerSelectionBadge();
      });
    });

    listEl.querySelectorAll('[data-pl-action]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const pl = playlists.find((p) => p.id === btn.dataset.plId);
        if (!pl) return;
        this.loadUsbPlaylistIntoEditor(pl, btn.dataset.plAction === 'append');
      });
    });
  }

  loadUsbPlaylistIntoEditor(pl, append = false) {
    const usbByPath = new Map();
    const usbByKey = new Map();
    for (const ut of this.usbSummary?.existingTracks || []) {
      if (ut.usbRelativePath) usbByPath.set(ut.usbRelativePath.toLowerCase(), ut);
      usbByKey.set(trackMatchKeyJs(ut), ut);
    }

    const hydrated = pl.tracks.map((ref) => {
      const byPath = ref.usbRelativePath ? usbByPath.get(ref.usbRelativePath.toLowerCase()) : null;
      const byMatch = byPath || usbByKey.get(ref.matchKey);
      if (byMatch) {
        return { ...byMatch, id: this.nextTrackUid(`ed:${byMatch.id}`) };
      }
      return {
        id: this.nextTrackUid('ed'),
        filename: ref.filename || ref.usbRelativePath.split('/').pop() || 'track.mp3',
        localPath: this.usbSummary?.rootPath && ref.usbRelativePath
          ? `${this.usbSummary.rootPath.replace(/[\\/]+$/, '')}/${ref.usbRelativePath}`
          : null,
        usbRelativePath: ref.usbRelativePath,
        fileSize: ref.fileSize || 0,
        title: ref.title || ref.filename,
        artist: ref.artist || 'Unknown Artist',
        album: '',
        genre: '',
        bpm: ref.bpm || 0,
        musicalKey: ref.musicalKey || '',
        durationSec: ref.durationSec || 0,
        bitrate: 0,
        sampleRate: 44100,
        year: 0,
        comment: '',
        rating: 0,
        artworkDataUrl: null,
        sourceKind: 'usb-file',
        presentInFormats: [pl.format],
      };
    });

    if (append) {
      const existingKeys = new Set(this.playlistTracks.map((t) => trackMatchKeyJs(t)));
      let added = 0;
      for (const h of hydrated) {
        const k = trackMatchKeyJs(h);
        if (!existingKeys.has(k)) {
          existingKeys.add(k);
          this.playlistTracks.push(h);
          added++;
        }
      }
      showToast(`Añadidas ${added} pistas de "${pl.name}"`, 'success');
    } else {
      this.playlistTracks = hydrated;
      this.playlistTitle = pl.name;
      const titleInput = document.getElementById('studio-playlist-title');
      if (titleInput) titleInput.value = pl.name;
      showToast(`Playlist "${pl.name}" cargada (${hydrated.length} pistas)`, 'info');
    }

    this.renderPlaylistTable();
    this.drawCurve();
  }

  renderExplorerTracks() {
    const listEl = document.getElementById('studio-explorer-tracks');
    if (!listEl) return;
    const tracks = this.usbSummary?.existingTracks || [];
    const q = (document.getElementById('studio-search-usb-tracks')?.value || '').trim().toLowerCase();

    const filtered = (q
      ? tracks.filter(
          (t) =>
            t.title.toLowerCase().includes(q) ||
            t.artist.toLowerCase().includes(q) ||
            t.filename.toLowerCase().includes(q) ||
            t.musicalKey.toLowerCase().includes(q)
        )
      : tracks
    ).slice(0, 250);

    if (!filtered.length) {
      listEl.innerHTML = `<p class="studio-muted">${tracks.length ? 'Sin resultados para ese filtro.' : 'Escanea un USB para explorar todas sus pistas.'}</p>`;
      return;
    }

    listEl.innerHTML = filtered
      .map(
        (t) => `
        <div class="explorer-card" data-ut-id="${escapeHtml(t.id)}">
          <div class="explorer-card-main">
            <div class="explorer-card-title">${escapeHtml(t.title)}</div>
            <div class="explorer-card-meta">${escapeHtml(t.artist)}${t.bpm > 0 ? ` · ${t.bpm.toFixed(1)} BPM` : ''}${t.musicalKey ? ` · ${escapeHtml(t.musicalKey)}` : ''}</div>
          </div>
          <div class="explorer-card-actions">
            <button type="button" class="mac-btn mac-btn-xs" data-ut-play="${escapeHtml(t.id)}" title="Preescuchar">▶</button>
            <button type="button" class="mac-btn mac-btn-xs" data-ut-add="${escapeHtml(t.id)}" title="Añadir al setlist">+</button>
          </div>
        </div>
      `
      )
      .join('');

    listEl.querySelectorAll('[data-ut-play]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const tr = tracks.find((t) => t.id === btn.dataset.utPlay);
        if (tr) this.deck?.loadTrack(tr, true);
      });
    });
    listEl.querySelectorAll('[data-ut-add]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const tr = tracks.find((t) => t.id === btn.dataset.utAdd);
        if (!tr) return;
        this.playlistTracks.push({ ...tr, id: this.nextTrackUid(`ed:${tr.id}`) });
        this.renderPlaylistTable();
        this.drawCurve();
        showToast(`Añadida "${tr.title}" al setlist`, 'success', 2600);
      });
    });
  }

  renderExplorerMap() {
    const mapEl = document.getElementById('studio-explorer-map');
    if (!mapEl) return;
    const s = this.usbSummary;
    if (!s || !s.folderStats.length) {
      mapEl.innerHTML = '<p class="studio-muted">Sin mapa de carpetas aún.</p>';
      return;
    }
    const maxBytes = Math.max(1, ...s.folderStats.map((f) => f.totalBytes));
    const foldersHtml = s.folderStats
      .map((f) => {
        const pct = Math.max(4, Math.round((f.totalBytes / maxBytes) * 100));
        const chips = f.formats
          .map((fid) => `<span class="studio-fmt-chip is-detected">${escapeHtml(FORMAT_DEFS.find((d) => d.id === fid)?.badge || fid)}</span>`)
          .join('');
        return `
          <div class="usb-folder-card">
            <div class="usb-folder-head">
              <strong>📁 ${escapeHtml(f.folder)}</strong>
              <span>${f.trackCount} pistas · ${formatBytesHuman(f.totalBytes)}</span>
            </div>
            <div class="usb-folder-bar"><div class="usb-folder-fill" style="width:${pct}%"></div></div>
            <div class="usb-folder-chips">${chips || '<span class="studio-muted">Sin índice DB</span>'}</div>
          </div>
        `;
      })
      .join('');

    const codecsHtml = s.codecStats
      .map((c) => `<span class="codec-pill">${escapeHtml(c.ext)}: <strong>${c.count}</strong></span>`)
      .join('');

    mapEl.innerHTML = `
      <div class="codec-pills-row">${codecsHtml}</div>
      <div class="usb-folder-list">${foldersHtml}</div>
    `;
  }

  renderFormatPads() {
    const grid = document.getElementById('studio-format-pads');
    if (!grid) return;
    grid.innerHTML = FORMAT_DEFS.map((f) => {
      const selected = this.selectedFormats.has(f.id);
      return `
        <button type="button" class="studio-pad ${selected ? 'is-selected' : ''}" data-fmt="${f.id}" aria-pressed="${selected}">
          <div class="studio-pad-top">
            <span class="studio-pad-badge">${f.badge}</span>
            <span class="studio-pad-led"></span>
          </div>
          <div class="studio-pad-name">${f.label}</div>
          <div class="studio-pad-sub">${f.sub}</div>
        </button>
      `;
    }).join('');

    grid.querySelectorAll('.studio-pad').forEach((btn) => {
      btn.addEventListener('click', () => {
        const fid = btn.dataset.fmt;
        if (this.selectedFormats.has(fid)) {
          this.selectedFormats.delete(fid);
        } else {
          this.selectedFormats.add(fid);
        }
        const active = this.selectedFormats.has(fid);
        btn.classList.toggle('is-selected', active);
        btn.setAttribute('aria-pressed', String(active));
      });
    });
  }

  async pickAudioFiles() {
    try {
      const tracks = await this.invoke('pick_audio_files_cmd');
      if (Array.isArray(tracks) && tracks.length) {
        this.playlistTracks.push(...tracks);
        this.renderPlaylistTable();
        this.drawCurve();
        showToast(`${tracks.length} pistas añadidas al setlist`, 'success');
      }
    } catch (err) {
      showToast(`Error leyendo audio: ${err}`, 'error');
    }
  }

  async addLocalPaths(paths) {
    try {
      const tracks = await this.invoke('inspect_local_audio_files_cmd', { paths });
      if (Array.isArray(tracks) && tracks.length) {
        this.playlistTracks.push(...tracks);
        this.renderPlaylistTable();
        this.drawCurve();
        showToast(`${tracks.length} archivos añadidos por arrastre`, 'success');
      } else {
        showToast('No se encontraron archivos de audio válidos en el arrastre.', 'warning');
      }
    } catch (err) {
      showToast(`Error procesando archivos arrastrados: ${err}`, 'error');
    }
  }

  async pickAndImportPlaylist() {
    let filePath = null;
    try {
      filePath = await this.invoke('pick_playlist_file_cmd');
    } catch (err) {
      showToast(`Error abriendo selector de lista: ${err}`, 'error');
      return;
    }
    if (!filePath) return;

    const usbRoot = getBridge()?.getCurrentRootPath?.() || null;
    this.openProgressModal({
      title: 'Importar lista de reproducción',
      msg: 'Leyendo archivo de playlist…',
      initialLog: `Origen: ${filePath}`,
    });

    try {
      const res = await this.invoke('import_studio_playlist_cmd', { filePath, usbRoot });
      if (!res?.tracks?.length) {
        this.finishProgressModal({
          ok: false,
          msg: '⚠️ La lista importada no contiene pistas reconocibles.',
          level: 'warn',
        });
        showToast('La lista importada no contiene pistas reconocibles.', 'warning');
        return;
      }
      this.playlistTracks = res.tracks;
      if (res.suggestedTitle) {
        this.playlistTitle = res.suggestedTitle;
        const input = document.getElementById('studio-playlist-title');
        if (input) input.value = res.suggestedTitle;
      }
      this.renderPlaylistTable();
      this.drawCurve();
      this.finishProgressModal({
        ok: true,
        msg: `✅ Importadas ${res.tracks.length} pistas (${res.suggestedTitle || 'Playlist'})`,
        level: 'ok',
        resultHtml: `<p><strong>${res.tracks.length}</strong> pistas importadas en el setlist <strong>${escapeHtml(res.suggestedTitle || 'Playlist')}</strong>.</p>`,
      });
      getBridge()?.appendLog?.(
        `Importada playlist "${res.suggestedTitle || 'Playlist'}" (${res.tracks.length} pistas).`,
        true
      );
      showToast(`Importadas ${res.tracks.length} pistas (${res.suggestedTitle})`, 'success');
    } catch (err) {
      const msg = String(err || 'Error desconocido');
      const cancelled = msg.toLowerCase().includes('cancelad');
      this.finishProgressModal({
        ok: false,
        cancelled,
        msg: cancelled ? '⏹ Importación cancelada por el usuario.' : `❌ Error importando playlist: ${msg}`,
        level: cancelled ? 'cancel' : 'error',
      });
      if (cancelled) {
        showToast('Importación cancelada', 'warning');
      } else {
        showToast(`Error importando playlist: ${msg}`, 'error');
      }
    }
  }

  handleHarmonicSort() {
    if (this.playlistTracks.length < 2) {
      showToast('Añade al menos 2 pistas para ordenar armónicamente.', 'info');
      return;
    }
    const anchorId = this.deck?.currentTrack?.id || null;
    this.playlistTracks = sortTracksHarmonically(this.playlistTracks, anchorId);
    document
      .querySelectorAll('#studio-playlist-table thead th[aria-sort]')
      .forEach((h) => h.removeAttribute('aria-sort'));
    this.renderPlaylistTable();
    this.drawCurve();
    this.announceStatus('Playlist ordenada por rueda Camelot y flujo de BPM');
    showToast('Setlist optimizado armónicamente (Camelot + BPM)', 'success');
  }

  async generateSingleTrackAiCues(track, btn = null) {
    if (!track) return;
    if (btn) {
      btn.disabled = true;
      btn.textContent = '⏳';
    }
    try {
      const usbRoot = getBridge()?.getCurrentRootPath?.() || null;
      const cueSuffix = getBridge()?.getAutoCueSuffix?.() ?? 'IA';
      const res = await this.invoke('generate_track_ai_cues_cmd', {
        track,
        usbRoot,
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
        this.syncTrackCuesAcrossLists(track);
        if (this.deck?.currentTrack?.id === track.id) {
          this.deck.currentTrack.cuePoints = res.cues.map((c) => ({ ...c }));
          if (Array.isArray(track.beatGrid)) {
            this.deck.currentTrack.beatGrid = track.beatGrid;
          }
          if (track.beatGridSource) {
            this.deck.currentTrack.beatGridSource = track.beatGridSource;
          }
          if (track.bpm > 0) {
            this.deck.currentTrack.bpm = track.bpm;
          }
          this.deck.updateTrackReadouts();
          this.deck.syncCuePads();
          this.deck.drawWaveform();
        }
        this.renderPlaylistTable();
        this.drawCurve();
        const cnt = res.generatedCount || 0;
        showToast(
          cnt > 0
            ? `IA: ${cnt} Hot Cues generados para "${track.title || track.filename}"`
            : 'Se conservan tus cues existentes (sin huecos libres).',
          cnt > 0 ? 'success' : 'info'
        );
      }
    } catch (err) {
      showToast(`Error generando Auto-Cues: ${err}`, 'error');
    } finally {
      if (btn && btn.isConnected) {
        btn.disabled = false;
        btn.innerHTML = AI_SPARKLES_ICON_SVG;
      }
    }
  }

  async generatePlaylistAiCues() {
    if (!this.playlistTracks.length) {
      showToast('Añade pistas o carga una playlist para detectar Hot Cues con IA.', 'info');
      return;
    }
    const usbRoot = getBridge()?.getCurrentRootPath?.() || null;
    this.openProgressModal({
      title: 'Hot Cues estructurales con IA local',
      msg: 'Analizando sub-graves, breaks, drops y transientes…',
      initialLog: `Pistas en setlist: ${this.playlistTracks.length} (tus cues manuales se conservan)`,
    });
    try {
      const cueSuffix = getBridge()?.getAutoCueSuffix?.() ?? 'IA';
      const results = await this.invoke('generate_playlist_ai_cues_cmd', {
        tracks: this.playlistTracks,
        usbRoot,
        skipExistingManual: false,
        cueSuffix,
      });
      const byId = new Map((results || []).map((r) => [r.trackId, r]));
      let totalAdded = 0;
      let updatedTracks = 0;
      for (const tr of this.playlistTracks) {
        const res = byId.get(tr.id);
        if (!res) continue;
        tr.cuePoints = res.cues;
        if ((!tr.bpm || tr.bpm <= 0) && res.detectedBpm > 0) {
          tr.bpm = res.detectedBpm;
        }
        if (Array.isArray(res.beatGrid) && res.beatGrid.length && (!Array.isArray(tr.beatGrid) || !tr.beatGrid.length || res.beatGridSource === 'ia')) {
          tr.beatGrid = res.beatGrid;
        }
        if (res.beatGridSource) {
          tr.beatGridSource = res.beatGridSource;
        }
        this.syncTrackCuesAcrossLists(tr);
        if (res.generatedCount > 0) {
          updatedTracks += 1;
          totalAdded += res.generatedCount;
        }
        if (this.deck?.currentTrack?.id === tr.id) {
          this.deck.currentTrack.cuePoints = res.cues.map((c) => ({ ...c }));
          if (Array.isArray(tr.beatGrid)) {
            this.deck.currentTrack.beatGrid = tr.beatGrid;
          }
          if (tr.beatGridSource) {
            this.deck.currentTrack.beatGridSource = tr.beatGridSource;
          }
          if (res.detectedBpm > 0 && (!this.deck.currentTrack.bpm || this.deck.currentTrack.bpm <= 0)) {
            this.deck.currentTrack.bpm = res.detectedBpm;
          }
          this.deck.updateTrackReadouts();
          this.deck.syncCuePads();
          this.deck.drawWaveform();
        }
      }
      this.renderPlaylistTable();
      this.drawCurve();
      this.finishProgressModal({
        ok: true,
        msg: `✨ Análisis IA completado: ${totalAdded} Hot Cues añadidos en ${updatedTracks} pistas.`,
        level: 'ok',
        resultHtml: `<p>Detectados <strong>${totalAdded}</strong> Hot Cues adaptados a la estructura real y transients de cada tema (<em>A–H</em>) en <strong>${updatedTracks}</strong> pistas. Tus cues manuales anteriores se han conservado.</p>`,
      });
      getBridge()?.appendLog?.(
        `IA Hot Cues en setlist: ${totalAdded} cues detectados en ${updatedTracks} pistas.`,
        true
      );
      showToast(`IA: ${totalAdded} Hot Cues añadidos en ${updatedTracks} pistas`, 'success');
    } catch (err) {
      const msg = String(err || 'Error desconocido');
      const cancelled = msg.toLowerCase().includes('cancelad');
      this.finishProgressModal({
        ok: false,
        cancelled,
        msg: cancelled ? '⏹ Análisis cancelado.' : `❌ Error generando Hot Cues: ${msg}`,
        level: cancelled ? 'cancel' : 'error',
      });
    }
  }

  dedupePlaylist() {
    if (!this.playlistTracks.length) return;
    const seen = new Set();
    const kept = [];
    for (const tr of this.playlistTracks) {
      const k = trackMatchKeyJs(tr);
      if (!seen.has(k)) {
        seen.add(k);
        kept.push(tr);
      }
    }
    const removed = this.playlistTracks.length - kept.length;
    if (removed === 0) {
      showToast('No hay pistas duplicadas en este setlist.', 'info');
      return;
    }
    this.playlistTracks = kept;
    this.renderPlaylistTable();
    this.drawCurve();
    showToast(`Eliminados ${removed} duplicados del setlist.`, 'success');
  }

  reorderTracksByIdList(orderedIds) {
    const byId = new Map(this.playlistTracks.map((t) => [t.id, t]));
    const reordered = [];
    for (const id of orderedIds) {
      const t = byId.get(id);
      if (t) {
        reordered.push(t);
        byId.delete(id);
      }
    }
    for (const rem of byId.values()) reordered.push(rem);
    this.playlistTracks = reordered;
    // Update row numbering badges and sort metadata cleanly
    const rows = document.querySelectorAll('#studio-playlist-tbody tr.studio-row');
    rows.forEach((r, idx) => {
      const numCell = r.querySelector('.studio-row-idx');
      if (numCell) {
        const nextNum = String(idx + 1);
        numCell.textContent = nextNum;
        numCell.dataset.sortVal = nextNum;
      }
    });
    this.drawCurve();
  }

  renderPlaylistTable() {
    const tbody = document.getElementById('studio-playlist-tbody');
    const emptyEl = document.getElementById('studio-playlist-empty');
    const statsEl = document.getElementById('studio-playlist-stats');
    if (!tbody) return;

    const totalSec = this.playlistTracks.reduce((acc, t) => acc + (t.durationSec || 0), 0);
    const totalBytes = this.playlistTracks.reduce((acc, t) => acc + (t.fileSize || 0), 0);
    const validBpms = this.playlistTracks.map((t) => t.bpm).filter((b) => b > 0);
    const bpmText = validBpms.length
      ? `${Math.min(...validBpms).toFixed(0)}–${Math.max(...validBpms).toFixed(0)} BPM`
      : '-- BPM';

    if (statsEl) {
      statsEl.textContent = `${this.playlistTracks.length} pistas · ${formatTime(totalSec)} · ${formatBytesHuman(totalBytes)} · ${bpmText}`;
    }

    if (!this.playlistTracks.length) {
      tbody.innerHTML = '';
      if (emptyEl) emptyEl.hidden = false;
      return;
    }
    if (emptyEl) emptyEl.hidden = true;

    const usbKeySet = new Set(
      (this.usbSummary?.existingTracks || []).map((u) => trackMatchKeyJs(u))
    );
    const deckTrack = this.deck?.currentTrack || null;
    const filterQ = (document.getElementById('studio-filter-setlist')?.value || '').trim().toLowerCase();

    const rowsToRender = this.playlistTracks
      .map((tr, idx) => ({ tr, idx }))
      .filter(({ tr }) => {
        if (!filterQ) return true;
        return (
          tr.title.toLowerCase().includes(filterQ) ||
          tr.artist.toLowerCase().includes(filterQ) ||
          tr.filename.toLowerCase().includes(filterQ) ||
          tr.musicalKey.toLowerCase().includes(filterQ)
        );
      });

    if (!rowsToRender.length) {
      tbody.innerHTML = `<tr><td colspan="9" class="studio-empty-state">No hay pistas que coincidan con "${escapeHtml(filterQ)}".</td></tr>`;
      return;
    }

    tbody.innerHTML = rowsToRender
      .map(({ tr, idx }) => {
        const isPlaying = deckTrack && deckTrack.id === tr.id;
        const harm = deckTrack && !isPlaying ? evaluateHarmonicMatch(deckTrack, tr) : null;
        const isHarmonic = harm && harm.score >= 2;
        const harmTag = isHarmonic
          ? harm.relation === 'exact'
            ? 'EXACT'
            : harm.relation === 'relative'
              ? 'REL'
              : harm.relation === 'adjacent'
                ? 'ADJ'
                : 'SYNC'
          : '';
        const onUsb = tr.sourceKind === 'usb-file' || usbKeySet.has(trackMatchKeyJs(tr));
        const cueCount = Array.isArray(tr.cuePoints) ? tr.cuePoints.length : 0;
        const { stem, ext } = splitFileExtension(tr.filename);

        return `
          <tr class="studio-row ${isPlaying ? 'is-deck-active' : ''} ${isHarmonic ? 'is-harmonic-match' : ''}" data-track-id="${escapeHtml(tr.id)}">
            <td class="col-drag">
              <button type="button" class="drag-handle" aria-label="Reordenar ${escapeHtml(tr.title)}" title="Arrastrar o usar flechas ↑/↓">⋮⋮</button>
            </td>
            <td class="studio-row-idx" data-sort-val="${idx + 1}">${idx + 1}</td>
            <td class="col-play">
              <button type="button" class="studio-play-mini ${isPlaying ? 'active' : ''}" data-action="play" title="Preescuchar en Deck">▶</button>
            </td>
            <td class="col-title" data-sort-val="${escapeHtml(tr.artist + ' ' + tr.title)}">
              <div class="track-cell-main">
                <div class="track-primary-line">
                  <span class="track-title-txt">${escapeHtml(tr.title || stem)}</span>
                  ${cueCount > 0 ? `<span class="cue-count-badge" title="${cueCount} puntos Hot Cue guardados">${cueCount} CUE${cueCount > 1 ? 'S' : ''}</span>` : ''}
                  ${isHarmonic ? `<span class="harm-match-badge" title="Compatible armónicamente con el Deck actual">${harmTag}</span>` : ''}
                </div>
                <div class="track-sub-line">
                  <span class="track-artist-txt">${escapeHtml(tr.artist)}</span>
                  <span class="track-file-wrap" title="${escapeHtml(tr.filename)}">
                    <span class="track-file-stem">${escapeHtml(stem)}</span><span class="track-file-ext">${escapeHtml(ext)}</span>
                  </span>
                </div>
              </div>
            </td>
            <td class="col-bpm mono" data-sort-val="${tr.bpm || 0}">${tr.bpm > 0 ? tr.bpm.toFixed(1) : '—'}</td>
            <td class="col-key" data-sort-val="${escapeHtml(tr.musicalKey || '')}">${renderCamelotBadgeHtml(tr.musicalKey)}</td>
            <td class="col-dur mono" data-sort-val="${tr.durationSec || 0}">${tr.durationSec > 0 ? formatTime(tr.durationSec) : '—'}</td>
            <td class="col-usb" data-sort-val="${onUsb ? '1' : '0'}">
              <span class="usb-origin-pill ${onUsb ? 'on-usb' : 'to-copy'}">${onUsb ? st('in_usb') : st('copy_local')}</span>
            </td>
            <td class="col-actions">
              <button type="button" class="mac-btn mac-btn-xs" data-action="ai-cues" title="${escapeHtml(st('ai_cues_row_title'))}">${AI_SPARKLES_ICON_SVG}</button>
              <button type="button" class="mac-btn mac-btn-xs" data-action="edit" title="${escapeHtml(st('edit_track_title'))}">✎</button>
              <button type="button" class="mac-btn mac-btn-xs" data-action="remove" title="${escapeHtml(st('remove_track_title'))}">✕</button>
            </td>
          </tr>
        `;
      })
      .join('');

    tbody.querySelectorAll('[data-action]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const row = btn.closest('tr.studio-row');
        const tid = row?.dataset.trackId;
        const trIdx = this.playlistTracks.findIndex((t) => t.id === tid);
        if (trIdx < 0) return;
        const action = btn.dataset.action;
        if (action === 'play') {
          this.deck?.loadTrack(this.playlistTracks[trIdx], true);
        } else if (action === 'ai-cues') {
          this.generateSingleTrackAiCues(this.playlistTracks[trIdx], btn);
        } else if (action === 'edit') {
          this.openTrackEditModal(this.playlistTracks[trIdx]);
        } else if (action === 'remove') {
          this.playlistTracks.splice(trIdx, 1);
          this.renderPlaylistTable();
          this.drawCurve();
        }
      });
    });
  }

  drawCurve() {
    const canvas = document.getElementById('studio-energy-canvas');
    renderEnergyCurve(canvas, this.playlistTracks, this.deck?.currentTrack?.id || null);
  }

  syncTrackCuesAcrossLists(updatedTrack) {
    if (!updatedTrack) return;
    const cuesCopy = Array.isArray(updatedTrack.cuePoints)
      ? updatedTrack.cuePoints.map((c) => ({ ...c }))
      : [];
    const key = trackMatchKeyJs(updatedTrack);
    for (const t of this.playlistTracks) {
      if (t !== updatedTrack && (t.id === updatedTrack.id || (key && trackMatchKeyJs(t) === key))) {
        t.cuePoints = cuesCopy.map((c) => ({ ...c }));
      }
    }
    for (const t of this.usbSummary?.existingTracks || []) {
      if (t !== updatedTrack && (t.id === updatedTrack.id || (key && trackMatchKeyJs(t) === key))) {
        t.cuePoints = cuesCopy.map((c) => ({ ...c }));
      }
    }
    const updRel = (updatedTrack.usbRelativePath || '').toLowerCase();
    for (const pl of this.usbSummary?.existingPlaylists || []) {
      for (const r of pl.tracks || []) {
        const refRel = (r.usbRelativePath || '').toLowerCase();
        if ((updRel && refRel && updRel === refRel) || (key && r.matchKey === key)) {
          r.cuePoints = cuesCopy.map((c) => ({ ...c }));
        }
      }
    }
  }

  openTrackEditModal(track) {
    this.editingTrackId = track.id;
    this.tapTimes = [];
    document.getElementById('edit-track-title').value = track.title || '';
    document.getElementById('edit-track-artist').value = track.artist || '';
    document.getElementById('edit-track-album').value = track.album || '';
    document.getElementById('edit-track-genre').value = track.genre || '';
    document.getElementById('edit-track-bpm').value = track.bpm > 0 ? track.bpm.toFixed(2) : '';
    document.getElementById('edit-track-key').value = track.musicalKey || '';
    document.getElementById('edit-track-year').value = track.year > 0 ? String(track.year) : '';
    document.getElementById('edit-track-comment').value = track.comment || '';

    const dlg = document.getElementById('studio-track-dialog');
    dlg?.showModal();
  }

  handleTapBpm() {
    const now = performance.now();
    if (this.tapTimes.length && now - this.tapTimes[this.tapTimes.length - 1] > 2200) {
      this.tapTimes = [];
    }
    this.tapTimes.push(now);
    if (this.tapTimes.length > 8) this.tapTimes.shift();
    if (this.tapTimes.length >= 2) {
      const diffs = [];
      for (let i = 1; i < this.tapTimes.length; i++) {
        diffs.push(this.tapTimes[i] - this.tapTimes[i - 1]);
      }
      const avgMs = diffs.reduce((a, b) => a + b, 0) / diffs.length;
      const bpm = Math.round((60000 / avgMs) * 100) / 100;
      if (bpm >= 40 && bpm <= 220) {
        document.getElementById('edit-track-bpm').value = bpm.toFixed(2);
      }
    }
  }

  saveTrackEdit() {
    const idx = this.playlistTracks.findIndex((t) => t.id === this.editingTrackId);
    if (idx < 0) return;
    const t = this.playlistTracks[idx];
    t.title = document.getElementById('edit-track-title').value.trim() || t.filename;
    t.artist = document.getElementById('edit-track-artist').value.trim() || 'Unknown Artist';
    t.album = document.getElementById('edit-track-album').value.trim();
    t.genre = document.getElementById('edit-track-genre').value.trim();
    const rawBpm = parseFloat(document.getElementById('edit-track-bpm').value);
    t.bpm = Number.isFinite(rawBpm) && rawBpm > 0 ? Math.round(rawBpm * 100) / 100 : 0;
    const rawKey = document.getElementById('edit-track-key').value.trim();
    t.musicalKey = rawKey ? normalizeToCamelot(rawKey) : '';
    const yr = parseInt(document.getElementById('edit-track-year').value, 10);
    t.year = Number.isFinite(yr) && yr > 0 ? yr : 0;
    t.comment = document.getElementById('edit-track-comment').value.trim();

    if (this.deck?.currentTrack?.id === t.id) {
      this.deck.currentTrack = t;
      this.deck.updateTrackReadouts();
    }
    this.renderPlaylistTable();
    this.drawCurve();
    showToast(`Metadatos actualizados: ${t.title}`, 'success');
  }

  async exportStandalone(ext) {
    if (!this.playlistTracks.length) {
      showToast('Añade al menos una pista antes de exportar.', 'warning');
      return;
    }
    try {
      const saved = await this.invoke('export_standalone_playlist_cmd', {
        playlistTitle: this.playlistTitle || 'Setlist',
        defaultExt: ext,
        tracks: this.playlistTracks,
      });
      if (saved) {
        showToast(`Playlist guardada en: ${saved}`, 'success');
      }
    } catch (err) {
      showToast(`Error exportando .${ext}: ${err}`, 'error');
    }
  }

  async startExportReview() {
    const usbRoot = getBridge()?.getCurrentRootPath?.();
    if (!usbRoot) {
      showToast(st('no_usb'), 'warning');
      return;
    }
    if (!this.playlistTitle.trim()) {
      showToast('Escribe un nombre para la playlist antes de exportar.', 'warning');
      document.getElementById('studio-playlist-title')?.focus();
      return;
    }
    if (!this.playlistTracks.length) {
      showToast('Añade al menos una pista al setlist.', 'warning');
      return;
    }
    const formats = [...this.selectedFormats];
    if (!formats.length) {
      showToast('Selecciona al menos un formato DJ de destino.', 'warning');
      return;
    }

    try {
      const reports = await this.invoke('analyze_studio_export_cmd', {
        usbRoot,
        playlistTitle: this.playlistTitle.trim(),
        tracks: this.playlistTracks,
        targetFormats: formats,
      });
      this.lastConflicts = reports || [];
      this.strategyOverrides = new Map(
        this.lastConflicts.map((r) => [r.format, r.strategy])
      );
      this.openConflictModal(reports);
    } catch (err) {
      showToast(`Error analizando exportación: ${err}`, 'error');
    }
  }

  openConflictModal(reports) {
    const body = document.getElementById('conflict-dialog-body');
    const summaryBar = document.getElementById('conflict-transfer-summary');
    if (!body) return;

    const firstDiff = reports[0]?.diff;
    if (summaryBar && firstDiff) {
      summaryBar.textContent = `Audio a copiar al USB: ${formatBytesHuman(firstDiff.bytesToCopy)} (${this.playlistTracks.length - firstDiff.reusedFilesCount} nuevos · ${firstDiff.reusedFilesCount} reutilizados sin duplicar)`;
    }

    body.innerHTML = reports
      .map((rep) => {
        const hasConflict = Boolean(rep.existingPlaylist);
        const curStrat = this.strategyOverrides.get(rep.format) || rep.strategy;
        return `
          <div class="conflict-card ${hasConflict ? 'has-conflict' : ''}">
            <div class="conflict-card-top">
              <div>
                <strong>${escapeHtml(rep.formatLabel)}</strong>
                <div class="conflict-sub">
                  ${hasConflict
                    ? `⚠️ Ya existe "${escapeHtml(rep.existingPlaylist.name)}" (${rep.existingPlaylist.tracks.length} pistas)`
                    : '✨ Playlist nueva en este formato'}
                </div>
              </div>
              <select class="mac-select conflict-select" data-conflict-fmt="${escapeHtml(rep.format)}">
                ${hasConflict ? `<option value="rename" ${curStrat === 'rename' ? 'selected' : ''}>Renombrar (${escapeHtml(rep.renamedTitle)})</option>` : ''}
                <option value="update" ${curStrat === 'update' ? 'selected' : ''}>${hasConflict ? 'Sobrescribir / Actualizar' : 'Crear playlist'}</option>
                ${hasConflict ? `<option value="merge" ${curStrat === 'merge' ? 'selected' : ''}>Combinar (añadir nuevas sin borrar)</option>` : ''}
                <option value="skip" ${curStrat === 'skip' ? 'selected' : ''}>Omitir este formato</option>
              </select>
            </div>
            <div class="conflict-diff-pills">
              <span class="diff-pill diff-add">+${rep.diff.added.length} nuevas</span>
              <span class="diff-pill diff-keep">=${rep.diff.kept.length} ya presentes</span>
              ${rep.diff.removedFromExisting.length ? `<span class="diff-pill diff-rem">-${rep.diff.removedFromExisting.length} fuera si sobrescribes</span>` : ''}
            </div>
          </div>
        `;
      })
      .join('');

    body.querySelectorAll('.conflict-select').forEach((sel) => {
      sel.addEventListener('change', () => {
        this.strategyOverrides.set(sel.dataset.conflictFmt, sel.value);
      });
    });

    document.getElementById('studio-conflict-dialog')?.showModal();
  }

  openProgressModal({ title = st('progress_title'), msg = 'Preparando…', initialLog = '' } = {}) {
    const progressDlg = document.getElementById('studio-progress-dialog');
    const titleEl = document.getElementById('studio-progress-title');
    const closeBtn = document.getElementById('studio-progress-close');
    const cancelBtn = document.getElementById('studio-progress-cancel');
    const doneEl = document.getElementById('studio-progress-result');
    const logEl = document.getElementById('studio-progress-log');
    const logCountEl = document.getElementById('studio-progress-log-count');
    const barEl = document.getElementById('studio-progress-bar');

    if (titleEl) titleEl.textContent = title;
    if (doneEl) {
      doneEl.hidden = true;
      doneEl.innerHTML = '';
    }
    if (logEl) logEl.innerHTML = '';
    this.progressLogCount = 0;
    this._lastProgressLogMsg = '';
    if (logCountEl) logCountEl.textContent = '0 eventos';

    this.isExporting = true;
    this.cancelRequested = false;
    if (closeBtn) closeBtn.disabled = true;
    if (cancelBtn) {
      cancelBtn.disabled = false;
      cancelBtn.textContent = st('cancel');
    }
    if (barEl) {
      barEl.classList.add('is-active');
      barEl.removeAttribute('value');
      barEl.max = 100;
    }

    this.updateExportProgressModal({ phase: 'scan', current: 0, total: 0, message: msg });
    if (initialLog) this.appendProgressLog(initialLog, 'info');
    if (progressDlg && !progressDlg.open) {
      progressDlg.showModal();
    }
  }

  appendProgressLog(message, level = 'info') {
    const msg = String(message || '').trim();
    if (!msg) return;
    if (msg === this._lastProgressLogMsg && level !== 'error' && level !== 'cancel') return;
    this._lastProgressLogMsg = msg;

    const logEl = document.getElementById('studio-progress-log');
    if (!logEl) return;

    const now = new Date();
    const ts = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}:${String(now.getSeconds()).padStart(2, '0')}`;

    const row = document.createElement('div');
    row.className = `studio-log-line is-${level}`;
    const tsSpan = document.createElement('span');
    tsSpan.className = 'studio-log-ts';
    tsSpan.textContent = `[${ts}]`;
    const txtSpan = document.createElement('span');
    txtSpan.className = 'studio-log-txt';
    txtSpan.textContent = msg;
    row.append(tsSpan, txtSpan);
    logEl.appendChild(row);

    while (logEl.children.length > 400) {
      logEl.removeChild(logEl.firstElementChild);
    }
    this.progressLogCount += 1;
    const logCountEl = document.getElementById('studio-progress-log-count');
    if (logCountEl) {
      logCountEl.textContent = `${this.progressLogCount} ${this.progressLogCount === 1 ? 'evento' : 'eventos'}`;
    }
    logEl.scrollTop = logEl.scrollHeight;
  }

  finishProgressModal({ ok = false, cancelled = false, msg = '', level = 'info', resultHtml = '' } = {}) {
    this.isExporting = false;
    const closeBtn = document.getElementById('studio-progress-close');
    const cancelBtn = document.getElementById('studio-progress-cancel');
    const barEl = document.getElementById('studio-progress-bar');
    const doneEl = document.getElementById('studio-progress-result');
    const msgEl = document.getElementById('studio-progress-msg');
    const countEl = document.getElementById('studio-progress-count');

    if (closeBtn) closeBtn.disabled = false;
    if (cancelBtn) {
      cancelBtn.disabled = true;
      cancelBtn.textContent = st('cancel');
    }
    if (barEl) {
      barEl.classList.remove('is-active');
      if (ok) {
        barEl.max = 100;
        barEl.value = 100;
      } else if (!barEl.hasAttribute('value')) {
        barEl.max = 100;
        barEl.value = 0;
      }
    }
    if (msgEl && msg) msgEl.textContent = msg;
    if (countEl && ok) countEl.textContent = '100%';
    else if (countEl && cancelled) countEl.textContent = 'Cancelado';
    if (doneEl && resultHtml) {
      doneEl.hidden = false;
      doneEl.innerHTML = resultHtml;
    }
    if (msg) this.appendProgressLog(msg, level || (ok ? 'ok' : cancelled ? 'cancel' : 'error'));
  }

  async requestCancelOperation() {
    if (!this.isExporting || this.cancelRequested) return;
    this.cancelRequested = true;
    const cancelBtn = document.getElementById('studio-progress-cancel');
    if (cancelBtn) {
      cancelBtn.disabled = true;
      cancelBtn.textContent = 'Cancelando…';
    }
    this.appendProgressLog('⏹ Cancelación solicitada; deteniendo tras el paso actual…', 'warn');
    try {
      await this.invoke('cancel_studio_operation_cmd');
    } catch (err) {
      console.warn('Cancel studio operation:', err);
    }
  }

  updateExportProgressModal(prog) {
    if (!prog) return;
    const msgEl = document.getElementById('studio-progress-msg');
    const barEl = document.getElementById('studio-progress-bar');
    const countEl = document.getElementById('studio-progress-count');
    const total = Number(prog.total || 0);
    const current = Number(prog.current || 0);
    const phase = String(prog.phase || 'info');

    if (msgEl) msgEl.textContent = prog.message || 'Procesando…';
    if (total > 0) {
      const pct = Math.min(100, Math.round((current / total) * 100));
      if (barEl) {
        barEl.max = 100;
        barEl.value = pct;
      }
      if (countEl) countEl.textContent = `${current} / ${total} (${pct}%)`;
    } else {
      if (barEl) barEl.removeAttribute('value');
      if (countEl) countEl.textContent = 'Escaneando…';
    }

    const level =
      phase === 'copy-audio'
        ? 'copy'
        : phase === 'reuse-audio'
          ? 'reuse'
          : phase === 'write-db'
            ? 'db'
            : phase === 'backup' || phase === 'warn'
              ? 'warn'
              : phase === 'error'
                ? 'error'
                : phase === 'cancelled'
                  ? 'cancel'
                  : 'info';
    this.appendProgressLog(prog.message, level);
  }

  async executeExport() {
    const usbRoot = getBridge()?.getCurrentRootPath?.();
    if (!usbRoot) return;

    this.openProgressModal({
      title: st('progress_title'),
      msg: 'Analizando USB destino y preparando exportación…',
      initialLog: `Exportando "${this.playlistTitle.trim()}" (${this.playlistTracks.length} pistas) hacia ${usbRoot}`,
    });

    const strategiesObj = {};
    for (const [k, v] of this.strategyOverrides.entries()) {
      strategiesObj[k] = v;
    }

    try {
      const result = await this.invoke('execute_studio_export_cmd', {
        usbRoot,
        playlistTitle: this.playlistTitle.trim(),
        tracks: this.playlistTracks,
        targetFormats: [...this.selectedFormats],
        strategies: strategiesObj,
        createBackup: this.createBackup,
        cuesMode: 'include-all',
      });

      const resultHtml = `
        <p><strong>${result.exportedFormats.length}</strong> formatos escritos · <strong>${result.copiedAudioFiles}</strong> archivos copiados · <strong>${result.reusedAudioFiles}</strong> reutilizados.</p>
        ${result.backupFolder ? `<p class="studio-muted">Backup guardado en: <code>${escapeHtml(result.backupFolder)}</code></p>` : ''}
        <ul class="written-files-list">${result.writtenFiles.map((f) => `<li><code>${escapeHtml(f)}</code></li>`).join('')}</ul>
      `;
      this.finishProgressModal({
        ok: true,
        msg: '✅ Exportación completada correctamente',
        level: 'ok',
        resultHtml,
      });

      getBridge()?.appendLog?.(
        `Playlist Studio exportó "${this.playlistTitle}" a [${result.exportedFormats.join(', ')}] (${result.copiedAudioFiles} copiados, ${result.reusedAudioFiles} reutilizados).`,
        true
      );
      getBridge()?.playDedupeSound?.('success');
      getBridge()?.refreshCurrentUsb?.();
      this.scanUsb(usbRoot);
    } catch (err) {
      const msg = String(err || 'Error desconocido');
      const cancelled = msg.toLowerCase().includes('cancelad');
      this.finishProgressModal({
        ok: false,
        cancelled,
        msg: cancelled ? '⏹ Exportación cancelada por el usuario.' : `❌ Error: ${msg}`,
        level: cancelled ? 'cancel' : 'error',
      });
      getBridge()?.playDedupeSound?.(cancelled ? 'warning' : 'error');
    }
  }

  bindUsbTransferDialogEvents(dlg) {
    if (!dlg) return;

    const srcSelect = document.getElementById('transfer-source-select');
    const dstSelect = document.getElementById('transfer-target-select');

    srcSelect?.addEventListener('change', () => {
      if (srcSelect.value) this.loadTransferSourceSummary(srcSelect.value);
    });
    dstSelect?.addEventListener('change', () => {
      this.transferState.targetRoot = dstSelect.value;
      this.updateTransferTargetMeta();
    });

    document.getElementById('transfer-source-browse')?.addEventListener('click', async () => {
      const picked = await this.invoke('pick_usb_directory_cmd', {
        title: 'Seleccionar USB o carpeta de origen',
      });
      if (!picked) return;
      this.ensureTransferSelectOption(srcSelect, picked);
      srcSelect.value = picked;
      await this.loadTransferSourceSummary(picked);
    });

    document.getElementById('transfer-target-browse')?.addEventListener('click', async () => {
      const picked = await this.invoke('pick_usb_directory_cmd', {
        title: 'Seleccionar USB o carpeta de destino',
      });
      if (!picked) return;
      this.ensureTransferSelectOption(dstSelect, picked);
      dstSelect.value = picked;
      this.transferState.targetRoot = picked;
      this.updateTransferTargetMeta();
    });

    dlg.querySelectorAll('input[name="transfer-mode"]').forEach((radio) => {
      radio.addEventListener('change', () => {
        if (!radio.checked) return;
        this.transferState.mode = radio.value;
        this.syncTransferModePanels();
      });
    });

    document.getElementById('transfer-search-input')?.addEventListener('input', () => {
      this.renderTransferChecklist();
    });

    document.getElementById('transfer-sel-visible')?.addEventListener('click', () => {
      for (const pl of this.getFilteredTransferPlaylists()) {
        this.transferState.selectedIds.add(pl.id);
      }
      this.renderTransferChecklist();
      this.resetTransferAnalysis();
    });

    document.getElementById('transfer-sel-clear')?.addEventListener('click', () => {
      this.transferState.selectedIds.clear();
      this.renderTransferChecklist();
      this.resetTransferAnalysis();
    });

    dlg.querySelectorAll('input[name="transfer-dest-mode"]').forEach((radio) => {
      radio.addEventListener('change', () => {
        if (!radio.checked) return;
        this.transferState.destMode = radio.value;
        const grid = document.getElementById('transfer-dest-formats-grid');
        if (grid) grid.hidden = this.transferState.destMode !== 'custom';
        this.resetTransferAnalysis();
      });
    });

    document.getElementById('transfer-conflict-strategy')?.addEventListener('change', (e) => {
      this.transferState.conflictStrategy = e.target.value;
    });
    document.getElementById('transfer-cues-mode')?.addEventListener('change', (e) => {
      this.transferState.cuesMode = e.target.value || 'user-only';
    });
    document.getElementById('transfer-skip-missing')?.addEventListener('change', (e) => {
      this.transferState.skipMissing = Boolean(e.target.checked);
    });
    document.getElementById('transfer-backup-check')?.addEventListener('change', (e) => {
      this.transferState.createBackup = Boolean(e.target.checked);
    });

    document.getElementById('transfer-btn-analyze')?.addEventListener('click', () => {
      this.analyzeTransferBatch();
    });

    document.getElementById('transfer-btn-run')?.addEventListener('click', () => {
      this.executeTransferBatch();
    });
  }

  ensureTransferSelectOption(selectEl, pathValue) {
    if (!selectEl || !pathValue) return;
    if (![...selectEl.options].some((o) => o.value === pathValue)) {
      const opt = document.createElement('option');
      opt.value = pathValue;
      opt.textContent = `📁 ${pathValue}`;
      selectEl.appendChild(opt);
    }
  }

  async openUsbTransferDialog(forcedMode = null) {
    const dlg = document.getElementById('studio-usb-transfer-dialog');
    const mainSelect = document.getElementById('drive-select');
    const srcSelect = document.getElementById('transfer-source-select');
    const dstSelect = document.getElementById('transfer-target-select');
    if (!dlg || !srcSelect || !dstSelect) return;

    srcSelect.innerHTML = '';
    dstSelect.innerHTML = '';
    if (mainSelect) {
      for (const opt of mainSelect.options) {
        if (!opt.value) continue;
        const o1 = document.createElement('option');
        o1.value = opt.value;
        o1.textContent = opt.textContent;
        srcSelect.appendChild(o1);
        const o2 = document.createElement('option');
        o2.value = opt.value;
        o2.textContent = opt.textContent;
        dstSelect.appendChild(o2);
      }
    }

    const activeRoot = getBridge()?.getCurrentRootPath?.() || this.usbSummary?.rootPath || srcSelect.options[0]?.value || '';
    if (activeRoot) {
      this.ensureTransferSelectOption(srcSelect, activeRoot);
      srcSelect.value = activeRoot;
    }

    const altOpt = [...dstSelect.options].find((o) => o.value && o.value !== activeRoot);
    if (altOpt) {
      dstSelect.value = altOpt.value;
    } else {
      const emptyOpt = document.createElement('option');
      emptyOpt.value = '';
      emptyOpt.textContent = '— Elige otro USB o pulsa Examinar… —';
      dstSelect.prepend(emptyOpt);
      dstSelect.value = '';
    }

    this.transferState.sourceRoot = srcSelect.value;
    this.transferState.targetRoot = dstSelect.value;
    this.transferState.selectedIds = new Set(this.explorerSelectedPlIds);
    this.transferState.mode = forcedMode || (this.explorerSelectedPlIds.size > 0 ? 'selection' : 'selection');
    dlg.querySelectorAll('input[name="transfer-mode"]').forEach((r) => {
      r.checked = r.value === this.transferState.mode;
    });
    dlg.querySelectorAll('input[name="transfer-dest-mode"]').forEach((r) => {
      r.checked = r.value === this.transferState.destMode;
    });

    this.renderTransferDestFormats();
    this.syncTransferModePanels();
    this.updateTransferTargetMeta();
    this.resetTransferAnalysis();

    dlg.showModal();
    if (this.transferState.sourceRoot) {
      await this.loadTransferSourceSummary(this.transferState.sourceRoot);
    }
  }

  updateTransferTargetMeta() {
    const meta = document.getElementById('transfer-target-meta');
    if (!meta) return;
    const dst = this.transferState.targetRoot;
    const src = this.transferState.sourceRoot;
    if (!dst) {
      meta.textContent = 'Elige el segundo USB o carpeta donde copiar las playlists.';
    } else if (src && dst === src) {
      meta.textContent = '⚠️ Misma unidad que origen (útil para convertir formatos sin duplicar audio).';
    } else {
      meta.textContent = `Destino: ${dst}`;
    }
    this.resetTransferAnalysis();
  }

  async loadTransferSourceSummary(rootPath) {
    this.transferState.sourceRoot = rootPath;
    const meta = document.getElementById('transfer-source-meta');
    const scanBar = document.getElementById('transfer-scan-progress');
    if (meta) meta.textContent = 'Escaneando playlists del origen…';
    if (scanBar) {
      scanBar.hidden = false;
      scanBar.removeAttribute('value');
    }
    this.isTransferScanning = true;
    try {
      let summary = null;
      if (this.usbSummary && this.usbSummary.rootPath === rootPath) {
        summary = this.usbSummary;
      } else {
        summary = await this.invoke('scan_usb_studio_cmd', { rootDir: rootPath });
      }
      this.transferState.sourceSummary = summary;
      const pls = summary.existingPlaylists || [];
      const validIds = new Set(pls.map((p) => p.id));
      for (const id of [...this.transferState.selectedIds]) {
        if (!validIds.has(id)) this.transferState.selectedIds.delete(id);
      }
      this.transferState.selectedTypes = new Set(summary.detectedFormats || []);
      if (meta) {
        meta.textContent = `${pls.length} playlists · ${summary.audioFilesCount} pistas (${summary.detectedFormats.length} formatos)`;
      }
      this.renderTransferTypeChips();
      this.renderTransferChecklist();
      this.updateTransferAllSummary();
      this.resetTransferAnalysis();
    } catch (err) {
      if (meta) meta.textContent = `⚠ Error escaneando origen: ${err}`;
    } finally {
      this.isTransferScanning = false;
      if (scanBar) scanBar.hidden = true;
    }
  }

  syncTransferModePanels() {
    const mode = this.transferState.mode;
    const selPanel = document.getElementById('transfer-panel-selection');
    const typePanel = document.getElementById('transfer-panel-by-type');
    const allPanel = document.getElementById('transfer-panel-all');
    if (selPanel) selPanel.hidden = mode !== 'selection';
    if (typePanel) typePanel.hidden = mode !== 'by-type';
    if (allPanel) allPanel.hidden = mode !== 'all';
    this.updateTransferAllSummary();
    this.resetTransferAnalysis();
  }

  updateTransferAllSummary() {
    const el = document.getElementById('transfer-all-summary');
    if (!el) return;
    const pls = this.transferState.sourceSummary?.existingPlaylists || [];
    const totalRefs = pls.reduce((acc, p) => acc + (p.tracks?.length || 0), 0);
    el.textContent = pls.length
      ? `Se exportarán todas las ${pls.length} playlists completas (${totalRefs} referencias de pistas) copiando cada archivo de audio una sola vez.`
      : 'No hay playlists detectadas en el USB de origen.';
  }

  renderTransferTypeChips() {
    const grid = document.getElementById('transfer-type-chips');
    if (!grid) return;
    const pls = this.transferState.sourceSummary?.existingPlaylists || [];
    const counts = new Map();
    for (const pl of pls) {
      counts.set(pl.format, (counts.get(pl.format) || 0) + 1);
    }

    grid.innerHTML = FORMAT_DEFS.map((fd) => {
      const n = counts.get(fd.id) || 0;
      const checked = n > 0 && this.transferState.selectedTypes.has(fd.id);
      return `
        <label class="transfer-type-chip ${n === 0 ? 'is-empty' : ''}">
          <span class="transfer-type-left">
            <input type="checkbox" class="transfer-type-chk" value="${escapeHtml(fd.id)}" ${checked ? 'checked' : ''} ${n === 0 ? 'disabled' : ''} />
            <span>${escapeHtml(fd.label)}</span>
          </span>
          <span class="studio-fmt-chip ${n > 0 ? 'is-detected' : ''}">${n}</span>
        </label>
      `;
    }).join('');

    grid.querySelectorAll('.transfer-type-chk').forEach((chk) => {
      chk.addEventListener('change', () => {
        if (chk.checked) this.transferState.selectedTypes.add(chk.value);
        else this.transferState.selectedTypes.delete(chk.value);
        this.resetTransferAnalysis();
      });
    });
  }

  getFilteredTransferPlaylists() {
    const pls = this.transferState.sourceSummary?.existingPlaylists || [];
    const q = (document.getElementById('transfer-search-input')?.value || '').trim().toLowerCase();
    return q
      ? pls.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            (p.folderPath || '').toLowerCase().includes(q) ||
            p.format.toLowerCase().includes(q)
        )
      : pls;
  }

  renderTransferChecklist() {
    const list = document.getElementById('transfer-playlists-checklist');
    if (!list) return;
    const filtered = this.getFilteredTransferPlaylists();
    if (!filtered.length) {
      list.innerHTML = '<p class="studio-muted" style="padding:8px;">Sin playlists que mostrar en origen.</p>';
      return;
    }

    list.innerHTML = filtered
      .map((pl) => {
        const def = FORMAT_DEFS.find((d) => d.id === pl.format);
        const checked = this.transferState.selectedIds.has(pl.id);
        return `
          <label class="transfer-check-row">
            <span class="transfer-check-main">
              <input type="checkbox" class="transfer-pl-chk" value="${escapeHtml(pl.id)}" ${checked ? 'checked' : ''} />
              <span class="studio-fmt-chip is-detected">${escapeHtml(def?.badge || pl.format)}</span>
              <span class="transfer-check-name" title="${escapeHtml(pl.name)}">${escapeHtml(pl.name)}</span>
            </span>
            <span class="studio-muted">${pl.tracks.length} pistas</span>
          </label>
        `;
      })
      .join('');

    list.querySelectorAll('.transfer-pl-chk').forEach((chk) => {
      chk.addEventListener('change', () => {
        if (chk.checked) this.transferState.selectedIds.add(chk.value);
        else this.transferState.selectedIds.delete(chk.value);
        this.resetTransferAnalysis();
      });
    });
  }

  renderTransferDestFormats() {
    const grid = document.getElementById('transfer-dest-formats-grid');
    if (!grid) return;
    grid.hidden = this.transferState.destMode !== 'custom';
    grid.innerHTML = FORMAT_DEFS.map((fd) => {
      const checked = this.transferState.destFormats.has(fd.id);
      return `
        <label class="transfer-type-chip">
          <span class="transfer-type-left">
            <input type="checkbox" class="transfer-dest-fmt-chk" value="${escapeHtml(fd.id)}" ${checked ? 'checked' : ''} />
            <span>${escapeHtml(fd.label)}</span>
          </span>
          <span class="studio-fmt-chip ${checked ? 'is-detected' : ''}">${fd.badge}</span>
        </label>
      `;
    }).join('');

    grid.querySelectorAll('.transfer-dest-fmt-chk').forEach((chk) => {
      chk.addEventListener('change', () => {
        if (chk.checked) this.transferState.destFormats.add(chk.value);
        else this.transferState.destFormats.delete(chk.value);
        chk.closest('.transfer-type-chip')?.querySelector('.studio-fmt-chip')?.classList.toggle('is-detected', chk.checked);
        this.resetTransferAnalysis();
      });
    });
  }

  resetTransferAnalysis() {
    const box = document.getElementById('transfer-analysis-box');
    if (box) {
      box.hidden = true;
      box.textContent = '';
    }
  }

  buildTransferPlaylistPayload() {
    const pls = this.transferState.sourceSummary?.existingPlaylists || [];
    let chosen = [];
    if (this.transferState.mode === 'all') {
      chosen = pls;
    } else if (this.transferState.mode === 'by-type') {
      chosen = pls.filter((p) => this.transferState.selectedTypes.has(p.format));
    } else {
      chosen = pls.filter((p) => this.transferState.selectedIds.has(p.id));
    }

    const customFmts = [...this.transferState.destFormats];
    return chosen.map((pl) => ({
      id: pl.id,
      name: pl.name,
      sourceFormat: pl.format,
      targetFormats: this.transferState.destMode === 'custom' ? customFmts : [pl.format],
      tracks: pl.tracks || [],
    }));
  }

  validateTransferInputs() {
    if (!this.transferState.sourceRoot) {
      showToast('Selecciona un USB o carpeta de origen.', 'warning');
      return null;
    }
    if (!this.transferState.targetRoot) {
      showToast('Selecciona un USB o carpeta de destino diferente.', 'warning');
      return null;
    }
    if (this.transferState.destMode === 'custom' && this.transferState.destFormats.size === 0) {
      showToast('Marca al menos un formato DJ de destino.', 'warning');
      return null;
    }
    const payload = this.buildTransferPlaylistPayload();
    if (!payload.length) {
      showToast('No hay playlists seleccionadas en el modo elegido.', 'warning');
      return null;
    }
    return payload;
  }

  async analyzeTransferBatch() {
    const payload = this.validateTransferInputs();
    if (!payload) return;
    const box = document.getElementById('transfer-analysis-box');
    if (box) {
      box.hidden = false;
      box.textContent = `Analizando ${payload.length} playlists y pistas únicas…`;
    }
    try {
      const rep = await this.invoke('analyze_usb_to_usb_transfer_cmd', {
        sourceUsbRoot: this.transferState.sourceRoot,
        targetUsbRoot: this.transferState.targetRoot,
        playlists: payload,
      });
      if (box) {
        const missingNote = rep.missingOnSourceCount
          ? ` · ⚠️ ${rep.missingOnSourceCount} no encontradas en origen`
          : '';
        const collideNote = rep.collidingPlaylists?.length
          ? `<br>⚠️ Coincidencias en destino (${rep.collidingPlaylists.length}): ${escapeHtml(rep.collidingPlaylists.slice(0, 6).join(', '))}${rep.collidingPlaylists.length > 6 ? '…' : ''}`
          : '';
        box.hidden = false;
        box.innerHTML = `<strong>${rep.playlistCount}</strong> playlists · <strong>${rep.uniqueTracksCount}</strong> pistas únicas · Copiar <strong>${formatBytesHuman(rep.bytesToCopy)}</strong> (${rep.existingOnTargetCount} ya presentes en destino)${missingNote}${collideNote}`;
      }
    } catch (err) {
      if (box) {
        box.hidden = false;
        box.textContent = `❌ Error analizando: ${err}`;
      }
    }
  }

  async executeTransferBatch() {
    const payload = this.validateTransferInputs();
    if (!payload) return;

    const transferDlg = document.getElementById('studio-usb-transfer-dialog');
    transferDlg?.close('confirm');

    this.openProgressModal({
      title: 'Transferencia de Playlists USB → USB',
      msg: `Preparando transferencia de ${payload.length} playlists…`,
      initialLog: `Origen: ${this.transferState.sourceRoot} → Destino: ${this.transferState.targetRoot} (${payload.length} playlists)`,
    });

    try {
      const res = await this.invoke('execute_usb_to_usb_transfer_cmd', {
        sourceUsbRoot: this.transferState.sourceRoot,
        targetUsbRoot: this.transferState.targetRoot,
        playlists: payload,
        conflictStrategy: this.transferState.conflictStrategy,
        skipMissingTracks: this.transferState.skipMissing,
        createBackup: this.transferState.createBackup,
        cuesMode: this.transferState.cuesMode || 'user-only',
      });

      if (res.warnings?.length) {
        for (const w of res.warnings.slice(0, 15)) {
          this.appendProgressLog(`⚠️ ${w}`, 'warn');
        }
      }
      if (res.backupFolder) {
        this.appendProgressLog(`🛡️ Backup guardado en ${res.backupFolder}`, 'info');
      }
      for (const wf of res.writtenFiles || []) {
        this.appendProgressLog(`💾 Escrito: ${wf}`, 'db');
      }

      const warnHtml = res.warnings?.length
        ? `<p class="studio-muted">⚠️ ${res.warnings.length} avisos (primeros 5): ${escapeHtml(res.warnings.slice(0, 5).join(' | '))}</p>`
        : '';
      const resultHtml = `
        <p><strong>${res.exportedPlaylists}</strong> playlists exportadas en <strong>${res.exportedFormats.length}</strong> formatos · <strong>${res.copiedAudioFiles}</strong> pistas copiadas · <strong>${res.reusedAudioFiles}</strong> reutilizadas.</p>
        ${res.skippedMissingTracks ? `<p class="studio-muted">Omitidas ${res.skippedMissingTracks} referencias sin audio en origen.</p>` : ''}
        ${res.backupFolder ? `<p class="studio-muted">Backup en destino: <code>${escapeHtml(res.backupFolder)}</code></p>` : ''}
        ${warnHtml}
        <ul class="written-files-list">${res.writtenFiles.map((f) => `<li><code>${escapeHtml(f)}</code></li>`).join('')}</ul>
      `;
      this.finishProgressModal({
        ok: true,
        msg: '✅ Transferencia entre USB completada',
        level: 'ok',
        resultHtml,
      });

      getBridge()?.appendLog?.(
        `Transferencia USB→USB: ${res.exportedPlaylists} playlists (${res.copiedAudioFiles} audios copiados, ${res.reusedAudioFiles} reutilizados) hacia ${this.transferState.targetRoot}.`,
        true
      );
      getBridge()?.playDedupeSound?.('success');

      const curRoot = getBridge()?.getCurrentRootPath?.();
      if (curRoot && curRoot === this.transferState.targetRoot) {
        getBridge()?.refreshCurrentUsb?.();
        this.scanUsb(curRoot);
      }
    } catch (err) {
      const msg = String(err || 'Error desconocido');
      const cancelled = msg.toLowerCase().includes('cancelad');
      this.finishProgressModal({
        ok: false,
        cancelled,
        msg: cancelled ? '⏹ Transferencia cancelada por el usuario.' : `❌ Error: ${msg}`,
        level: cancelled ? 'cancel' : 'error',
      });
      getBridge()?.playDedupeSound?.(cancelled ? 'warning' : 'error');
    }
  }

  applyLanguage() {
    const mapText = [
      ['#tab-dedupe .ws-tab-label', st('tab_dedupe')],
      ['#tab-studio .ws-tab-label', st('tab_studio')],
      ['label[for="studio-usb-select"]', st('usb_target')],
      ['#studio-btn-rescan .btn-txt', st('usb_rescan')],
      ['#exp-tab-playlists', st('explorer_playlists')],
      ['#exp-tab-tracks', st('explorer_tracks')],
      ['#exp-tab-map', st('explorer_map')],
      ['.studio-pad-header strong', st('formats_heading')],
      ['.studio-standalone-row span', st('standalone_label')],
      ['#studio-dropzone', st('dropzone_text')],
      ['#studio-playlist-table th[data-sort-col="3"] .th-sort-btn', st('th_track')],
      ['#studio-playlist-table th[data-sort-col="5"] .th-sort-btn', st('th_key')],
      ['#studio-playlist-table th[data-sort-col="6"] .th-sort-btn', st('th_duration')],
      ['#studio-playlist-table th[data-sort-col="7"] .th-sort-btn', st('th_status')],
      ['#studio-playlist-table thead th:last-child', st('th_actions')],
      ['#studio-btn-add-audio .btn-txt', st('add_audio')],
      ['#studio-btn-import-pl .btn-txt', st('import_list')],
      ['#studio-btn-harmonic-sort .btn-txt', st('sort_harmonic')],
      ['#studio-btn-ai-cues .btn-txt-pre', st('ai_cues_pre')],
      ['#studio-btn-ai-cues .btn-txt-post', st('ai_cues_post')],
      ['#vfd-btn-ai-cues .btn-txt-pre', st('ai_cues_pre')],
      ['#vfd-btn-clear-cues', st('clear_cues_btn')],
      ['#vfd-btn-add-cue', st('add_cue_btn')],
      ['#studio-btn-dedupe-pl .btn-txt', st('dedupe_pl')],
      ['#studio-btn-clear-pl .btn-txt', st('clear_pl')],
      ['#studio-btn-export .btn-txt', st('export_usb')],
      ['#studio-backup-label', st('backup_label')],
      ['#studio-playlist-empty-text', st('empty_playlist')],
      ['#studio-conflict-title', st('conflict_title')],
      ['#conflict-confirm', st('conflict_confirm')],
      ['#conflict-cancel', st('cancel')],
      ['#studio-progress-title', st('progress_title')],
      ['#studio-progress-cancel', st('cancel')],
      ['#studio-progress-close', st('progress_close')],
      ['#edit-track-heading', st('edit_heading')],
      ['#edit-track-cancel', st('cancel')],
      ['#edit-track-save', st('save')],
    ];
    for (const [sel, val] of mapText) {
      const el = document.querySelector(sel);
      if (el) el.textContent = val;
    }
    const plSearch = document.getElementById('studio-search-playlists');
    if (plSearch) plSearch.placeholder = st('search_playlists_ph');
    const trSearch = document.getElementById('studio-search-usb-tracks');
    if (trSearch) trSearch.placeholder = st('search_tracks_ph');
    const titleInp = document.getElementById('studio-playlist-title');
    if (titleInp) titleInp.placeholder = st('title_ph');
    const setFilter = document.getElementById('studio-filter-setlist');
    if (setFilter) setFilter.placeholder = st('filter_setlist_ph');
    const allAiBtn = document.getElementById('studio-btn-ai-cues');
    if (allAiBtn) allAiBtn.title = st('ai_cues_all_title');
    const deckAiBtn = document.getElementById('vfd-btn-ai-cues');
    if (deckAiBtn) deckAiBtn.title = st('ai_cues_deck_title');
    this.renderUsbSummary();
    this.renderPlaylistTable();
  }
}

window.addEventListener('DOMContentLoaded', () => {
  const studio = new StudioController();
  studio.init();
  window.DeduppStudio = studio;
});
