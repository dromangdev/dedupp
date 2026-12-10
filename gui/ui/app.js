// Interfaz cliente conectada a Tauri v2 IPC con detección resiliente
const invoke = async (cmd, args = {}) => {
  if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
    return window.__TAURI__.core.invoke(cmd, args);
  }
  if (window.__TAURI__ && typeof window.__TAURI__.invoke === "function") {
    return window.__TAURI__.invoke(cmd, args);
  }
  if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
    return window.__TAURI_INTERNALS__.invoke(cmd, args);
  }
  console.error("Tauri IPC no disponible en este entorno", window);
  throw new Error("No se pudo conectar con el motor de Tauri.");
};

// Elementos del DOM
const driveSelect = document.getElementById("drive-select");
const btnRefreshDrives = document.getElementById("btn-refresh-drives");
const btnBrowseFolder = document.getElementById("btn-browse-folder");
const currentPathText = document.getElementById("current-path-text");

const criterionSelect = document.getElementById("criterion-select");
const toleranceInput = document.getElementById("tolerance-input");
const protectCuesCheckbox = document.getElementById("protect-cues");
const analyzeAcousticsCheckbox = document.getElementById("analyze-acoustics");
const btnScan = document.getElementById("btn-scan");
const scanText = document.getElementById("scan-text");
const scanIcon = document.getElementById("scan-icon");
const macSpinner = document.getElementById("mac-spinner");

// Progreso y Logs de Escaneo
const progressPanel = document.getElementById("progress-panel");
const progressTitle = document.getElementById("progress-title");
const progressFilename = document.getElementById("progress-filename");
const progressPercent = document.getElementById("progress-percent");
const progressFill = document.getElementById("progress-fill");
const progressCount = document.getElementById("progress-count");
const btnToggleLog = document.getElementById("btn-toggle-log");

const logConsoleWrap = document.getElementById("log-console-wrap");
const logConsoleBody = document.getElementById("log-console-body");
const btnClearLog = document.getElementById("btn-clear-log");

const badgeEngine = document.getElementById("badge-engine");
const badgeSerato = document.getElementById("badge-serato");
const badgeRekordbox = document.getElementById("badge-rekordbox");

const statsRow = document.getElementById("stats-row");
const statTotal = document.getElementById("stat-total-scanned");
const statGroups = document.getElementById("stat-groups-found");
const statRedundant = document.getElementById("stat-redundant-files");
const statReclaimableSpace = document.getElementById("stat-reclaimable-space");

// Elementos de capacidad de disco
const storageCard = document.getElementById("storage-card");
const storageDriveName = document.getElementById("storage-drive-name");
const storageBadgeType = document.getElementById("storage-badge-type");
const storageFreeVal = document.getElementById("storage-free-val");
const storageTotalVal = document.getElementById("storage-total-val");
const storageUsedPct = document.getElementById("storage-used-pct");
const storageBarUsed = document.getElementById("storage-bar-used");
const storageBarReclaim = document.getElementById("storage-bar-reclaim");
const storageFreedPill = document.getElementById("storage-freed-pill");
const storageFreedText = document.getElementById("storage-freed-text");
const btnRefreshStorage = document.getElementById("btn-refresh-storage");

// Elementos del Modal de Configuración y Sonido
const settingsModal = document.getElementById("settings-modal");
const btnOpenSettings = document.getElementById("btn-open-settings");
const btnCloseSettings = document.getElementById("btn-close-settings");
const btnCancelSettings = document.getElementById("btn-cancel-settings");
const btnXSettings = document.getElementById("btn-x-settings");
const settingSoundEnabled = document.getElementById("setting-sound-enabled");
const settingSoundChoice = document.getElementById("setting-sound-choice");
const settingSoundVolume = document.getElementById("setting-sound-volume");
const volumeValText = document.getElementById("volume-val-text");
const btnTestSound = document.getElementById("btn-test-sound");
const settingProtectCuesDefault = document.getElementById("setting-protect-cues-default");
const settingLanguageChoice = document.getElementById("setting-language-choice");
const settingAutoUpdateCheck = document.getElementById("setting-auto-update-check");
const settingAutoCueSuffix = document.getElementById("setting-auto-cue-suffix");
const btnResetCueSuffix = document.getElementById("btn-reset-cue-suffix");
const settingCuePreview = document.getElementById("setting-cue-preview");
const settingsTabCleaner = document.getElementById("settings-tab-cleaner");
const settingsTabStudio = document.getElementById("settings-tab-studio");
const settingsPanelCleaner = document.getElementById("settings-panel-cleaner");
const settingsPanelStudio = document.getElementById("settings-panel-studio");
const settingCurrentVersionEl = document.getElementById("setting-current-version");
const updateStatusBox = document.getElementById("update-status-box");
const updateStatusText = document.getElementById("update-status-text");
const updateProgressWrap = document.getElementById("update-progress-wrap");
const updateDownloadProgress = document.getElementById("update-download-progress");
const updateProgressText = document.getElementById("update-progress-text");
const btnCheckUpdate = document.getElementById("btn-check-update");
const btnInstallUpdate = document.getElementById("btn-install-update");
const btnOpenReleaseUrl = document.getElementById("btn-open-release-url");
const btnUpdateAvailable = document.getElementById("btn-update-available");
const btnUpdateAvailableText = document.getElementById("btn-update-available-text");
const settingsUpdateDot = document.getElementById("settings-update-dot");
const updateNotifyBanner = document.getElementById("update-notify-banner");
const updateBannerVersion = document.getElementById("update-banner-version");
const updateBannerText = document.getElementById("update-banner-text");
const btnBannerUpdateNow = document.getElementById("btn-banner-update-now");
const btnBannerDismiss = document.getElementById("btn-banner-dismiss");

// Elementos de Engine DJ
const btnEngineClean = document.getElementById("btn-engine-clean");
const engineToolbarCount = document.getElementById("engine-toolbar-count");
const engineModal = document.getElementById("engine-modal");
const btnXEngine = document.getElementById("btn-x-engine");
const btnCancelEngine = document.getElementById("btn-cancel-engine");
const btnConfirmPurgeEngine = document.getElementById("btn-confirm-purge-engine");
const btnConfirmPurgeText = document.getElementById("btn-confirm-purge-text");
const engineRunningAlert = document.getElementById("engine-running-alert");
const btnRecheckEngineRunning = document.getElementById("btn-recheck-engine-running");
const engineDbPathText = document.getElementById("engine-db-path-text");
const engineMissingCount = document.getElementById("engine-missing-count");
const engineTracksCountLabel = document.getElementById("engine-tracks-count-label");
const engineTracksTbody = document.getElementById("engine-tracks-tbody");
const enginePurgeProgress = document.getElementById("engine-purge-progress");
const enginePurgeFile = document.getElementById("engine-purge-file");
const enginePurgePct = document.getElementById("engine-purge-pct");
const enginePurgeBar = document.getElementById("engine-purge-bar");
const enginePurgeCount = document.getElementById("engine-purge-count");
const engineSyncCard = document.getElementById("engine-sync-card");
const checkSyncEngine = document.getElementById("check-sync-engine");

// Elementos de Rekordbox / Cabina Pioneer
const btnRekordboxClean = document.getElementById("btn-rekordbox-clean");
const rekordboxToolbarCount = document.getElementById("rekordbox-toolbar-count");
const rekordboxModal = document.getElementById("rekordbox-modal");
const btnXRekordbox = document.getElementById("btn-x-rekordbox");
const btnCancelRekordbox = document.getElementById("btn-cancel-rekordbox");
const btnConfirmPurgeRekordbox = document.getElementById("btn-confirm-purge-rekordbox");
const btnConfirmPurgeRekordboxText = document.getElementById("btn-confirm-purge-rekordbox-text");
const rekordboxRunningAlert = document.getElementById("rekordbox-running-alert");
const btnRecheckRekordboxRunning = document.getElementById("btn-recheck-rekordbox-running");
const rekordboxDbPathText = document.getElementById("rekordbox-db-path-text");
const rekordboxMissingCount = document.getElementById("rekordbox-missing-count");
const rekordboxTotalTracks = document.getElementById("rekordbox-total-tracks");
const rekordboxTracksCountLabel = document.getElementById("rekordbox-tracks-count-label");
const rekordboxTracksTbody = document.getElementById("rekordbox-tracks-tbody");
const rekordboxPurgeProgress = document.getElementById("rekordbox-purge-progress");
const rekordboxPurgeFile = document.getElementById("rekordbox-purge-file");
const rekordboxPurgePct = document.getElementById("rekordbox-purge-pct");
const rekordboxPurgeBar = document.getElementById("rekordbox-purge-bar");
const rekordboxPurgeCount = document.getElementById("rekordbox-purge-count");
const rekordboxSyncCard = document.getElementById("rekordbox-sync-card");
const checkSyncRekordbox = document.getElementById("check-sync-rekordbox");

let currentEngineStatus = { has_engine_dj: false, is_running: false, db_path: null };
let currentEngineMissingTracks = [];
let currentRekordboxStatus = { has_rekordbox: false, is_running: false, pdb_path: null, total_tracks: 0, missing_tracks_count: 0 };
let currentRekordboxMissingTracks = [];

let currentDiskTotalBytes = 0;
let savedSettingsSnapshot = null;

// ==========================================================================
// Sound Engine (Web Audio API + Sonido Nativo macOS)
// ==========================================================================
let audioCtx = null;

function getAudioContext() {
  if (!audioCtx) {
    const AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (AudioContextClass) {
      audioCtx = new AudioContextClass();
    }
  }
  if (audioCtx && audioCtx.state === "suspended") {
    audioCtx.resume();
  }
  return audioCtx;
}

// ==========================================================================
// Sistema de Internacionalización (delegado al motor unificado DeduppI18n)
// ==========================================================================
let currentLanguage = "es";

function getResolvedLang() {
  if (window.DeduppI18n) {
    return window.DeduppI18n.getLang();
  }
  return currentLanguage || "es";
}

function t(key, vars = {}) {
  if (window.DeduppI18n) {
    return window.DeduppI18n.t(key, vars);
  }
  return key;
}

function applyAppLanguage(langPref) {
  const pref = langPref || "auto";
  if (window.DeduppI18n) {
    currentLanguage = window.DeduppI18n.setPreference(pref, { emit: false });
  } else {
    currentLanguage = pref === "auto" ? "es" : pref;
    document.documentElement.lang = currentLanguage;
  }

  // Header & Brand (uses data-i18n* for most elements, keeping explicit selectors synced too)
  const brandH1 = document.querySelector(".brand-text h1");
  if (brandH1) brandH1.innerText = t("brand_title");
  const brandSub = document.querySelector(".brand-text .subtitle");
  if (brandSub) brandSub.innerText = t("brand_subtitle");

  // DJ Badges titles
  if (badgeEngine) badgeEngine.title = t("badge_engine_title");
  if (badgeSerato) badgeSerato.title = t("badge_serato_title");
  if (badgeRekordbox) badgeRekordbox.title = t("badge_rekordbox_title");

  // Toolbar Buttons
  if (btnEngineClean) {
    const s = btnEngineClean.querySelector("span:not(.mac-badge-count)");
    if (s) s.innerText = t("btn_engine_clean");
  }
  if (btnRekordboxClean) {
    const s = btnRekordboxClean.querySelector("span:not(.mac-badge-count)");
    if (s) s.innerText = t("btn_rekordbox_clean");
  }
  if (btnOpenSettings) {
    const s = btnOpenSettings.querySelector("span");
    if (s) s.innerText = t("btn_settings");
  }

  // Source Section
  const driveLabel = document.querySelector("label[for='drive-select']");
  if (driveLabel) driveLabel.innerText = t("source_label");
  if (btnRefreshDrives) btnRefreshDrives.title = t("btn_refresh_drives_title");
  if (btnBrowseFolder) {
    const s = btnBrowseFolder.querySelector("span");
    if (s) s.innerText = t("btn_browse_folder");
  }
  const pathLabelEl = document.querySelector(".path-label");
  if (pathLabelEl) pathLabelEl.innerText = t("path_label");
  if (btnRefreshStorage) btnRefreshStorage.innerText = t("storage_refresh");

  // Parameters
  const tolLabel = document.querySelector("label[for='tolerance-input']");
  if (tolLabel) tolLabel.innerText = t("tolerance_label");
  const tolHint = document.querySelector(".tolerance-hint");
  if (tolHint) tolHint.innerText = t("tolerance_hint");
  const smartLabel = document.querySelector(".smart-policy-group label");
  if (smartLabel) smartLabel.innerText = t("smart_policy_label");
  const policyPill = document.querySelector(".policy-pill");
  if (policyPill) policyPill.innerHTML = t("smart_policy_pill");
  if (scanText) scanText.innerText = t("btn_scan");
  const cuesLabel = document.querySelector("label[for='protect-cues'] span:last-child");
  if (cuesLabel) cuesLabel.innerHTML = t("protect_cues_label");
  const versionsTip = document.querySelector(".options-row .info-tip");
  if (versionsTip) versionsTip.innerText = t("versions_hint");

  // Progress Panel
  if (btnToggleLog) btnToggleLog.innerText = isLogVisible ? t("progress_log_hide") : t("progress_log_toggle");
  const logTitleEl = document.querySelector(".log-console-title");
  if (logTitleEl) {
    const existingCount = document.getElementById("log-count-pill")?.textContent || "0";
    logTitleEl.innerHTML = `<span class="activity-pulse-dot" aria-hidden="true"></span><span>${t("log_title")}</span><span id="log-count-pill" class="activity-count-pill">${existingCount}</span>`;
  }
  if (btnClearLog) btnClearLog.innerText = t("log_clear");
  if (progressCount && (!progressPanel || progressPanel.style.display === "none")) {
    progressCount.innerText = t("progress_processed_init");
  }

  // Stats
  const statLabels = document.querySelectorAll(".stat-card .stat-label");
  if (statLabels && statLabels.length >= 4) {
    statLabels[0].innerText = t("stat_scanned");
    statLabels[1].innerText = t("stat_groups");
    statLabels[2].innerText = t("stat_redundant");
    statLabels[3].innerText = t("stat_reclaimable");
  }

  // Results
  const resH2 = document.querySelector(".results-header h2");
  if (resH2) resH2.innerText = t("results_title");
  if (btnExportCsv) {
    const s = btnExportCsv.querySelector("span");
    if (s) s.innerText = t("btn_export_csv");
  }
  if (btnApplyQuarantine) {
    const s = btnApplyQuarantine.querySelector("span");
    if (s) s.innerText = t("btn_move_duplicates");
  }
  if (emptyState && (!currentDecisions || currentDecisions.length === 0)) {
    const h3 = emptyState.querySelector("h3");
    if (h3) h3.innerText = t("empty_title");
    const p = emptyState.querySelector("p");
    if (p) p.innerHTML = t("empty_desc");
  }

  // Duplicates Modal
  const mTitle = document.getElementById("modal-title");
  if (mTitle) mTitle.innerText = t("modal_dup_title");
  const optTrashTitle = document.querySelector("#opt-trash .mode-text strong");
  if (optTrashTitle) optTrashTitle.innerText = t("opt_trash_title");
  const optTrashDesc = document.querySelector("#opt-trash .mode-text p");
  if (optTrashDesc) optTrashDesc.innerText = t("opt_trash_desc");
  const optQuarTitle = document.querySelector("#opt-quarantine .mode-text strong");
  if (optQuarTitle) optQuarTitle.innerText = t("opt_quarantine_title");
  const optQuarDesc = document.querySelector("#opt-quarantine .mode-text p");
  if (optQuarDesc) optQuarDesc.innerHTML = t("opt_quarantine_desc");

  const syncEngTitle = document.querySelector("#engine-sync-card .engine-sync-desc strong");
  if (syncEngTitle) syncEngTitle.innerText = t("sync_engine_title");
  const syncEngDesc = document.querySelector("#engine-sync-card .engine-sync-desc p");
  if (syncEngDesc) syncEngDesc.innerHTML = t("sync_engine_desc");

  const syncRkbTitle = document.querySelector("#rekordbox-sync-card .rekordbox-sync-desc strong");
  if (syncRkbTitle) syncRkbTitle.innerText = t("sync_rekordbox_title");
  const syncRkbDesc = document.querySelector("#rekordbox-sync-card .rekordbox-sync-desc p");
  if (syncRkbDesc) syncRkbDesc.innerHTML = t("sync_rekordbox_desc");

  if (modalBtnOpenTrash) modalBtnOpenTrash.innerText = t("btn_open_trash_finder");
  if (modalBtnCancel) modalBtnCancel.innerText = t("btn_cancel");
  if (modalBtnConfirm) modalBtnConfirm.innerText = t("btn_confirm_move");

  // Engine DJ Modal
  const engH3 = document.querySelector(".engine-dialog .engine-modal-titles h3");
  if (engH3) engH3.innerText = t("engine_modal_title");
  const engSub = document.querySelector(".engine-dialog .engine-modal-subtitle");
  if (engSub) engSub.innerText = t("engine_modal_subtitle");
  const engAlertStrong = document.querySelector("#engine-running-alert strong");
  if (engAlertStrong) engAlertStrong.innerText = t("engine_alert_title");
  const engAlertP = document.querySelector("#engine-running-alert p");
  if (engAlertP) engAlertP.innerHTML = t("engine_alert_desc");
  if (btnRecheckEngineRunning) btnRecheckEngineRunning.innerText = t("btn_recheck");
  const engDbLabel = document.querySelector(".engine-dialog .engine-stat-label");
  if (engDbLabel) engDbLabel.innerText = t("db_sqlite_label");
  const engRedDesc = document.querySelector(".engine-stat-pill.engine-stat-red .stat-desc");
  if (engRedDesc) engRedDesc.innerText = t("engine_red_tracks");
  const engBkpNum = document.querySelector(".engine-stat-pill.engine-stat-info .stat-number");
  if (engBkpNum) engBkpNum.innerText = t("backup_label");
  const engBkpDesc = document.querySelector(".engine-stat-pill.engine-stat-info .stat-desc");
  if (engBkpDesc) engBkpDesc.innerHTML = t("backup_desc");
  const engTracksH4 = document.querySelector(".engine-tracks-header h4");
  if (engTracksH4) engTracksH4.innerText = t("orphan_tracks_engine_title");
  const engThs = document.querySelectorAll(".engine-table thead th");
  if (engThs && engThs.length >= 3) {
    engThs[0].innerText = t("th_title_file");
    engThs[1].innerText = t("th_artist");
    engThs[2].innerText = t("th_playlists");
  }
  const engSafety = document.querySelector(".engine-safety-note");
  if (engSafety) engSafety.innerHTML = t("engine_safety_note");
  if (btnCancelEngine) btnCancelEngine.innerText = t("btn_close");
  if (btnConfirmPurgeText) btnConfirmPurgeText.innerText = t("btn_clean_collection");

  // Rekordbox Modal
  const rkbH3 = document.querySelector(".rekordbox-dialog .engine-modal-titles h3");
  if (rkbH3) rkbH3.innerText = t("rekordbox_modal_title");
  const rkbSub = document.querySelector(".rekordbox-dialog .engine-modal-subtitle");
  if (rkbSub) rkbSub.innerText = t("rekordbox_modal_subtitle");
  const rkbAlertStrong = document.querySelector("#rekordbox-running-alert strong");
  if (rkbAlertStrong) rkbAlertStrong.innerText = t("rekordbox_alert_title");
  const rkbAlertP = document.querySelector("#rekordbox-running-alert p");
  if (rkbAlertP) rkbAlertP.innerHTML = t("rekordbox_alert_desc");
  if (btnRecheckRekordboxRunning) btnRecheckRekordboxRunning.innerText = t("btn_recheck");
  const rkbDbLabel = document.querySelector(".rekordbox-dialog .engine-stat-label");
  if (rkbDbLabel) rkbDbLabel.innerText = t("rekordbox_db_label");
  const rkbRedDesc = document.querySelector(".rekordbox-dialog .engine-stat-pill.engine-stat-red .stat-desc");
  if (rkbRedDesc) rkbRedDesc.innerText = t("rekordbox_orphan_tracks");
  const rkbTotDesc = document.querySelector("#rekordbox-total-tracks + .stat-desc");
  if (rkbTotDesc) rkbTotDesc.innerHTML = t("rekordbox_total_tracks_desc");
  const rkbTracksH4 = document.querySelector(".rekordbox-dialog .engine-tracks-header h4");
  if (rkbTracksH4) rkbTracksH4.innerText = t("orphan_tracks_rekordbox_title");
  const rkbThs = document.querySelectorAll(".rekordbox-dialog table thead th");
  if (rkbThs && rkbThs.length >= 3) {
    rkbThs[0].innerText = t("th_title_file");
    rkbThs[1].innerText = t("th_artist");
    rkbThs[2].innerText = t("th_rekordbox_playlists");
  }
  const rkbSafety = document.querySelector(".rekordbox-dialog .engine-safety-note");
  if (rkbSafety) rkbSafety.innerHTML = t("rekordbox_safety_note");
  if (btnCancelRekordbox) btnCancelRekordbox.innerText = t("btn_close");
  if (btnConfirmPurgeRekordboxText) btnConfirmPurgeRekordboxText.innerText = t("btn_clean_collection");

  // Settings Modal
  const setH3 = document.querySelector(".settings-dialog h3");
  if (setH3) setH3.innerText = t("settings_title");
  const setSecs = document.querySelectorAll(".settings-section h4");
  if (setSecs && setSecs.length >= 3) {
    setSecs[0].innerText = t("settings_audio_header");
    setSecs[1].innerText = t("settings_dj_header");
    setSecs[2].innerText = t("settings_lang_header");
    if (setSecs[3]) setSecs[3].innerText = t("settings_update_header");
    if (setSecs[4]) setSecs[4].innerText = t("settings_studio_cues_header");
  }
  if (settingsTabCleaner) settingsTabCleaner.innerText = t("settings_tab_cleaner");
  if (settingsTabStudio) settingsTabStudio.innerText = t("settings_tab_studio");
  const suffixLbl = document.querySelector("label[for='setting-auto-cue-suffix']");
  if (suffixLbl) suffixLbl.innerText = t("setting_auto_cue_suffix_label");
  if (settingAutoCueSuffix) settingAutoCueSuffix.placeholder = t("setting_auto_cue_suffix_ph");
  if (btnResetCueSuffix) btnResetCueSuffix.innerText = t("btn_reset_cue_suffix");
  const cueLegend = document.querySelector("#settings-panel-studio .setting-legend");
  if (cueLegend) cueLegend.innerHTML = t("setting_auto_cue_legend");
  const fAll = document.querySelector("#results-filter-bar [data-filter='all'] span:first-child");
  if (fAll) fAll.innerText = t("filter_all");
  const fQual = document.querySelector("#results-filter-bar [data-filter='quality'] span:first-child");
  if (fQual) fQual.innerText = t("filter_quality");
  const fRec = document.querySelector("#results-filter-bar [data-filter='recent'] span:first-child");
  if (fRec) fRec.innerText = t("filter_recent");
  const fCues = document.querySelector("#results-filter-bar [data-filter='cues'] span:first-child");
  if (fCues) fCues.innerText = t("filter_cues");
  const curVerLbl = document.getElementById("setting-current-version-label");
  if (curVerLbl) curVerLbl.innerText = t("setting_current_version_label");
  const autoUpdLbl = document.querySelector("label[for='setting-auto-update-check'] .setting-label");
  if (autoUpdLbl) autoUpdLbl.innerText = t("setting_auto_update_label");
  if (btnCheckUpdate) btnCheckUpdate.innerText = t("btn_check_update");
  if (btnOpenReleaseUrl) btnOpenReleaseUrl.innerText = t("btn_open_release_notes");
  const sndPlayLbl = document.querySelector("label[for='setting-sound-enabled'] .setting-label");
  if (sndPlayLbl) sndPlayLbl.innerText = t("setting_sound_play");
  const sndChoiceLbl = document.querySelector("label[for='setting-sound-choice']");
  if (sndChoiceLbl) sndChoiceLbl.innerText = t("setting_sound_clean_label");

  const optTrashEl = document.querySelector("#setting-sound-choice option[value='trash']");
  if (optTrashEl) optTrashEl.innerText = t("sound_trash");
  const optScratchEl = document.querySelector("#setting-sound-choice option[value='scratch']");
  if (optScratchEl) optScratchEl.innerText = t("sound_scratch");
  const optAirhornEl = document.querySelector("#setting-sound-choice option[value='airhorn']");
  if (optAirhornEl) optAirhornEl.innerText = t("sound_airhorn");
  const optMarimbaEl = document.querySelector("#setting-sound-choice option[value='marimba']");
  if (optMarimbaEl) optMarimbaEl.innerText = t("sound_marimba");
  const optPopEl = document.querySelector("#setting-sound-choice option[value='pop']");
  if (optPopEl) optPopEl.innerText = t("sound_pop");

  if (btnTestSound) btnTestSound.innerText = t("btn_test_sound");
  const volLbl = document.querySelector("label[for='setting-sound-volume']");
  if (volLbl) volLbl.innerText = t("setting_volume_label");
  const protCueLbl = document.querySelector("label[for='setting-protect-cues-default'] .setting-label");
  if (protCueLbl) protCueLbl.innerText = t("setting_protect_cues_label");
  const langChoiceLbl = document.querySelector("label[for='setting-language-choice']");
  if (langChoiceLbl) langChoiceLbl.innerText = t("setting_lang_label");

  if (btnCancelSettings) btnCancelSettings.innerText = t("btn_cancel");
  if (btnCloseSettings) btnCloseSettings.innerText = t("btn_save_changes");

  if (settingLanguageChoice) settingLanguageChoice.value = pref;
  if (statusMsg && (!progressPanel || progressPanel.style.display === "none") && (!currentDecisions || currentDecisions.length === 0)) {
    statusMsg.innerText = t("status_ready");
  }

  if (currentDecisions && currentDecisions.length > 0) {
    renderDecisions(currentDecisions);
  }
  if (typeof renderUpdateCheckUi === "function" && typeof latestUpdateInfo !== "undefined" && latestUpdateInfo) {
    renderUpdateCheckUi(latestUpdateInfo, false);
  }
  if (typeof dedupeComparator !== "undefined" && dedupeComparator.refreshLanguage) {
    dedupeComparator.refreshLanguage();
  }
  window.dispatchEvent(new CustomEvent("dedupp-lang-changed", { detail: { lang: currentLanguage, preference: pref } }));
}

let soundSettings = {
  enabled: true,
  sound: "trash",
  volume: 0.85,
  protectCuesDefault: true,
  language: "auto",
  autoUpdateCheck: true,
  autoCueSuffix: "IA",
};

const AUTO_CUE_PREVIEW_DEFS = [
  { code: "A", color: "#e8590c" },
  { code: "B", color: "#0b7285" },
  { code: "C", color: "#2b8a3e" },
  { code: "D", color: "#d97706" },
  { code: "E", color: "#c92a2a" },
  { code: "F", color: "#6741d9" },
  { code: "G", color: "#0c8599" },
  { code: "H", color: "#e64980" },
];

function renderCueSuffixPreview(rawSuffix) {
  if (!settingCuePreview) return;
  const trimmed = String(rawSuffix ?? "").trim();
  settingCuePreview.innerHTML = AUTO_CUE_PREVIEW_DEFS.map((item, idx) => {
    const label = trimmed ? `${item.code} ${trimmed}` : item.code;
    return `<span class="cue-preview-chip" style="background: ${item.color};" title="Pad ${idx + 1}">${escapeHtml(label)}</span>`;
  }).join("");
}

function switchSettingsTab(tabName) {
  const isStudio = tabName === "studio";
  if (settingsTabCleaner) {
    settingsTabCleaner.classList.toggle("is-active", !isStudio);
    settingsTabCleaner.setAttribute("aria-selected", String(!isStudio));
  }
  if (settingsTabStudio) {
    settingsTabStudio.classList.toggle("is-active", isStudio);
    settingsTabStudio.setAttribute("aria-selected", String(isStudio));
  }
  if (settingsPanelCleaner) settingsPanelCleaner.hidden = isStudio;
  if (settingsPanelStudio) settingsPanelStudio.hidden = !isStudio;
}

function applySettingsToForm(settings) {
  if (settingSoundEnabled) settingSoundEnabled.checked = settings.enabled;
  if (settingSoundChoice) settingSoundChoice.value = settings.sound;
  if (settingSoundVolume) {
    settingSoundVolume.value = Math.round(settings.volume * 100);
    if (volumeValText) volumeValText.innerText = `${Math.round(settings.volume * 100)}%`;
  }
  if (settingProtectCuesDefault) settingProtectCuesDefault.checked = settings.protectCuesDefault;
  if (settingLanguageChoice) settingLanguageChoice.value = settings.language || "auto";
  if (settingAutoUpdateCheck) settingAutoUpdateCheck.checked = settings.autoUpdateCheck !== false;
  const suffixVal = settings.autoCueSuffix !== undefined ? settings.autoCueSuffix : "IA";
  if (settingAutoCueSuffix) settingAutoCueSuffix.value = suffixVal;
  renderCueSuffixPreview(suffixVal);
}

function loadSettingsFromStorage() {
  try {
    const saved = localStorage.getItem("dedupp_settings") || localStorage.getItem("dj_dedupe_settings");
    if (saved) {
      const parsed = JSON.parse(saved);
      soundSettings = { ...soundSettings, ...parsed };
    }
  } catch (e) {
    console.warn("Could not load settings:", e);
  }
  applySettingsToForm(soundSettings);
  if (protectCuesCheckbox) protectCuesCheckbox.checked = soundSettings.protectCuesDefault;
  applyAppLanguage(soundSettings.language || "auto");
}

function saveSettingsToStorage() {
  try {
    localStorage.setItem("dedupp_settings", JSON.stringify(soundSettings));
  } catch (e) {
    console.warn("No se pudieron guardar ajustes:", e);
  }
}

async function playDedupeSound(overrideSound = null, overrideVolume = null) {
  if (!soundSettings.enabled && !overrideSound) return;

  const soundType = overrideSound || soundSettings.sound;
  const vol = overrideVolume !== null ? overrideVolume : soundSettings.volume;

  // 1. Si es la papelera clásica, invocar sonido nativo de macOS Finder
  if (soundType === "trash") {
    try {
      await invoke("play_system_sound", { soundName: "trash" });
      return;
    } catch (e) {
      // Continuar a síntesis Web Audio si no es macOS
    }
  }

  const ctx = getAudioContext();
  if (!ctx) return;

  const masterGain = ctx.createGain();
  masterGain.gain.setValueAtTime(vol, ctx.currentTime);
  masterGain.connect(ctx.destination);

  const t = ctx.currentTime;

  if (soundType === "scratch") {
    // DJ Vinyl Scratch / Spinback
    const osc = ctx.createOscillator();
    const filter = ctx.createBiquadFilter();
    const gain = ctx.createGain();

    osc.type = "sawtooth";
    filter.type = "bandpass";
    filter.Q.value = 4.5;

    osc.frequency.setValueAtTime(450, t);
    osc.frequency.exponentialRampToValueAtTime(1600, t + 0.08);
    osc.frequency.exponentialRampToValueAtTime(150, t + 0.28);
    osc.frequency.linearRampToValueAtTime(30, t + 0.45);

    filter.frequency.setValueAtTime(700, t);
    filter.frequency.exponentialRampToValueAtTime(2800, t + 0.08);
    filter.frequency.exponentialRampToValueAtTime(250, t + 0.45);

    gain.gain.setValueAtTime(0, t);
    gain.gain.linearRampToValueAtTime(0.85, t + 0.03);
    gain.gain.setValueAtTime(0.7, t + 0.25);
    gain.gain.exponentialRampToValueAtTime(0.001, t + 0.45);

    osc.connect(filter);
    filter.connect(gain);
    gain.connect(masterGain);

    osc.start(t);
    osc.stop(t + 0.46);
  } else if (soundType === "airhorn") {
    // DJ Airhorn (bocina club reggae/dancehall con patrón rítmico ta-ta-taaa)
    const freqs = [466.16, 587.33, 700.0];
    const pulses = [0, 0.12, 0.26];

    pulses.forEach((delay, idx) => {
      const pStart = t + delay;
      const pDur = idx === 2 ? 0.45 : 0.08;

      freqs.forEach(freq => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(freq, pStart);

        gain.gain.setValueAtTime(0.22, pStart);
        gain.gain.exponentialRampToValueAtTime(0.001, pStart + pDur);

        osc.connect(gain);
        gain.connect(masterGain);

        osc.start(pStart);
        osc.stop(pStart + pDur);
      });
    });
  } else if (soundType === "marimba") {
    // Acorde Marimba Major 7th arpegiado (C5, E5, G5, B5)
    const notes = [523.25, 659.25, 783.99, 987.77];
    notes.forEach((freq, idx) => {
      const nStart = t + idx * 0.07;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, nStart);

      gain.gain.setValueAtTime(0.35, nStart);
      gain.gain.exponentialRampToValueAtTime(0.001, nStart + 0.4);

      osc.connect(gain);
      gain.connect(masterGain);

      osc.start(nStart);
      osc.stop(nStart + 0.42);
    });
  } else if (soundType === "pop") {
    // Arcade Pop
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();

    osc.type = "sine";
    osc.frequency.setValueAtTime(950, t);
    osc.frequency.exponentialRampToValueAtTime(140, t + 0.12);

    gain.gain.setValueAtTime(0.65, t);
    gain.gain.exponentialRampToValueAtTime(0.001, t + 0.12);

    osc.connect(gain);
    gain.connect(masterGain);

    osc.start(t);
    osc.stop(t + 0.13);
  } else {
    // Fallback Papelera papel arrugado
    const bufferSize = Math.floor(ctx.sampleRate * 0.35);
    const buffer = ctx.createBuffer(1, bufferSize, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i++) {
      data[i] = Math.random() * 2 - 1;
    }

    const noise = ctx.createBufferSource();
    noise.buffer = buffer;

    const filter = ctx.createBiquadFilter();
    filter.type = "bandpass";
    filter.frequency.setValueAtTime(1200, t);
    filter.frequency.exponentialRampToValueAtTime(200, t + 0.3);
    filter.Q.value = 3.0;

    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0.7, t);
    gain.gain.exponentialRampToValueAtTime(0.001, t + 0.32);

    noise.connect(filter);
    filter.connect(gain);
    gain.connect(masterGain);

    noise.start(t);
    noise.stop(t + 0.35);
  }
}

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  const val = bytes / Math.pow(k, i);
  return `${val.toFixed(i >= 3 ? 2 : 1)} ${sizes[i]}`;
}

async function updateStorageWidget(path) {
  if (!path) {
    if (storageCard) storageCard.style.display = "none";
    return;
  }
  try {
    const space = await invoke("get_disk_usage", { path });
    if (!space) return;

    currentDiskTotalBytes = space.total_bytes || 0;
    if (storageCard) storageCard.style.display = "flex";
    if (storageDriveName) {
      const parts = path.split("/").filter(Boolean);
      storageDriveName.innerText = parts[parts.length - 1] || path;
    }
    if (storageBadgeType) {
      storageBadgeType.innerText = path.startsWith("/Volumes/") || path.startsWith("/media/") || path.startsWith("/run/media/")
        ? t("storage_badge_usb")
        : t("storage_badge_disk");
    }
    if (storageFreeVal) storageFreeVal.innerHTML = t("storage_free_html", { free: escapeHtml(space.free_formatted) });
    if (storageTotalVal) storageTotalVal.innerText = space.total_formatted;
    if (storageUsedPct) storageUsedPct.innerText = t("storage_used_pct", { pct: Math.round(space.used_percentage) });
    if (storageBarUsed) storageBarUsed.style.width = `${Math.min(100, Math.round(space.used_percentage))}%`;

    updateReclaimableMetrics();
  } catch (err) {
    console.warn("No se pudo obtener información de almacenamiento:", err);
  }
}

function updateReclaimableMetrics() {
  if (!currentDecisions || currentDecisions.length === 0) {
    if (storageBarReclaim) storageBarReclaim.style.width = "0%";
    if (storageFreedPill) storageFreedPill.style.display = "none";
    if (statReclaimableSpace) statReclaimableSpace.innerText = "0 MB";
    return;
  }

  const totalReclaimable = currentDecisions.reduce((acc, d) => {
    return acc + d.discard.reduce((s, disc) => s + (disc.track.file_size_bytes || 0), 0);
  }, 0);

  const formatted = formatBytes(totalReclaimable);
  if (statReclaimableSpace) {
    statReclaimableSpace.innerText = formatted;
  }

  if (storageFreedPill && storageFreedText) {
    storageFreedText.innerText = t("storage_reclaimable_text", { size: formatted });
    storageFreedPill.style.display = totalReclaimable > 0 ? "inline-flex" : "none";
  }

  if (currentDiskTotalBytes > 0 && storageBarReclaim) {
    const reclaimPct = Math.min(100, (totalReclaimable / currentDiskTotalBytes) * 100);
    storageBarReclaim.style.width = `${reclaimPct.toFixed(1)}%`;
  }
}

const actionsRight = document.getElementById("actions-right");
const btnExportCsv = document.getElementById("btn-export-csv");
const btnApplyQuarantine = document.getElementById("btn-apply-quarantine");

const emptyState = document.getElementById("empty-state");
const resultsList = document.getElementById("results-list");
const resultsFilterBar = document.getElementById("results-filter-bar");
const filterCountAll = document.getElementById("filter-count-all");
const filterCountQuality = document.getElementById("filter-count-quality");
const filterCountRecent = document.getElementById("filter-count-recent");
const filterPillCues = document.getElementById("filter-pill-cues");
const filterCountCues = document.getElementById("filter-count-cues");
const statusMsg = document.getElementById("status-msg");

// Modal interactivo
const customModal = document.getElementById("custom-modal");
const modalIcon = document.getElementById("modal-icon");
const modalTitle = document.getElementById("modal-title");
const modalText = document.getElementById("modal-text");
const modalModeOptions = document.getElementById("modal-mode-options");
const optTrash = document.getElementById("opt-trash");
const optQuarantine = document.getElementById("opt-quarantine");
const radioTrash = document.getElementById("radio-trash");
const radioQuarantine = document.getElementById("radio-quarantine");

const modalActionProgress = document.getElementById("modal-action-progress");
const modalActionFile = document.getElementById("modal-action-file");
const modalActionPct = document.getElementById("modal-action-pct");
const modalActionBar = document.getElementById("modal-action-bar");
const modalActionCount = document.getElementById("modal-action-count");

const modalInfoBox = document.getElementById("modal-info-box");
const modalDetail1 = document.getElementById("modal-detail-1");
const modalDetail2 = document.getElementById("modal-detail-2");
let modalBtnCancel = document.getElementById("modal-btn-cancel");
let modalBtnConfirm = document.getElementById("modal-btn-confirm");
const modalBtnOpenTrash = document.getElementById("modal-btn-open-trash");

let currentDuplicateGroups = [];
let currentDecisions = [];
let activeDecisionFilter = "all";
let currentRootPath = "";
let isLogVisible = true;

// Función para abrir la papelera nativa con feedback visual
async function triggerOpenTrash(btnElement = null) {
  if (btnElement) {
    btnElement.disabled = true;
    btnElement.innerText = t("trash_opening");
  }
  appendLog(t("trash_open_req_log"), true);

  try {
    await invoke("open_system_trash");
    appendLog(t("trash_open_ok_log"), true);
    if (btnElement) {
      btnElement.innerText = t("trash_opened");
    }
  } catch (err) {
    console.error("Error opening trash:", err);
    appendLog(t("trash_open_err_log", { err }), true);
    if (btnElement) {
      btnElement.innerText = t("trash_open_error");
    }
  } finally {
    if (btnElement) {
      setTimeout(() => {
        btnElement.disabled = false;
        btnElement.innerText = t("btn_open_trash_finder");
      }, 2500);
    }
  }
}

// Delegación global de clics para cualquier botón de abrir papelera
document.addEventListener("click", (e) => {
  const target = e.target.closest("#btn-open-trash-link, #modal-btn-open-trash");
  if (target) {
    e.preventDefault();
    e.stopPropagation();
    triggerOpenTrash(target);
  }
});

// Configuración de los radios de selección de modo (Papelera vs Cuarentena)
optTrash.addEventListener("click", () => {
  radioTrash.checked = true;
  optTrash.classList.add("selected");
  optQuarantine.classList.remove("selected");
});

optQuarantine.addEventListener("click", () => {
  radioQuarantine.checked = true;
  optQuarantine.classList.add("selected");
  optTrash.classList.remove("selected");
});

// Mostrar modal de notificación informativo
function showNoticeModal({ title, icon, text, detail1, detail2, showOpenTrash = false }) {
  modalIcon.innerText = icon || "✅";
  modalTitle.innerText = title;
  modalText.innerHTML = text;
  modalModeOptions.style.display = "none";
  modalActionProgress.style.display = "none";
  modalInfoBox.style.display = (detail1 || detail2) ? "block" : "none";
  modalDetail1.innerHTML = detail1 || "";
  modalDetail2.innerHTML = detail2 || "";

  if (modalBtnOpenTrash) {
    modalBtnOpenTrash.style.display = showOpenTrash ? "inline-flex" : "none";
  }

  const newConfirm = modalBtnConfirm.cloneNode(true);
  newConfirm.disabled = false;
  newConfirm.innerText = t("modal_ok");
  newConfirm.className = "btn btn-primary";
  modalBtnCancel.style.display = "none";

  modalBtnConfirm.parentNode.replaceChild(newConfirm, modalBtnConfirm);
  modalBtnConfirm = newConfirm;

  modalBtnConfirm.addEventListener("click", () => {
    customModal.style.display = "none";
    if (modalBtnOpenTrash) modalBtnOpenTrash.style.display = "none";
  });

  customModal.style.display = "flex";
}

// Añadir entrada a la terminal de logs en tiempo real
function appendLog(message, isHighlight = false) {
  if (!message || !logConsoleBody) return;
  const timeStr = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const isError = String(message).includes("❌") || String(message).toLowerCase().includes("error");
  const entry = document.createElement("div");
  entry.className = `log-entry${isHighlight ? " is-highlight" : ""}${isError ? " is-error" : ""}`;
  entry.innerHTML = `<span class="activity-dot" aria-hidden="true"></span><span class="log-time">${timeStr}</span><span class="log-msg ${isHighlight ? "log-highlight" : ""}">${escapeHtml(message)}</span>`;
  logConsoleBody.appendChild(entry);
  logConsoleBody.scrollTop = logConsoleBody.scrollHeight;
  const pill = document.getElementById("log-count-pill");
  if (pill) pill.textContent = String(logConsoleBody.children.length);
}

// Actualizar barra de progreso con el evento emitido por Rust
function handleScanProgress(payload) {
  if (!payload) return;

  const current = payload.current || 0;
  const total = payload.total || 0;
  const percent = Math.min(100, Math.round(payload.percentage || 0));

  progressFill.style.width = `${percent}%`;
  progressPercent.innerText = `${percent}%`;

  if (payload.current_file) {
    progressFilename.innerText = payload.current_file;
  }

  if (total > 0) {
    progressCount.innerText = t("progress_analyzed_count", {
      cur: current.toLocaleString(),
      tot: total.toLocaleString(),
    });
  } else {
    progressCount.innerText = t("progress_searching_audio");
  }

  if (payload.log_message) {
    appendLog(payload.log_message, true);
  }
}

// Actualizar barra de progreso de eliminación / cuarentena
function handleActionProgress(payload) {
  if (!payload) return;

  const current = payload.current || 0;
  const total = payload.total || 0;
  const percent = Math.min(100, Math.round(payload.percentage || 0));

  modalActionBar.style.width = `${percent}%`;
  modalActionPct.innerText = `${percent}%`;

  const modeLabel = payload.mode === "Trash" ? t("dup_mode_trash_short") : t("dup_mode_quarantine_short");
  modalActionFile.innerText = t("dup_moving_to", { mode: modeLabel, file: payload.current_file });
  modalActionCount.innerText = t("progress_processed_count", {
    cur: current.toLocaleString(),
    tot: total.toLocaleString(),
  });

  if (current % 10 === 0 || current === total) {
    appendLog(`[${modeLabel}] (${current}/${total}): ${payload.current_file}`);
  }
}

// Alternar visibilidad del registro de actividad
btnToggleLog.addEventListener("click", () => {
  isLogVisible = !isLogVisible;
  logConsoleWrap.style.display = isLogVisible ? "flex" : "none";
  btnToggleLog.innerText = isLogVisible ? t("progress_log_hide") : t("progress_log_toggle");
});

// Limpiar registro de actividad
btnClearLog.addEventListener("click", () => {
  logConsoleBody.innerHTML = "";
  const pill = document.getElementById("log-count-pill");
  if (pill) pill.textContent = "0";
});

// Carga y detecta automáticamente las unidades USB y discos
async function loadDrives(preselectPath = null) {
  statusMsg.innerText = t("drives_scanning_status");
  try {
    const drives = await invoke("list_available_drives", { lang: getResolvedLang() });
    driveSelect.innerHTML = "";

    if (!drives || drives.length === 0) {
      const opt = document.createElement("option");
      opt.value = "";
      opt.innerText = t("drives_none");
      driveSelect.appendChild(opt);
      return;
    }

    let defaultVal = preselectPath;
    let foundFirstUsb = false;

    drives.forEach(d => {
      const opt = document.createElement("option");
      opt.value = d.path;
      opt.innerText = d.label;
      driveSelect.appendChild(opt);

      // Priorizar seleccionar automáticamente la primera unidad USB detectada
      if (!defaultVal && d.is_usb && !foundFirstUsb) {
        defaultVal = d.path;
        foundFirstUsb = true;
      }
    });

    if (!defaultVal && drives.length > 0) {
      defaultVal = drives[0].path;
    }

    if (defaultVal) {
      driveSelect.value = defaultVal;
      currentRootPath = defaultVal;
      currentPathText.innerText = defaultVal;
      updateStorageWidget(defaultVal);
      checkEngineDjStatus(defaultVal);
      checkRekordboxStatus(defaultVal);
      window.dispatchEvent(new CustomEvent("dedupp-root-changed", { detail: { path: defaultVal } }));
    }

    appendLog(t("drives_log", { list: drives.map(d => d.label).join(", ") }));
    statusMsg.innerText = t("drives_ready_status", { n: drives.length });
  } catch (err) {
    console.error("Error loading drives:", err);
    statusMsg.innerText = t("drives_error_status", { err });
  }
}

// Al cambiar la opción en el select
driveSelect.addEventListener("change", () => {
  currentRootPath = driveSelect.value;
  currentPathText.innerText = currentRootPath;
  updateStorageWidget(currentRootPath);
  checkEngineDjStatus(currentRootPath);
  checkRekordboxStatus(currentRootPath);
  window.dispatchEvent(new CustomEvent("dedupp-root-changed", { detail: { path: currentRootPath } }));
});

// Botón refrescar unidades USB
btnRefreshDrives.addEventListener("click", () => {
  loadDrives(currentRootPath);
});

// Botón refrescar espacio en la unidad
if (btnRefreshStorage) {
  btnRefreshStorage.addEventListener("click", () => {
    updateStorageWidget(currentRootPath);
  });
}

// Botón examinar subcarpeta limitado a la unidad seleccionada
btnBrowseFolder.addEventListener("click", async () => {
  const baseDrive = driveSelect.value;
  if (!baseDrive) {
    showNoticeModal({
      title: t("modal_select_drive_title"),
      icon: "ℹ️",
      text: t("modal_select_drive_browse"),
    });
    return;
  }

  try {
    statusMsg.innerText = t("status_opening_browser", { drive: baseDrive });
    const selected = await invoke("browse_folder", { basePath: baseDrive });
    if (selected) {
      currentRootPath = selected;
      currentPathText.innerText = selected;
      statusMsg.innerText = t("status_subfolder", { path: selected });
      appendLog(t("log_subfolder_selected", { path: selected }), true);
      updateStorageWidget(selected);
      checkEngineDjStatus(selected);
      checkRekordboxStatus(selected);
      window.dispatchEvent(new CustomEvent("dedupp-root-changed", { detail: { path: selected } }));
    } else {
      statusMsg.innerText = t("status_cancelled");
    }
  } catch (err) {
    showNoticeModal({
      title: t("modal_browse_warn"),
      icon: "⚠️",
      text: escapeHtml(String(err)),
    });
    statusMsg.innerText = t("status_error", { err });
  }
});

// Actualiza los badges de detección DJ
function updateDjBadges(libs) {
  if (libs.has_engine_dj) badgeEngine.classList.add("active");
  else badgeEngine.classList.remove("active");

  if (libs.has_serato) badgeSerato.classList.add("active");
  else badgeSerato.classList.remove("active");

  if (libs.has_rekordbox) badgeRekordbox.classList.add("active");
  else badgeRekordbox.classList.remove("active");
}

function getDecisionFilterKind(dec) {
  if (dec?.reason_kind === "recent" || dec?.reason_kind === "cues" || dec?.reason_kind === "quality") {
    return dec.reason_kind;
  }
  const reason = (dec?.summary_reason || "").toLowerCase();
  if (
    reason.includes("versión más reciente") ||
    reason.includes("version más reciente") ||
    reason.includes("fecha más reciente") ||
    reason.includes("latest version") ||
    reason.includes("newest") ||
    reason.includes("plus récent") ||
    reason.includes("version récente") ||
    reason.includes("date la plus récente")
  ) {
    return "recent";
  }
  if (
    reason.includes("integración dj") ||
    reason.includes("dj integration") ||
    reason.includes("intégration dj") ||
    reason.includes("cues/playlists")
  ) {
    return "cues";
  }
  return "quality";
}

function updateResultsFilterBar(decisions) {
  if (!resultsFilterBar) return;
  if (!decisions || decisions.length === 0) {
    resultsFilterBar.hidden = true;
    return;
  }

  const counts = { all: decisions.length, quality: 0, recent: 0, cues: 0 };
  decisions.forEach((d) => {
    counts[getDecisionFilterKind(d)]++;
  });

  if (activeDecisionFilter === "cues" && counts.cues === 0) {
    activeDecisionFilter = "all";
  }

  resultsFilterBar.hidden = false;
  if (filterCountAll) filterCountAll.textContent = counts.all.toLocaleString();
  if (filterCountQuality) filterCountQuality.textContent = counts.quality.toLocaleString();
  if (filterCountRecent) filterCountRecent.textContent = counts.recent.toLocaleString();
  if (filterCountCues) filterCountCues.textContent = counts.cues.toLocaleString();
  if (filterPillCues) filterPillCues.hidden = counts.cues === 0;

  resultsFilterBar.querySelectorAll(".filter-pill[data-filter]").forEach((btn) => {
    const isActive = btn.dataset.filter === activeDecisionFilter;
    btn.classList.toggle("is-active", isActive);
    btn.setAttribute("aria-pressed", isActive ? "true" : "false");
  });
}

if (resultsFilterBar) {
  resultsFilterBar.addEventListener("click", (ev) => {
    const btn = ev.target.closest(".filter-pill[data-filter]");
    if (!btn) return;
    const nextFilter = btn.dataset.filter || "all";
    if (nextFilter === activeDecisionFilter) return;
    activeDecisionFilter = nextFilter;
    renderDecisions(currentDecisions);
  });
}

// Renderiza las tarjetas de duplicados
function renderDecisions(decisions) {
  resultsList.innerHTML = "";
  if (decisions.length === 0) {
    if (resultsFilterBar) resultsFilterBar.hidden = true;
    emptyState.style.display = "flex";
    emptyState.querySelector("h3").innerText = t("empty_clean_title");
    emptyState.querySelector("p").innerText = t("empty_clean_desc");
    resultsList.style.display = "none";
    actionsRight.style.display = "none";
    return;
  }

  updateResultsFilterBar(decisions);
  const filteredDecisions =
    activeDecisionFilter === "all"
      ? decisions
      : decisions.filter((d) => getDecisionFilterKind(d) === activeDecisionFilter);

  emptyState.style.display = "none";
  resultsList.style.display = "flex";
  actionsRight.style.display = "flex";

  if (filteredDecisions.length === 0) {
    const emptyFilter = document.createElement("div");
    emptyFilter.className = "filter-empty-state";
    emptyFilter.innerHTML = `
      <p>${escapeHtml(t("filter_empty_msg"))}</p>
      <button type="button" class="btn btn-secondary" id="btn-reset-criterion-filter">${escapeHtml(t("filter_show_all", { n: decisions.length }))}</button>
    `;
    emptyFilter.querySelector("#btn-reset-criterion-filter")?.addEventListener("click", () => {
      activeDecisionFilter = "all";
      renderDecisions(currentDecisions);
    });
    resultsList.appendChild(emptyFilter);
    return;
  }

  filteredDecisions.forEach((dec) => {
    const card = document.createElement("div");
    card.className = "group-card";

    const titleBar = document.createElement("div");
    titleBar.className = "group-title-bar";
    titleBar.innerHTML = `
      <div class="group-name">
        <svg class="mac-svg-icon" style="margin-right: 6px; color: var(--apple-blue);" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M9 18V5l12-2v13"></path>
          <circle cx="6" cy="18" r="3"></circle>
          <circle cx="18" cy="16" r="3"></circle>
        </svg>
        ${escapeHtml(dec.group_key)}
      </div>
      <div class="group-reason-badge">${escapeHtml(dec.summary_reason)}</div>
    `;
    card.appendChild(titleBar);

    const table = document.createElement("table");
    table.className = "tracks-table";

    const k = dec.keep;
    const isLossless = k.is_lossless;
    const djBadgesKeep = formatDjBadges(k.dj_info);

    const trKeep = document.createElement("tr");
    trKeep.className = "tr-keep";
    trKeep.dataset.trackPath = k.path;
    const isKeepPlaying = dedupeComparator.isTrackPlaying(k.path);
    if (dedupeComparator.currentTrack?.path === k.path) trKeep.classList.add("is-playing");
    trKeep.innerHTML = `
      <td style="width: 150px;">
        <div class="status-cell-wrap">
          <button type="button" class="row-play-btn ${isKeepPlaying ? "is-playing" : ""}" data-play-role="keep" title="${escapeHtml(t("play_compare_title"))}" aria-label="${escapeHtml(t("play_copy_aria", { name: k.filename }))}">${isKeepPlaying ? "⏸" : "▶"}</button>
          <span class="status-pill pill-keep">${escapeHtml(t("pill_keep"))}</span>
        </div>
      </td>
      <td>
        <strong class="track-keep-name">${escapeHtml(k.filename)}</strong>
        <div class="track-file-path">
          ${escapeHtml(k.path)}
        </div>
      </td>
      <td style="width: 138px;">
        <span class="format-tag ${isLossless ? 'lossless' : ''}">${k.extension.toUpperCase()}</span>
        <span style="font-size: 11.5px; margin-left: 4px; color: var(--text-secondary);">${k.bitrate_kbps > 0 ? k.bitrate_kbps + 'k' : 'Lossless'}</span>
        ${formatAcousticBadge(k.acoustic)}
      </td>
      <td style="width: 90px; font-size: 11.5px; color: var(--text-tertiary);">
        ${k.sample_rate_hz} Hz
      </td>
      <td style="width: 100px; font-size: 11.5px; color: var(--text-tertiary);">
        ${formatDate(k.modified_time)}
      </td>
      <td style="width: 170px;">
        ${djBadgesKeep}
      </td>
    `;
    trKeep.querySelector(".row-play-btn")?.addEventListener("click", () => {
      dedupeComparator.playFromDecision(dec, k, "keep");
    });
    table.appendChild(trKeep);

    dec.discard.forEach(disc => {
      const d = disc.track;
      const dLossless = d.is_lossless;
      const djBadgesDiscard = formatDjBadges(d.dj_info);

      const trDisc = document.createElement("tr");
      trDisc.className = "tr-discard";
      trDisc.dataset.trackPath = d.path;
      const isDiscPlaying = dedupeComparator.isTrackPlaying(d.path);
      if (dedupeComparator.currentTrack?.path === d.path) trDisc.classList.add("is-playing");
      trDisc.innerHTML = `
        <td style="width: 150px;">
          <div class="status-cell-wrap">
            <button type="button" class="row-play-btn ${isDiscPlaying ? "is-playing" : ""}" data-play-role="discard" title="${escapeHtml(t("play_compare_title"))}" aria-label="${escapeHtml(t("play_copy_aria", { name: d.filename }))}">${isDiscPlaying ? "⏸" : "▶"}</button>
            <span class="status-pill pill-discard">${escapeHtml(t("pill_discard"))}</span>
          </div>
        </td>
        <td>
          <strong class="track-discard-name">${escapeHtml(d.filename)}</strong>
          <div class="track-discard-reason">
            ${escapeHtml(t("reason_prefix"))}${escapeHtml(disc.reason)}
          </div>
          <div class="track-file-path">
            ${escapeHtml(d.path)}
          </div>
        </td>
        <td style="width: 138px;">
          <span class="format-tag ${dLossless ? 'lossless' : ''}">${d.extension.toUpperCase()}</span>
          <span style="font-size: 11.5px; margin-left: 4px; color: var(--text-secondary);">${d.bitrate_kbps > 0 ? d.bitrate_kbps + 'k' : 'Lossless'}</span>
          ${formatAcousticBadge(d.acoustic)}
        </td>
        <td style="width: 90px; font-size: 11.5px; color: var(--text-tertiary);">
          ${d.sample_rate_hz} Hz
        </td>
        <td style="width: 100px; font-size: 11.5px; color: var(--text-tertiary);">
          ${formatDate(d.modified_time)}
        </td>
        <td style="width: 170px;">
          ${djBadgesDiscard}
        </td>
      `;
      trDisc.querySelector(".row-play-btn")?.addEventListener("click", () => {
        dedupeComparator.playFromDecision(dec, d, "discard");
      });
      table.appendChild(trDisc);
    });

    const tableWrap = document.createElement("div");
    tableWrap.className = "tracks-table-wrap";
    tableWrap.appendChild(table);
    card.appendChild(tableWrap);
    resultsList.appendChild(card);
  });
}

function formatAcousticBadge(ac) {
  if (!ac) return "";
  const khz = ac.cutoff_hz > 0 ? `${(ac.cutoff_hz / 1000).toFixed(1)} kHz` : "--";
  const isClean = ac.verdict === "VerifiedClean";
  const cls = isClean ? "is-clean" : "is-warn";
  const label = isClean
    ? t("acoustic_clean_lbl", { khz })
    : ac.verdict === "FakeLossless"
      ? t("acoustic_fake_lossless_lbl", { khz })
      : ac.verdict === "TranscodedLossless"
        ? t("acoustic_transcode_lbl", { khz })
        : ac.verdict === "FakeHighBitrate"
          ? t("acoustic_fake_320_lbl", { khz })
          : ac.verdict === "MinorClipping"
            ? t("acoustic_clip_lbl")
            : t("acoustic_corrupt_lbl");
  const titleText = ac.warning ? `${ac.warning} · ${ac.summary}` : ac.summary;
  return `<div class="acoustic-pill ${cls}" title="${escapeHtml(titleText || "")}">${escapeHtml(label)}</div>`;
}

// Reproductor comparador A/B ligero para pistas analizadas (sin reproductor DJ)
const dedupeComparator = (() => {
  const bar = document.getElementById("dedupe-player-bar");
  const btnPlay = document.getElementById("dp-btn-play");
  const btnSwitchAb = document.getElementById("dp-btn-switch-ab");
  const btnClose = document.getElementById("dp-btn-close");
  const rolePill = document.getElementById("dp-role-pill");
  const filenameEl = document.getElementById("dp-filename");
  const metaEl = document.getElementById("dp-meta");
  const curTimeEl = document.getElementById("dp-time-cur");
  const durTimeEl = document.getElementById("dp-time-dur");
  const slider = document.getElementById("dp-seek-slider");
  const waveCanvas = document.getElementById("dp-wave-canvas");

  const audio = new Audio();
  audio.preload = "metadata";
  const previewCache = new Map();

  let currentDecision = null;
  let currentTrack = null;
  let currentRole = "keep";
  let currentPeaks = null;
  let isScrubbing = false;
  let loadSeq = 0;

  function syncRolePill() {
    if (!rolePill) return;
    const isKeep = currentRole === "keep" || currentRole === "CONSERVAR";
    rolePill.className = `status-pill ${isKeep ? "pill-keep" : "pill-discard"}`;
    rolePill.textContent = isKeep ? t("pill_keep") : t("pill_discard");
  }

  function fmtSec(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const m = Math.floor(s / 60);
    const rem = s % 60;
    return `${m}:${String(rem).padStart(2, "0")}`;
  }

  function syncSliderCss() {
    if (!slider) return;
    slider.style.setProperty("--attr-min", slider.min || 0);
    slider.style.setProperty("--attr-max", slider.max || 100);
    slider.style.setProperty("--control-value", slider.value || 0);
  }

  function drawWaveform() {
    if (!waveCanvas) return;
    const dpr = window.devicePixelRatio || 1;
    const wCss = Math.max(120, waveCanvas.clientWidth || 320);
    const hCss = 28;
    if (waveCanvas.width !== Math.round(wCss * dpr) || waveCanvas.height !== Math.round(hCss * dpr)) {
      waveCanvas.width = Math.round(wCss * dpr);
      waveCanvas.height = Math.round(hCss * dpr);
    }
    const ctx = waveCanvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, wCss, hCss);

    const peaks = Array.isArray(currentPeaks) && currentPeaks.length > 0 ? currentPeaks : null;
    if (!peaks) return;

    const dur = audio.duration && Number.isFinite(audio.duration) ? audio.duration : Number(slider?.max || 1);
    const ratio = dur > 0 ? Math.min(1, Math.max(0, audio.currentTime / dur)) : 0;
    const bars = Math.min(140, Math.max(40, Math.floor(wCss / 3)));
    const barW = wCss / bars;
    const midY = hCss / 2;

    for (let i = 0; i < bars; i++) {
      const idx = Math.min(peaks.length - 1, Math.floor((i / bars) * peaks.length));
      const amp = Math.max(0.08, Math.min(1.0, Number(peaks[idx]) || 0.15));
      const barH = Math.max(2, amp * (hCss - 4));
      const played = i / bars <= ratio;
      ctx.fillStyle = played ? "rgba(11, 110, 117, 0.85)" : "rgba(120, 130, 145, 0.35)";
      ctx.fillRect(i * barW + 0.5, midY - barH / 2, Math.max(1.2, barW - 1.2), barH);
    }
  }

  function syncRowIndicators() {
    if (!resultsList) return;
    const playingPath = currentTrack && !audio.paused ? currentTrack.path : null;
    resultsList.querySelectorAll("tr[data-track-path]").forEach((tr) => {
      const p = tr.dataset.trackPath;
      const isActive = Boolean(currentTrack && p === currentTrack.path);
      const isPlay = Boolean(playingPath && p === playingPath);
      tr.classList.toggle("is-playing", isActive);
      const btn = tr.querySelector(".row-play-btn");
      if (btn) {
        btn.classList.toggle("is-playing", isPlay);
        btn.textContent = isPlay ? "⏸" : "▶";
      }
    });
    if (btnPlay) btnPlay.textContent = !audio.paused && currentTrack ? "⏸" : "▶";
  }

  async function loadAndPlayTrack(dec, track, role, resumeAtSec = 0) {
    if (!track || !track.path) return;
    if (currentTrack && currentTrack.path === track.path && resumeAtSec === 0) {
      if (audio.paused) {
        await audio.play().catch(() => {});
      } else {
        audio.pause();
      }
      syncRowIndicators();
      return;
    }

    const mySeq = ++loadSeq;
    currentDecision = dec;
    currentTrack = track;
    currentRole = role;

    if (bar) bar.hidden = false;
    syncRolePill();
    if (filenameEl) filenameEl.textContent = track.filename || "-";
    if (metaEl) {
      const ac = track.acoustic ? ` · ${track.acoustic.summary}` : "";
      metaEl.textContent = `${(track.extension || "").toUpperCase()} · ${track.bitrate_kbps > 0 ? track.bitrate_kbps + " kbps" : "Lossless"} · ${track.sample_rate_hz || 44100} Hz${ac}`;
    }
    if (btnSwitchAb) {
      btnSwitchAb.disabled = !dec || !dec.keep || !dec.discard || dec.discard.length === 0;
    }

    syncRowIndicators();

    try {
      let cached = previewCache.get(track.path);
      if (!cached) {
        cached = await invoke("get_track_preview_data_cmd", {
          trackId: `cmp:${track.path}`,
          localPath: track.path,
          usbRoot: null,
          usbRelativePath: null,
        });
        if (cached && cached.streamUrl) {
          previewCache.set(track.path, cached);
        }
      }
      if (mySeq !== loadSeq || !cached || !cached.streamUrl) return;

      currentPeaks = cached.waveform?.peaks || cached.peaks || null;
      const fallbackDur = Number(cached.durationSec || track.duration_seconds || 100);
      if (slider) {
        slider.max = String(Math.max(1, fallbackDur));
        slider.value = String(resumeAtSec);
        syncSliderCss();
      }
      if (durTimeEl) durTimeEl.textContent = fmtSec(fallbackDur);

      audio.pause();
      audio.src = cached.streamUrl;
      audio.load();
      await new Promise((resolve) => {
        const onReady = () => {
          audio.removeEventListener("loadedmetadata", onReady);
          audio.removeEventListener("error", onReady);
          resolve();
        };
        audio.addEventListener("loadedmetadata", onReady, { once: true });
        audio.addEventListener("error", onReady, { once: true });
      });
      if (mySeq !== loadSeq) return;
      if (audio.duration && Number.isFinite(audio.duration) && slider) {
        slider.max = String(audio.duration);
        if (durTimeEl) durTimeEl.textContent = fmtSec(audio.duration);
      }
      if (resumeAtSec > 0 && audio.duration && resumeAtSec < audio.duration - 0.5) {
        audio.currentTime = resumeAtSec;
      }
      await audio.play().catch(() => {});
      drawWaveform();
      syncRowIndicators();
    } catch (err) {
      appendLog(t("ab_preview_err", { name: track.filename, err }));
    }
  }

  function switchAlternativeAB() {
    if (!currentDecision || !currentTrack) return;
    const candidates = [
      { track: currentDecision.keep, role: "keep" },
      ...(currentDecision.discard || []).map((d) => ({ track: d.track, role: "discard" })),
    ];
    if (candidates.length < 2) return;
    const idx = candidates.findIndex((c) => c.track.path === currentTrack.path);
    const next = candidates[(idx + 1) % candidates.length];
    const atSec = audio.currentTime || 0;
    loadAndPlayTrack(currentDecision, next.track, next.role, atSec);
  }

  function stopAndClose() {
    audio.pause();
    audio.removeAttribute("src");
    currentDecision = null;
    currentTrack = null;
    currentPeaks = null;
    if (bar) bar.hidden = true;
    syncRowIndicators();
  }

  btnPlay?.addEventListener("click", () => {
    if (!currentTrack) return;
    if (audio.paused) {
      audio.play().catch(() => {});
    } else {
      audio.pause();
    }
    syncRowIndicators();
  });
  btnSwitchAb?.addEventListener("click", switchAlternativeAB);
  btnClose?.addEventListener("click", stopAndClose);

  slider?.addEventListener("input", () => {
    isScrubbing = true;
    syncSliderCss();
    if (curTimeEl) curTimeEl.textContent = fmtSec(Number(slider.value));
  });
  slider?.addEventListener("change", () => {
    if (audio.duration && Number.isFinite(audio.duration)) {
      audio.currentTime = Number(slider.value || 0);
    }
    isScrubbing = false;
    drawWaveform();
  });

  audio.addEventListener("timeupdate", () => {
    if (!isScrubbing && slider) {
      slider.value = String(audio.currentTime || 0);
      syncSliderCss();
    }
    if (curTimeEl) curTimeEl.textContent = fmtSec(audio.currentTime || 0);
    drawWaveform();
  });
  audio.addEventListener("play", syncRowIndicators);
  audio.addEventListener("pause", syncRowIndicators);
  audio.addEventListener("ended", syncRowIndicators);

  return {
    get currentTrack() {
      return currentTrack;
    },
    isTrackPlaying(path) {
      return Boolean(currentTrack && currentTrack.path === path && !audio.paused);
    },
    playFromDecision(dec, track, role) {
      return loadAndPlayTrack(dec, track, role, 0);
    },
    refreshLanguage() {
      syncRolePill();
    },
    stopAndClose,
  };
})();

function formatDjBadges(dj) {
  let html = "";
  if (dj.in_engine_dj) {
    html += `<span class="dj-tag">Engine (${dj.engine_dj_cue_count} cues)</span> `;
  }
  if (dj.in_serato) {
    html += `<span class="dj-tag">Serato (${dj.serato_crates.length} crates)</span> `;
  }
  if (dj.in_rekordbox) {
    html += `<span class="dj-tag">Rekordbox (${dj.rekordbox_cue_count} cues)</span> `;
  }
  return html || `<span class="dj-tag-none">${escapeHtml(t("no_dj_data"))}</span>`;
}

function formatDate(isoStr) {
  if (!isoStr) return "";
  try {
    const d = new Date(isoStr);
    return d.toISOString().split("T")[0];
  } catch (e) {
    return isoStr;
  }
}

function escapeHtml(str) {
  if (!str) return "";
  return String(str).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

// Botón Escanear
btnScan.addEventListener("click", async () => {
  const path = currentRootPath || driveSelect.value;
  if (!path) {
    showNoticeModal({
      title: t("modal_select_drive_title"),
      icon: "ℹ️",
      text: t("modal_select_drive_scan"),
    });
    return;
  }

  const tolerance = parseFloat(toleranceInput.value) || 3.5;
  const criterion = criterionSelect ? criterionSelect.value : "quality";
  const protectCues = protectCuesCheckbox.checked;

  if (typeof dedupeComparator !== "undefined") {
    dedupeComparator.stopAndClose();
  }
  activeDecisionFilter = "all";

  btnScan.disabled = true;
  scanIcon.innerText = "⏳";
  scanText.innerText = t("btn_scanning");

  progressPanel.style.display = "flex";
  if (macSpinner) macSpinner.style.display = "inline-block";
  logConsoleWrap.style.display = isLogVisible ? "flex" : "none";
  progressFill.style.width = "0%";
  progressPercent.innerText = "0%";
  progressTitle.innerText = `${t("progress_analyzing")} (${path})`;
  progressFilename.innerText = t("progress_starting");
  progressCount.innerText = t("progress_calculating");

  appendLog(t("log_scan_start", { path }), true);
  statusMsg.innerText = t("status_scanning", { path });

  try {
    const analyzeAcoustics = analyzeAcousticsCheckbox ? analyzeAcousticsCheckbox.checked : true;
    const scanRes = await invoke("scan_directory", {
      path,
      toleranceSecs: tolerance,
      analyzeAcoustics,
    });
    currentDuplicateGroups = scanRes.duplicate_groups;

    updateDjBadges(scanRes.detected_libraries);

    appendLog(t("log_scan_found", { n: scanRes.total_tracks_found }), true);
    appendLog(t("log_scan_evaluating"));

    const decisions = await invoke("compute_decisions", {
      groups: currentDuplicateGroups,
      criterion: criterion,
      protectCues: protectCues,
      lang: getResolvedLang(),
    });
    currentDecisions = decisions;

    let redundantFiles = 0;
    decisions.forEach(d => { redundantFiles += d.discard.length; });

    statTotal.innerText = scanRes.total_tracks_found.toLocaleString();
    statGroups.innerText = decisions.length.toLocaleString();
    statRedundant.innerText = redundantFiles.toLocaleString();
    statsRow.style.display = "flex";

    updateReclaimableMetrics();

    progressFill.style.width = "100%";
    progressPercent.innerText = "100%";
    progressTitle.innerText = t("status_scan_done_title");
    progressFilename.innerText = t("status_scan_ready_groups", { n: decisions.length });
    if (macSpinner) macSpinner.style.display = "none";

    appendLog(t("log_scan_done", { n: decisions.length }), true);

    renderDecisions(decisions);

    // En pantallas pequeñas o con panel de actividad visible, asegurar que la lista de canciones sea visible
    setTimeout(() => {
      const resultsContainer = document.getElementById("results-container");
      if (resultsContainer) {
        resultsContainer.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    }, 150);

    statusMsg.innerText = t("status_scan_done", {
      tracks: scanRes.total_tracks_found,
      groups: decisions.length,
    });
  } catch (err) {
    console.error(err);
    showNoticeModal({
      title: t("modal_scan_error"),
      icon: "❌",
      text: escapeHtml(String(err)),
    });
    statusMsg.innerText = t("status_error", { err });
    appendLog(`❌ ERROR: ${err}`, true);
  } finally {
    btnScan.disabled = false;
    scanIcon.innerText = "🔍";
    scanText.innerText = t("btn_scan");
    if (macSpinner) macSpinner.style.display = "none";
  }
});

// Re-computar decisiones cuando cambia el criterio o la protección de Hot Cues
async function recomputeDecisionsFromCurrentGroups(statusMessageText) {
  if (currentDuplicateGroups.length === 0) return;
  try {
    statusMsg.innerText = statusMessageText;
    const criterion = criterionSelect ? criterionSelect.value : "quality";
    const decisions = await invoke("compute_decisions", {
      groups: currentDuplicateGroups,
      criterion,
      protectCues: protectCuesCheckbox.checked,
      lang: getResolvedLang(),
    });
    currentDecisions = decisions;
    let redundantFiles = 0;
    decisions.forEach((d) => {
      redundantFiles += d.discard.length;
    });
    statRedundant.innerText = redundantFiles.toLocaleString();
    updateReclaimableMetrics();
    renderDecisions(decisions);
    statusMsg.innerText = t("status_decisions_updated");
  } catch (err) {
    console.error(err);
  }
}

protectCuesCheckbox.addEventListener("change", () => {
  recomputeDecisionsFromCurrentGroups(t("status_recomputing_cues"));
});

if (criterionSelect) {
  criterionSelect.addEventListener("change", () => {
    recomputeDecisionsFromCurrentGroups(t("status_recomputing_crit"));
  });
}

// Exportar CSV
btnExportCsv.addEventListener("click", async () => {
  if (currentDecisions.length === 0) return;
  const csvPath = `${currentRootPath}/informe_duplicados_${Date.now()}.csv`;
  try {
    await invoke("export_csv_report", {
      rootDir: currentRootPath,
      decisions: currentDecisions,
      outputPath: csvPath,
      lang: getResolvedLang(),
    });
    showNoticeModal({
      title: t("csv_exported_title"),
      icon: "📄",
      text: t("csv_exported_text"),
      detail1: t("csv_exported_detail", { path: escapeHtml(csvPath) }),
    });
    appendLog(t("csv_exported_log", { path: csvPath }), true);
  } catch (err) {
    showNoticeModal({
      title: t("csv_error_title"),
      icon: "❌",
      text: escapeHtml(String(err)),
    });
  }
});

// Botón Mover Duplicados (con Modal, selector Papelera/Cuarentena y barra de progreso)
btnApplyQuarantine.addEventListener("click", () => {
  if (currentDecisions.length === 0) {
    showNoticeModal({
      title: t("dup_none_title"),
      icon: "ℹ️",
      text: t("dup_none_text"),
    });
    return;
  }

  const count = currentDecisions.reduce((acc, d) => acc + d.discard.length, 0);
  const totalReclaimable = currentDecisions.reduce((acc, d) => {
    return acc + d.discard.reduce((s, disc) => s + (disc.track.file_size_bytes || 0), 0);
  }, 0);
  const formattedReclaimable = formatBytes(totalReclaimable);

  modalIcon.innerText = "🗑️";
  modalTitle.innerText = t("dup_confirm_title");
  modalText.innerHTML = t("dup_confirm_html", {
    count: count.toLocaleString(),
    size: formattedReclaimable,
  });

  modalModeOptions.style.display = "flex";
  if (engineSyncCard) {
    if (currentEngineStatus && currentEngineStatus.has_engine_dj) {
      engineSyncCard.style.display = "block";
    } else {
      engineSyncCard.style.display = "none";
    }
  }
  if (rekordboxSyncCard) {
    if (currentRekordboxStatus && currentRekordboxStatus.has_rekordbox) {
      rekordboxSyncCard.style.display = "block";
    } else {
      rekordboxSyncCard.style.display = "none";
    }
  }
  modalActionProgress.style.display = "none";
  modalInfoBox.style.display = "block";
  if (modalBtnOpenTrash) modalBtnOpenTrash.style.display = "none";
  modalDetail1.innerHTML = t("dup_affected_drive", { path: escapeHtml(currentRootPath) });
  modalDetail2.innerHTML = t("dup_safety_detail");

  const newConfirm = modalBtnConfirm.cloneNode(true);
  const newCancel = modalBtnCancel.cloneNode(true);
  newConfirm.innerText = t("dup_execute_btn", { n: count });
  newConfirm.className = "btn btn-danger";
  newCancel.style.display = "inline-flex";

  modalBtnConfirm.parentNode.replaceChild(newConfirm, modalBtnConfirm);
  modalBtnCancel.parentNode.replaceChild(newCancel, modalBtnCancel);
  modalBtnConfirm = newConfirm;
  modalBtnCancel = newCancel;

  modalBtnCancel.addEventListener("click", () => {
    customModal.style.display = "none";
  });

  modalBtnConfirm.addEventListener("click", async () => {
    const selectedMode = radioTrash.checked ? "trash" : "quarantine";
    const modeName = selectedMode === "trash" ? t("dup_mode_trash_name") : t("dup_mode_quarantine_name");
    const shouldSyncEngine = checkSyncEngine && checkSyncEngine.checked && currentEngineStatus && currentEngineStatus.has_engine_dj;
    const shouldSyncRekordbox = checkSyncRekordbox && checkSyncRekordbox.checked && currentRekordboxStatus && currentRekordboxStatus.has_rekordbox;

    // Si se va a sincronizar con Engine DJ, verificar primero si la aplicación está abierta
    if (shouldSyncEngine) {
      try {
        const status = await invoke("check_engine_status", { rootDir: currentRootPath });
        if (status.is_running) {
          showNoticeModal({
            title: t("dup_engine_running_title"),
            icon: "⚠️",
            text: t("dup_engine_running_text"),
          });
          return;
        }
      } catch (e) {
        console.warn(e);
      }
    }

    // Si se va a sincronizar con Rekordbox, verificar primero si la aplicación está abierta
    if (shouldSyncRekordbox) {
      try {
        const status = await invoke("check_rekordbox_status", { rootDir: currentRootPath });
        if (status.is_running) {
          showNoticeModal({
            title: t("dup_rb_running_title"),
            icon: "⚠️",
            text: t("dup_rb_running_text"),
          });
          return;
        }
      } catch (e) {
        console.warn(e);
      }
    }

    // Pasar el modal a modo progreso
    modalModeOptions.style.display = "none";
    if (engineSyncCard) engineSyncCard.style.display = "none";
    if (rekordboxSyncCard) rekordboxSyncCard.style.display = "none";
    modalInfoBox.style.display = "none";
    modalActionProgress.style.display = "block";
    modalActionBar.style.width = "0%";
    modalActionPct.innerText = "0%";
    modalActionFile.innerText = t("dup_starting_to", { mode: modeName });
    modalActionCount.innerText = t("progress_processed_count", { cur: 0, tot: count.toLocaleString() });

    modalBtnCancel.style.display = "none";
    modalBtnConfirm.disabled = true;
    modalBtnConfirm.innerText = t("dup_processing_btn");

    statusMsg.innerText = t("dup_moving_status", { mode: modeName });
    appendLog(t("dup_starting_log", { n: count, mode: modeName }), true);

    try {
      const result = await invoke("apply_quarantine", {
        rootDir: currentRootPath,
        decisions: currentDecisions,
        mode: selectedMode,
        dryRun: false,
      });

      const movedCount = result.total_moved;
      const destSummary = result.destination_summary;
      const bytesFreed = result.formatted_bytes_freed || formatBytes(result.total_bytes_freed);

      appendLog(t("dup_done_log", { moved: movedCount, bytes: bytesFreed, dest: destSummary }), true);

      // Sincronización inteligente con Engine DJ
      let engineSyncResult = null;
      if (shouldSyncEngine) {
        modalActionFile.innerText = t("dup_syncing_engine_step");
        try {
          engineSyncResult = await invoke("sync_engine_duplicates", {
            rootDir: currentRootPath,
            decisions: currentDecisions,
            lang: getResolvedLang(),
          });
          if (engineSyncResult) {
            appendLog(t("dup_engine_sync_log", {
              relinked: engineSyncResult.relinked_playlists_count,
              purged: engineSyncResult.purged_count,
              backup: engineSyncResult.backup_path,
            }), true);
          }
        } catch (e) {
          console.warn("Error en sync_engine_duplicates:", e);
          appendLog(t("dup_engine_sync_warn", { err: e }), true);
        }
      }

      // Sincronización inteligente con Rekordbox / Cabina Pioneer
      let rekordboxSyncResult = null;
      if (shouldSyncRekordbox) {
        modalActionFile.innerText = t("dup_syncing_rekordbox_step");
        try {
          rekordboxSyncResult = await invoke("sync_rekordbox_duplicates", {
            rootDir: currentRootPath,
            decisions: currentDecisions,
            lang: getResolvedLang(),
          });
          if (rekordboxSyncResult) {
            appendLog(t("dup_rb_sync_log", {
              relinked: rekordboxSyncResult.relinked_playlists_count,
              backup: rekordboxSyncResult.backup_path,
            }), true);
          }
        } catch (e) {
          console.warn("Error en sync_rekordbox_duplicates:", e);
          appendLog(t("dup_rb_sync_warn", { err: e }), true);
        }
      }

      statusMsg.innerText = t("dup_done_status", { moved: movedCount, bytes: bytesFreed });

      // Reproducir el efecto de sonido configurado
      playDedupeSound();
      window.dispatchEvent(new CustomEvent("dedupp-usb-mutated"));

      let djDetailHtml = "";
      if (engineSyncResult && (engineSyncResult.relinked_playlists_count > 0 || engineSyncResult.purged_count > 0)) {
        djDetailHtml += t("dup_engine_summary_html", {
          relinked: engineSyncResult.relinked_playlists_count,
          purged: engineSyncResult.purged_count,
        });
      }
      if (rekordboxSyncResult && rekordboxSyncResult.relinked_playlists_count > 0) {
        djDetailHtml += t("dup_rb_summary_html", {
          relinked: rekordboxSyncResult.relinked_playlists_count,
        });
      }

      // Modal de éxito
      showNoticeModal({
        title: t("dup_success_title"),
        icon: "🎉",
        text: t("dup_success_text", {
          moved: movedCount.toLocaleString(),
          bytes: bytesFreed,
          dest: escapeHtml(destSummary),
        }),
        detail1: (selectedMode === "trash"
          ? t("dup_trash_detail", { bytes: bytesFreed, btnLabel: escapeHtml(t("btn_open_trash_finder")) })
          : t("dup_quarantine_detail", { dest: escapeHtml(destSummary) })) + djDetailHtml,
        detail2: t("dup_success_detail2"),
        showOpenTrash: selectedMode === "trash",
      });

      // Limpiar tabla tras ejecución
      resultsList.innerHTML = "";
      emptyState.style.display = "flex";
      emptyState.querySelector("h3").innerText = t("dup_empty_done_title");
      emptyState.querySelector("p").innerText = t("dup_empty_done_desc", {
        moved: movedCount,
        bytes: bytesFreed,
      });
      actionsRight.style.display = "none";

      statRedundant.innerText = "0";
      if (statReclaimableSpace) statReclaimableSpace.innerText = "0 MB";
      if (storageFreedPill) storageFreedPill.style.display = "none";
      if (storageBarReclaim) storageBarReclaim.style.width = "0%";

      // Actualizar inmediatamente la capacidad de la unidad
      updateStorageWidget(currentRootPath);
    } catch (err) {
      console.error("Operation error:", err);
      appendLog(`❌ Error: ${err}`, true);
      showNoticeModal({
        title: t("dup_op_error_title"),
        icon: "❌",
        text: t("dup_op_error_text", { err: escapeHtml(String(err)) }),
      });
    }
  });

  customModal.style.display = "flex";
});

// ==========================================================================
// Listeners y Ciclo de Vida del Modal de Configuración y Sonido
// ==========================================================================

// Abrir modal de configuración guardando instantánea para revertir si se cancela
function openSettingsModal() {
  loadSettingsFromStorage();
  savedSettingsSnapshot = { ...soundSettings };
  applySettingsToForm(soundSettings);
  const onStudioTab = document.getElementById("tab-studio")?.getAttribute("aria-selected") === "true";
  switchSettingsTab(onStudioTab ? "studio" : "cleaner");
  settingsModal.style.display = "flex";
}

// Cerrar descartando cualquier cambio temporal
function closeSettingsWithoutSaving() {
  if (!settingsModal || settingsModal.style.display === "none") return;
  if (savedSettingsSnapshot) {
    soundSettings = { ...savedSettingsSnapshot };
    applySettingsToForm(soundSettings);
    applyAppLanguage(soundSettings.language || "auto");
    if (protectCuesCheckbox) protectCuesCheckbox.checked = soundSettings.protectCuesDefault;
  }
  settingsModal.style.display = "none";
  savedSettingsSnapshot = null;
}

// Guardar los cambios confirmados y cerrar
function saveAndCloseSettings() {
  const chosenLang = settingLanguageChoice ? settingLanguageChoice.value : (soundSettings.language || "auto");
  const chosenSuffix = settingAutoCueSuffix ? settingAutoCueSuffix.value.trim() : (soundSettings.autoCueSuffix ?? "IA");
  soundSettings = {
    enabled: settingSoundEnabled ? settingSoundEnabled.checked : true,
    sound: settingSoundChoice ? settingSoundChoice.value : "trash",
    volume: settingSoundVolume ? parseFloat(settingSoundVolume.value) / 100 : 0.85,
    protectCuesDefault: settingProtectCuesDefault ? settingProtectCuesDefault.checked : true,
    language: chosenLang,
    autoUpdateCheck: settingAutoUpdateCheck ? settingAutoUpdateCheck.checked : true,
    autoCueSuffix: chosenSuffix,
  };
  if (protectCuesCheckbox) {
    protectCuesCheckbox.checked = soundSettings.protectCuesDefault;
  }
  applyAppLanguage(chosenLang);
  saveSettingsToStorage();
  settingsModal.style.display = "none";
  savedSettingsSnapshot = null;
  appendLog(t("log_settings_saved") || "⚙️ Configuración y preferencias guardadas con éxito.", true);
}

if (settingsTabCleaner) {
  settingsTabCleaner.addEventListener("click", () => switchSettingsTab("cleaner"));
}
if (settingsTabStudio) {
  settingsTabStudio.addEventListener("click", () => switchSettingsTab("studio"));
}
if (settingAutoCueSuffix) {
  settingAutoCueSuffix.addEventListener("input", (e) => {
    renderCueSuffixPreview(e.target.value);
  });
}
if (btnResetCueSuffix) {
  btnResetCueSuffix.addEventListener("click", () => {
    if (settingAutoCueSuffix) settingAutoCueSuffix.value = "IA";
    renderCueSuffixPreview("IA");
  });
}

if (settingLanguageChoice) {
  settingLanguageChoice.addEventListener("change", (e) => {
    applyAppLanguage(e.target.value);
  });
}

if (btnOpenSettings) {
  btnOpenSettings.addEventListener("click", openSettingsModal);
}

if (btnCloseSettings) {
  btnCloseSettings.addEventListener("click", saveAndCloseSettings);
}

if (btnCancelSettings) {
  btnCancelSettings.addEventListener("click", closeSettingsWithoutSaving);
}

if (btnXSettings) {
  btnXSettings.addEventListener("click", closeSettingsWithoutSaving);
}

// Clic fuera del diálogo de configuración para salir sin guardar
if (settingsModal) {
  settingsModal.addEventListener("click", (e) => {
    if (e.target === settingsModal) {
      closeSettingsWithoutSaving();
    }
  });
}

// Clic fuera del diálogo de confirmación/aviso
if (customModal) {
  customModal.addEventListener("click", (e) => {
    if (e.target === customModal) {
      if (modalActionProgress && modalActionProgress.style.display === "none") {
        customModal.style.display = "none";
      }
    }
  });
}

// Clic fuera del diálogo de Engine DJ
if (engineModal) {
  engineModal.addEventListener("click", (e) => {
    if (e.target === engineModal) {
      if (enginePurgeProgress && enginePurgeProgress.style.display === "none") {
        closeEngineModal();
      }
    }
  });
}

// Tecla Escape (Esc) para salir de los modales sin guardar
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" || e.key === "Esc") {
    if (settingsModal && settingsModal.style.display !== "none") {
      e.preventDefault();
      closeSettingsWithoutSaving();
    } else if (engineModal && engineModal.style.display !== "none") {
      if (enginePurgeProgress && enginePurgeProgress.style.display === "none") {
        e.preventDefault();
        closeEngineModal();
      }
    } else if (rekordboxModal && rekordboxModal.style.display !== "none") {
      if (rekordboxPurgeProgress && rekordboxPurgeProgress.style.display === "none") {
        e.preventDefault();
        closeRekordboxModal();
      }
    } else if (customModal && customModal.style.display !== "none") {
      if (modalActionProgress && modalActionProgress.style.display === "none") {
        e.preventDefault();
        customModal.style.display = "none";
      }
    }
  }
});

// Probar sonido con los controles actuales sin persistir hasta que se guarde
if (btnTestSound) {
  btnTestSound.addEventListener("click", () => {
    const vol = settingSoundVolume ? parseFloat(settingSoundVolume.value) / 100 : 0.85;
    const sound = settingSoundChoice ? settingSoundChoice.value : "trash";
    playDedupeSound(sound, vol);
  });
}

if (settingSoundVolume) {
  settingSoundVolume.addEventListener("input", (e) => {
    if (volumeValText) volumeValText.innerText = `${e.target.value}%`;
  });
  settingSoundVolume.addEventListener("change", (e) => {
    const vol = parseFloat(e.target.value) / 100;
    const sound = settingSoundChoice ? settingSoundChoice.value : "trash";
    playDedupeSound(sound, vol);
  });
}

if (settingSoundChoice) {
  settingSoundChoice.addEventListener("change", (e) => {
    const vol = settingSoundVolume ? parseFloat(settingSoundVolume.value) / 100 : 0.85;
    playDedupeSound(e.target.value, vol);
  });
}

// ==========================================================================
// Integración con Engine DJ (Detección, Pistas Rojas y Sincronización)
// ==========================================================================

async function checkEngineDjStatus(rootPath) {
  if (!rootPath) return;
  try {
    const status = await invoke("check_engine_status", { rootDir: rootPath });
    currentEngineStatus = status;

    if (status.has_engine_dj) {
      badgeEngine.classList.add("active");
      badgeEngine.style.cursor = "pointer";
      if (btnEngineClean) btnEngineClean.style.display = "inline-flex";
      loadEngineMissingSummary(rootPath);
    } else {
      badgeEngine.classList.remove("active");
      badgeEngine.style.cursor = "default";
      if (btnEngineClean) btnEngineClean.style.display = "none";
      if (engineToolbarCount) engineToolbarCount.style.display = "none";
    }
  } catch (err) {
    console.warn("Error al comprobar estado de Engine DJ:", err);
  }
}

async function loadEngineMissingSummary(rootPath) {
  if (!rootPath) return;
  try {
    const missing = await invoke("get_engine_missing_tracks", { rootDir: rootPath });
    currentEngineMissingTracks = missing || [];

    if (engineToolbarCount) {
      if (currentEngineMissingTracks.length > 0) {
        engineToolbarCount.innerText = currentEngineMissingTracks.length > 999 
          ? `${(currentEngineMissingTracks.length / 1000).toFixed(1)}k`
          : currentEngineMissingTracks.length;
        engineToolbarCount.style.display = "inline-flex";
        btnEngineClean.title = t("engine_tip_orphans", { n: currentEngineMissingTracks.length.toLocaleString() });
      } else {
        engineToolbarCount.style.display = "none";
        btnEngineClean.title = t("engine_tip_clean");
      }
    }
  } catch (err) {
    console.warn("Error leyendo pistas rojas de Engine DJ:", err);
  }
}

async function openEngineModal() {
  if (!currentRootPath) return;
  engineModal.style.display = "flex";
  engineDbPathText.innerText = currentEngineStatus.db_path || "m.db";
  enginePurgeProgress.style.display = "none";

  // Re-evaluar si Engine DJ está corriendo en vivo
  try {
    const status = await invoke("check_engine_status", { rootDir: currentRootPath });
    currentEngineStatus = status;
    if (status.is_running) {
      engineRunningAlert.style.display = "flex";
      btnConfirmPurgeEngine.disabled = true;
    } else {
      engineRunningAlert.style.display = "none";
      btnConfirmPurgeEngine.disabled = false;
    }
  } catch (e) {
    console.warn(e);
  }

  // Cargar tabla de pistas rojas
  engineTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td">${escapeHtml(t("engine_searching_tracks"))}</td></tr>`;
  engineMissingCount.innerText = "...";
  engineTracksCountLabel.innerText = "...";

  try {
    const missing = await invoke("get_engine_missing_tracks", { rootDir: currentRootPath });
    currentEngineMissingTracks = missing || [];
    const count = currentEngineMissingTracks.length;

    engineMissingCount.innerText = count.toLocaleString();
    engineTracksCountLabel.innerText = t("modal_tracks_count", { n: count.toLocaleString() });

    if (btnConfirmPurgeText) {
      btnConfirmPurgeText.innerText = t("btn_clean_collection");
    }

    if (count === 0) {
      engineTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td" style="color: var(--apple-green);">${escapeHtml(t("engine_no_red_tracks"))}</td></tr>`;
      btnConfirmPurgeEngine.disabled = true;
      return;
    }

    if (!currentEngineStatus.is_running) {
      btnConfirmPurgeEngine.disabled = false;
    }

    // Renderizar hasta 250 filas en la vista previa para máxima fluidez
    const previewList = currentEngineMissingTracks.slice(0, 250);
    let html = "";
    previewList.forEach(tr => {
      const plBadges = tr.in_playlists && tr.in_playlists.length > 0
        ? tr.in_playlists.map(pl => `<span class="engine-pl-badge">${escapeHtml(pl)}</span>`).join(" ")
        : `<span style="color: #888; font-size: 10.5px;">${escapeHtml(t("modal_only_collection"))}</span>`;

      html += `
        <tr>
          <td>
            <strong class="engine-track-title">${escapeHtml(tr.title || tr.filename || t("common.untitled"))}</strong>
            <span class="engine-track-file">${escapeHtml(tr.filename || tr.db_path)}</span>
          </td>
          <td>${escapeHtml(tr.artist || t("common.unknown"))}</td>
          <td>${plBadges}</td>
        </tr>
      `;
    });

    if (count > 250) {
      html += `<tr><td colspan="3" class="engine-empty-td">${escapeHtml(t("modal_more_tracks", { n: count - 250 }))}</td></tr>`;
    }

    engineTracksTbody.innerHTML = html;
  } catch (err) {
    console.error("Error loading tracks:", err);
    engineTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td" style="color: var(--apple-red);">${escapeHtml(t("modal_read_tracks_err", { err: String(err) }))}</td></tr>`;
  }
}

function closeEngineModal() {
  if (enginePurgeProgress && enginePurgeProgress.style.display !== "none") return;
  engineModal.style.display = "none";
}

if (btnEngineClean) {
  btnEngineClean.addEventListener("click", openEngineModal);
}

if (badgeEngine) {
  badgeEngine.addEventListener("click", () => {
    if (currentEngineStatus && currentEngineStatus.has_engine_dj) {
      openEngineModal();
    }
  });
}

if (btnXEngine) btnXEngine.addEventListener("click", closeEngineModal);
if (btnCancelEngine) btnCancelEngine.addEventListener("click", closeEngineModal);

if (btnRecheckEngineRunning) {
  btnRecheckEngineRunning.addEventListener("click", async () => {
    btnRecheckEngineRunning.innerText = t("btn_checking");
    try {
      const status = await invoke("check_engine_status", { rootDir: currentRootPath });
      currentEngineStatus = status;
      if (status.is_running) {
        engineRunningAlert.style.display = "flex";
        btnConfirmPurgeEngine.disabled = true;
      } else {
        engineRunningAlert.style.display = "none";
        btnConfirmPurgeEngine.disabled = currentEngineMissingTracks.length === 0;
      }
    } catch (e) {
      console.warn(e);
    } finally {
      btnRecheckEngineRunning.innerText = t("btn_recheck");
    }
  });
}

if (btnConfirmPurgeEngine) {
  btnConfirmPurgeEngine.addEventListener("click", async () => {
    if (currentEngineMissingTracks.length === 0) return;

    // Verificar si Engine DJ está corriendo
    const status = await invoke("check_engine_status", { rootDir: currentRootPath });
    if (status.is_running) {
      engineRunningAlert.style.display = "flex";
      btnConfirmPurgeEngine.disabled = true;
      return;
    }

    const count = currentEngineMissingTracks.length;
    btnConfirmPurgeEngine.disabled = true;
    btnCancelEngine.disabled = true;
    enginePurgeProgress.style.display = "block";
    enginePurgeBar.style.width = "40%";
    enginePurgePct.innerText = t("modal_purging_short");
    enginePurgeCount.innerText = t("engine_purging_count", { n: count.toLocaleString() });

    try {
      appendLog(t("engine_purge_start_log", { n: count, path: currentRootPath }), true);
      const res = await invoke("purge_engine_missing_tracks", {
        rootDir: currentRootPath,
        trackIds: null,
        lang: getResolvedLang(),
      });

      enginePurgeBar.style.width = "100%";
      enginePurgePct.innerText = "100%";

      // Reproducir sonido de confirmación
      playDedupeSound();

      appendLog(t("engine_purge_done_log", { n: res.purged_count, backup: res.backup_path }), true);

      closeEngineModal();
      enginePurgeProgress.style.display = "none";
      btnConfirmPurgeEngine.disabled = false;
      btnCancelEngine.disabled = false;

      showNoticeModal({
        title: t("engine_purge_done_title"),
        icon: "🎉",
        text: t("engine_purge_done_text", { n: res.purged_count.toLocaleString() }),
        detail1: t("modal_backup_saved_at", { path: escapeHtml(res.backup_path || "m.db.backup") }),
        detail2: t("engine_purge_done_detail2"),
      });

      // Refrescar contador
      loadEngineMissingSummary(currentRootPath);
      window.dispatchEvent(new CustomEvent("dedupp-usb-mutated"));
    } catch (err) {
      console.error("Error purging Engine DJ:", err);
      enginePurgeProgress.style.display = "none";
      btnConfirmPurgeEngine.disabled = false;
      btnCancelEngine.disabled = false;
      appendLog(t("engine_purge_err_log", { err }), true);
      showNoticeModal({
        title: t("engine_purge_err_title"),
        icon: "❌",
        text: t("engine_purge_err_text", { err: escapeHtml(String(err)) }),
      });
    }
  });
}

// ==========================================================================
// Integración con Rekordbox / Cabina Pioneer (export.pdb)
// ==========================================================================

async function checkRekordboxStatus(rootPath) {
  if (!rootPath) return;
  try {
    const status = await invoke("check_rekordbox_status", { rootDir: rootPath });
    currentRekordboxStatus = status;

    if (status.has_rekordbox) {
      badgeRekordbox.classList.add("active");
      badgeRekordbox.style.cursor = "pointer";
      if (btnRekordboxClean) btnRekordboxClean.style.display = "inline-flex";
      loadRekordboxMissingSummary(rootPath);
    } else {
      badgeRekordbox.classList.remove("active");
      badgeRekordbox.style.cursor = "default";
      if (btnRekordboxClean) btnRekordboxClean.style.display = "none";
      if (rekordboxToolbarCount) rekordboxToolbarCount.style.display = "none";
    }
  } catch (err) {
    console.warn("Error al comprobar estado de Rekordbox:", err);
  }
}

async function loadRekordboxMissingSummary(rootPath) {
  if (!rootPath) return;
  try {
    const missing = await invoke("get_rekordbox_missing_tracks", { rootDir: rootPath });
    currentRekordboxMissingTracks = missing || [];

    if (rekordboxToolbarCount) {
      if (currentRekordboxMissingTracks.length > 0) {
        rekordboxToolbarCount.innerText = currentRekordboxMissingTracks.length > 999 
          ? `${(currentRekordboxMissingTracks.length / 1000).toFixed(1)}k`
          : currentRekordboxMissingTracks.length;
        rekordboxToolbarCount.style.display = "inline-flex";
        btnRekordboxClean.title = t("rekordbox_tip_orphans", { n: currentRekordboxMissingTracks.length.toLocaleString() });
      } else {
        rekordboxToolbarCount.style.display = "none";
        btnRekordboxClean.title = t("rekordbox_tip_clean");
      }
    }
  } catch (err) {
    console.warn("Error leyendo pistas rojas de Rekordbox:", err);
  }
}

async function openRekordboxModal() {
  if (!currentRootPath) return;
  rekordboxModal.style.display = "flex";
  rekordboxDbPathText.innerText = currentRekordboxStatus.pdb_path || "export.pdb";
  rekordboxPurgeProgress.style.display = "none";

  try {
    const status = await invoke("check_rekordbox_status", { rootDir: currentRootPath });
    currentRekordboxStatus = status;
    if (status.is_running) {
      rekordboxRunningAlert.style.display = "flex";
      btnConfirmPurgeRekordbox.disabled = true;
    } else {
      rekordboxRunningAlert.style.display = "none";
      btnConfirmPurgeRekordbox.disabled = false;
    }
    if (rekordboxTotalTracks) {
      rekordboxTotalTracks.innerText = (status.total_tracks || 0).toLocaleString();
    }
  } catch (e) {
    console.warn(e);
  }

  rekordboxTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td">${escapeHtml(t("rekordbox_searching_tracks"))}</td></tr>`;
  rekordboxMissingCount.innerText = "...";
  rekordboxTracksCountLabel.innerText = "...";

  try {
    const missing = await invoke("get_rekordbox_missing_tracks", { rootDir: currentRootPath });
    currentRekordboxMissingTracks = missing || [];
    const count = currentRekordboxMissingTracks.length;

    rekordboxMissingCount.innerText = count.toLocaleString();
    rekordboxTracksCountLabel.innerText = t("modal_tracks_count", { n: count.toLocaleString() });

    if (btnConfirmPurgeRekordboxText) {
      btnConfirmPurgeRekordboxText.innerText = t("btn_clean_collection");
    }

    if (count === 0) {
      rekordboxTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td" style="color: var(--apple-green);">${escapeHtml(t("rekordbox_no_red_tracks"))}</td></tr>`;
      btnConfirmPurgeRekordbox.disabled = true;
      return;
    }

    if (!currentRekordboxStatus.is_running) {
      btnConfirmPurgeRekordbox.disabled = false;
    }

    const previewList = currentRekordboxMissingTracks.slice(0, 250);
    let html = "";
    previewList.forEach(tr => {
      const plBadges = tr.in_playlists && tr.in_playlists.length > 0
        ? tr.in_playlists.map(pl => `<span class="engine-pl-badge">${escapeHtml(pl)}</span>`).join(" ")
        : `<span style="color: #888; font-size: 10.5px;">${escapeHtml(t("modal_only_collection"))}</span>`;

      html += `
        <tr>
          <td>
            <strong class="engine-track-title">${escapeHtml(tr.title || tr.filename || t("common.untitled"))}</strong>
            <span class="engine-track-file">${escapeHtml(tr.filename || tr.pdb_path)}</span>
          </td>
          <td>${escapeHtml(tr.artist || t("common.unknown"))}</td>
          <td>${plBadges}</td>
        </tr>
      `;
    });

    if (count > 250) {
      html += `<tr><td colspan="3" class="engine-empty-td">${escapeHtml(t("modal_more_tracks", { n: count - 250 }))}</td></tr>`;
    }

    rekordboxTracksTbody.innerHTML = html;
  } catch (err) {
    console.error("Error loading Rekordbox tracks:", err);
    rekordboxTracksTbody.innerHTML = `<tr><td colspan="3" class="engine-empty-td" style="color: var(--apple-red);">${escapeHtml(t("modal_read_tracks_err", { err: String(err) }))}</td></tr>`;
  }
}

function closeRekordboxModal() {
  if (rekordboxPurgeProgress && rekordboxPurgeProgress.style.display !== "none") return;
  rekordboxModal.style.display = "none";
}

if (btnRekordboxClean) {
  btnRekordboxClean.addEventListener("click", openRekordboxModal);
}

if (badgeRekordbox) {
  badgeRekordbox.addEventListener("click", () => {
    if (currentRekordboxStatus && currentRekordboxStatus.has_rekordbox) {
      openRekordboxModal();
    }
  });
}

if (btnXRekordbox) btnXRekordbox.addEventListener("click", closeRekordboxModal);
if (btnCancelRekordbox) btnCancelRekordbox.addEventListener("click", closeRekordboxModal);

if (btnRecheckRekordboxRunning) {
  btnRecheckRekordboxRunning.addEventListener("click", async () => {
    btnRecheckRekordboxRunning.innerText = t("btn_checking");
    try {
      const status = await invoke("check_rekordbox_status", { rootDir: currentRootPath });
      currentRekordboxStatus = status;
      if (status.is_running) {
        rekordboxRunningAlert.style.display = "flex";
        btnConfirmPurgeRekordbox.disabled = true;
      } else {
        rekordboxRunningAlert.style.display = "none";
        btnConfirmPurgeRekordbox.disabled = currentRekordboxMissingTracks.length === 0;
      }
    } catch (e) {
      console.warn(e);
    } finally {
      btnRecheckRekordboxRunning.innerText = t("btn_recheck");
    }
  });
}

if (btnConfirmPurgeRekordbox) {
  btnConfirmPurgeRekordbox.addEventListener("click", async () => {
    if (currentRekordboxMissingTracks.length === 0) return;

    const status = await invoke("check_rekordbox_status", { rootDir: currentRootPath });
    if (status.is_running) {
      rekordboxRunningAlert.style.display = "flex";
      btnConfirmPurgeRekordbox.disabled = true;
      return;
    }

    const count = currentRekordboxMissingTracks.length;
    btnConfirmPurgeRekordbox.disabled = true;
    btnCancelRekordbox.disabled = true;
    rekordboxPurgeProgress.style.display = "block";
    rekordboxPurgeBar.style.width = "40%";
    rekordboxPurgePct.innerText = t("modal_purging_short");
    rekordboxPurgeCount.innerText = t("rekordbox_purging_count", { n: count.toLocaleString() });

    try {
      appendLog(t("rekordbox_purge_start_log", { n: count, path: currentRootPath }), true);
      const res = await invoke("purge_rekordbox_missing_tracks", {
        rootDir: currentRootPath,
        trackIds: null,
        lang: getResolvedLang(),
      });

      rekordboxPurgeBar.style.width = "100%";
      rekordboxPurgePct.innerText = "100%";

      // Reproducir sonido de confirmación
      playDedupeSound();

      appendLog(t("rekordbox_purge_done_log", { n: res.purged_count, backup: res.backup_path }), true);

      closeRekordboxModal();
      rekordboxPurgeProgress.style.display = "none";
      btnConfirmPurgeRekordbox.disabled = false;
      btnCancelRekordbox.disabled = false;

      showNoticeModal({
        title: t("rekordbox_purge_done_title"),
        icon: "🎉",
        text: t("rekordbox_purge_done_text", { n: res.purged_count.toLocaleString() }),
        detail1: t("modal_backup_saved_at", { path: escapeHtml(res.backup_path || "export.pdb.backup") }),
        detail2: t("rekordbox_purge_done_detail2"),
      });

      // Refrescar contador
      loadRekordboxMissingSummary(currentRootPath);
      window.dispatchEvent(new CustomEvent("dedupp-usb-mutated"));
    } catch (err) {
      console.error("Error purging Rekordbox:", err);
      rekordboxPurgeProgress.style.display = "none";
      btnConfirmPurgeRekordbox.disabled = false;
      btnCancelRekordbox.disabled = false;
      appendLog(t("rekordbox_purge_err_log", { err }), true);
      showNoticeModal({
        title: t("rekordbox_purge_err_title"),
        icon: "❌",
        text: t("rekordbox_purge_err_text", { err: escapeHtml(String(err)) }),
      });
    }
  });
}

// ==========================================================================
// Auto-Updater Integrado vía GitHub Releases
// ==========================================================================
let latestUpdateInfo = null;
let isCheckingUpdate = false;
let isInstallingUpdate = false;

async function refreshInstalledAppVersion() {
  try {
    const ver = await invoke("get_app_version_cmd");
    if (ver && settingCurrentVersionEl) {
      settingCurrentVersionEl.textContent = `v${String(ver).replace(/^v/i, "")}`;
    }
  } catch (_) {}
}

function renderUpdateCheckUi(info, silent = false) {
  latestUpdateInfo = info || null;
  if (!info) return;

  if (settingCurrentVersionEl && info.currentVersion) {
    settingCurrentVersionEl.textContent = `v${info.currentVersion}`;
  }

  const available = Boolean(info.updateAvailable);
  if (settingsUpdateDot) settingsUpdateDot.hidden = !available;
  if (btnUpdateAvailable) {
    btnUpdateAvailable.hidden = !available;
    if (btnUpdateAvailableText) {
      btnUpdateAvailableText.textContent = `v${info.latestVersion}`;
    }
  }
  if (btnOpenReleaseUrl) {
    btnOpenReleaseUrl.hidden = !info.releaseUrl;
  }

  if (available) {
    if (updateStatusBox) {
      updateStatusBox.classList.remove("is-error");
      updateStatusBox.classList.add("is-available");
    }
    if (updateStatusText) {
      const sizeMb = info.assetSize > 0 ? ` (${(info.assetSize / (1024 * 1024)).toFixed(1)} MB)` : "";
      const notesSnippet = info.releaseNotes
        ? `<br><span class="studio-muted">${escapeHtml(info.releaseNotes.trim().slice(0, 180))}${info.releaseNotes.length > 180 ? "…" : ""}</span>`
        : "";
      updateStatusText.innerHTML = t("update_available_html", {
        latest: escapeHtml(info.latestVersion),
        size: sizeMb,
        current: escapeHtml(info.currentVersion),
        notes: notesSnippet,
      });
    }
    if (btnInstallUpdate) {
      btnInstallUpdate.hidden = false;
      btnInstallUpdate.disabled = !info.canAutoInstall || isInstallingUpdate;
      btnInstallUpdate.innerText = `${t("btn_install_update")} (v${info.latestVersion})`;
    }
    if (updateNotifyBanner) {
      if (updateBannerVersion) updateBannerVersion.textContent = `v${info.latestVersion}`;
      if (updateBannerText) {
        updateBannerText.textContent = t("update_banner_available", {
          latest: info.latestVersion,
          current: info.currentVersion,
        });
      }
      updateNotifyBanner.hidden = false;
    }
    if (silent) {
      appendLog(t("update_available_log", { latest: info.latestVersion }));
    }
  } else {
    if (updateStatusBox) {
      updateStatusBox.classList.remove("is-available", "is-error");
    }
    if (updateStatusText) {
      updateStatusText.textContent = t("update_up_to_date", { ver: info.currentVersion });
    }
    if (btnInstallUpdate) btnInstallUpdate.hidden = true;
    if (updateNotifyBanner) updateNotifyBanner.hidden = true;
  }
}

async function checkForAppUpdate(silent = false) {
  if (isCheckingUpdate || isInstallingUpdate) return;
  isCheckingUpdate = true;
  if (btnCheckUpdate) btnCheckUpdate.disabled = true;
  if (!silent && updateStatusBox && updateStatusText) {
    updateStatusBox.classList.remove("is-available", "is-error");
    updateStatusText.textContent = t("update_checking");
  }

  try {
    const info = await invoke("check_app_update_cmd", { lang: getResolvedLang() });
    renderUpdateCheckUi(info, silent);
  } catch (err) {
    if (!silent) {
      if (updateStatusBox) {
        updateStatusBox.classList.remove("is-available");
        updateStatusBox.classList.add("is-error");
      }
      if (updateStatusText) {
        updateStatusText.textContent = `⚠️ ${String(err || t("update_check_err"))}`;
      }
    }
  } finally {
    isCheckingUpdate = false;
    if (btnCheckUpdate) btnCheckUpdate.disabled = false;
  }
}

function handleAppUpdateProgress(payload) {
  if (!payload || !updateProgressWrap) return;
  updateProgressWrap.hidden = false;
  if (updateDownloadProgress) {
    if (payload.stage === "checking" || payload.stage === "installing" || payload.stage === "restarting") {
      updateDownloadProgress.removeAttribute("value");
    } else {
      updateDownloadProgress.max = 100;
      updateDownloadProgress.value = Math.min(100, Math.max(0, Number(payload.pct) || 0));
    }
  }
  if (updateProgressText) {
    let extra = "";
    if (payload.stage === "downloading" && payload.totalBytes > 0) {
      const doneMb = (payload.downloadedBytes / (1024 * 1024)).toFixed(1);
      const totMb = (payload.totalBytes / (1024 * 1024)).toFixed(1);
      extra = ` · ${doneMb} / ${totMb} MB`;
    }
    updateProgressText.textContent = `${payload.message || ""}${extra}`;
  }
}

async function installPendingAppUpdate() {
  if (isInstallingUpdate) return;
  if (settingsModal && settingsModal.style.display === "none") {
    openSettingsModal();
    document.getElementById("settings-update-section")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }
  isInstallingUpdate = true;
  if (btnInstallUpdate) btnInstallUpdate.disabled = true;
  if (btnCheckUpdate) btnCheckUpdate.disabled = true;
  if (btnBannerUpdateNow) btnBannerUpdateNow.disabled = true;
  if (updateProgressWrap) updateProgressWrap.hidden = false;
  if (updateDownloadProgress) updateDownloadProgress.removeAttribute("value");
  if (updateProgressText) updateProgressText.textContent = t("update_downloading");

  try {
    const resMsg = await invoke("install_app_update_cmd", { lang: getResolvedLang() });
    if (updateStatusBox) {
      updateStatusBox.classList.remove("is-error");
      updateStatusBox.classList.add("is-available");
    }
    if (updateStatusText) updateStatusText.textContent = `✅ ${resMsg}`;
  } catch (err) {
    if (updateStatusBox) {
      updateStatusBox.classList.remove("is-available");
      updateStatusBox.classList.add("is-error");
    }
    if (updateStatusText) updateStatusText.textContent = `❌ ${String(err || t("update_install_err"))}`;
    if (updateProgressWrap) updateProgressWrap.hidden = true;
    isInstallingUpdate = false;
    if (btnInstallUpdate) btnInstallUpdate.disabled = false;
    if (btnCheckUpdate) btnCheckUpdate.disabled = false;
    if (btnBannerUpdateNow) btnBannerUpdateNow.disabled = false;
  }
}

if (btnCheckUpdate) {
  btnCheckUpdate.addEventListener("click", () => checkForAppUpdate(false));
}
if (btnInstallUpdate) {
  btnInstallUpdate.addEventListener("click", installPendingAppUpdate);
}
if (btnBannerUpdateNow) {
  btnBannerUpdateNow.addEventListener("click", installPendingAppUpdate);
}
if (btnBannerDismiss) {
  btnBannerDismiss.addEventListener("click", () => {
    if (updateNotifyBanner) updateNotifyBanner.hidden = true;
  });
}
if (btnUpdateAvailable) {
  btnUpdateAvailable.addEventListener("click", () => {
    openSettingsModal();
    document.getElementById("settings-update-section")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  });
}
if (btnOpenReleaseUrl) {
  btnOpenReleaseUrl.addEventListener("click", () => {
    const targetUrl = latestUpdateInfo?.releaseUrl || "https://github.com/dromangdev/dedupp/releases";
    invoke("open_external_url_cmd", { url: targetUrl }).catch(() => {});
  });
}

// Inicialización automática y escucha de eventos de Tauri
async function initApp() {
  loadSettingsFromStorage();
  let attempts = 20;
  while (attempts > 0) {
    if ((window.__TAURI__ && window.__TAURI__.core) || window.__TAURI_INTERNALS__) {
      break;
    }
    await new Promise(r => setTimeout(r, 50));
    attempts--;
  }

  // Configurar escucha de eventos de progreso en tiempo real
  if (window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === "function") {
    try {
      await window.__TAURI__.event.listen("scan-progress", (event) => {
        handleScanProgress(event.payload);
      });
      await window.__TAURI__.event.listen("action-progress", (event) => {
        handleActionProgress(event.payload);
      });
      await window.__TAURI__.event.listen("app-update-progress", (event) => {
        handleAppUpdateProgress(event.payload);
      });
    } catch (e) {
      console.warn("No se pudo registrar listener:", e);
    }
  }

  await refreshInstalledAppVersion();
  await loadDrives();
  initWindowDragging();

  if (soundSettings.autoUpdateCheck !== false) {
    setTimeout(() => {
      checkForAppUpdate(true);
    }, 1800);
  }
}

// Soporte de arrastre de ventana nativo y detección de plataforma (macOS / Windows / Linux / Android)
function initWindowDragging() {
  const isAndroid = navigator.userAgent.includes("Android");
  const isWindows = !isAndroid && (navigator.userAgent.includes("Windows") || (navigator.platform && navigator.platform.includes("Win")));
  const isLinux = !isAndroid && navigator.userAgent.includes("Linux");
  const platformCls = isAndroid ? "platform-android" : isWindows ? "platform-windows" : isLinux ? "platform-linux" : "platform-mac";
  document.documentElement.classList.add(platformCls);
  document.body.classList.add(platformCls);

  if (isAndroid) return;

  const topHeader = document.querySelector(".top-header");
  if (!topHeader) return;

  topHeader.addEventListener("mousedown", async (e) => {
    // Solo botón izquierdo del ratón
    if (e.button !== 0) return;

    // Ignorar si se hace clic en botones, selectores u otros elementos interactivos
    if (e.target.closest("button, select, input, a, .mac-segment, .mac-toolbar-btn, .modal-close-btn, [data-tauri-drag-region='false']")) {
      return;
    }

    // En doble clic, alternar maximizado nativo
    if (e.detail === 2) {
      if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
        try {
          await window.__TAURI_INTERNALS__.invoke("plugin:window|internal_toggle_maximize");
        } catch (_) {}
      }
      return;
    }

    // Iniciar arrastre programático garantizado en macOS
    try {
      if (window.__TAURI__ && window.__TAURI__.window && typeof window.__TAURI__.window.getCurrentWindow === "function") {
        const appWin = window.__TAURI__.window.getCurrentWindow();
        if (appWin && typeof appWin.startDragging === "function") {
          await appWin.startDragging();
          return;
        }
      }
      if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
        await window.__TAURI_INTERNALS__.invoke("plugin:window|start_dragging");
      }
    } catch (err) {
      console.debug("startDragging:", err);
    }
  });
}

window.DeduppBridge = {
  invoke,
  getCurrentRootPath: () => currentRootPath,
  setRootPath: (nextPath) => {
    if (!nextPath) return;
    currentRootPath = nextPath;
    if (driveSelect && [...driveSelect.options].some((o) => o.value === nextPath)) {
      driveSelect.value = nextPath;
    }
    if (currentPathText) currentPathText.innerText = nextPath;
    updateStorageWidget(nextPath);
    checkEngineDjStatus(nextPath);
    checkRekordboxStatus(nextPath);
  },
  getCurrentLang: () => getResolvedLang(),
  getAutoCueSuffix: () =>
    soundSettings && soundSettings.autoCueSuffix !== undefined
      ? String(soundSettings.autoCueSuffix).trim()
      : "IA",
  t,
  appendLog,
  playDedupeSound,
  escapeHtml,
  refreshCurrentUsb: () => {
    if (currentRootPath) {
      updateStorageWidget(currentRootPath);
      checkEngineDjStatus(currentRootPath);
      checkRekordboxStatus(currentRootPath);
    }
  },
};

window.addEventListener("DOMContentLoaded", initApp);
