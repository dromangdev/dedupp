//! Pre-Flight Cabina: Auditoría completa de USB DJ antes de salir al bolo.
//! Verifica sistema de archivos (Linux/macOS/Windows), compatibilidad por hardware
//! (CDJ-2000NXS2, CDJ-3000, Denon Prime, Portátil), integridad real de decodificación (`symphonia`),
//! calidad acústica FFT (`acoustic`), presencia USBANLZ, peso de carátulas, salud de bases DJ
//! y reparación/conversión segura a WAV 24-bit/48kHz compatible con cabina.

use crate::acoustic::{
    analyze_acoustic_quality, analyze_acoustic_quality_fast, AcousticQualityReport, AcousticVerdict,
};
use crate::audio::{read_extended_audio_tags, write_basic_audio_tags, write_preserved_dj_tags};
use crate::safe_actions::DiskSpaceInfo;
use chrono::Local;
use dj_libraries::engine_dj::EngineDjDatabase;
use dj_libraries::m3u8::parse_m3u8;
use dj_libraries::rekordbox::RekordboxPdbDatabase;
use dj_libraries::rekordbox_pdb_codec::parse_rekordbox_pdb;
use dj_libraries::serato::parse_serato_crate;
use dj_libraries::utils::{
    ensure_usb_relative_path, is_audio_filename, parse_artist_title_from_filename,
};
use dj_libraries::DetectedLibraries;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use walkdir::WalkDir;

const MAX_SAFE_ARTWORK_BYTES: usize = 1_500_000; // ~1.5 MB threshold before CDJ artwork slowdown

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreflightLang {
    #[default]
    Es,
    En,
    Fr,
}

impl PreflightLang {
    pub fn from_opt(s: Option<&str>) -> Self {
        match s.unwrap_or("es").trim().to_ascii_lowercase().as_str() {
            "en" => Self::En,
            "fr" => Self::Fr,
            _ => Self::Es,
        }
    }

    #[inline]
    fn tr(self, es: &str, en: &str, fr: &str) -> String {
        match self {
            Self::Es => es.to_string(),
            Self::En => en.to_string(),
            Self::Fr => fr.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CabinaHardwareProfile {
    #[serde(rename = "cdj-2000nxs2", alias = "cdj2000-nxs2")]
    Cdj2000Nxs2,
    #[serde(rename = "cdj-3000", alias = "cdj3000")]
    Cdj3000,
    #[serde(rename = "denon-prime")]
    DenonPrime,
    #[serde(rename = "serato-laptop")]
    SeratoLaptop,
}

impl Default for CabinaHardwareProfile {
    fn default() -> Self {
        Self::Cdj2000Nxs2
    }
}

impl CabinaHardwareProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cdj2000Nxs2 => "CDJ-2000NXS2 / XDJ-RX2 / XDJ-XZ",
            Self::Cdj3000 => "CDJ-3000 / Opus-Quad / XDJ-AZ",
            Self::DenonPrime => "Denon Prime 4 / SC6000 (Engine OS)",
            Self::SeratoLaptop => "Serato / Traktor / Laptop",
        }
    }

    pub fn max_sample_rate_hz(self) -> u32 {
        match self {
            Self::Cdj2000Nxs2 => 48_000,
            Self::Cdj3000 => 96_000,
            Self::DenonPrime => 192_000,
            Self::SeratoLaptop => 384_000,
        }
    }

    pub fn max_bit_depth(self) -> u8 {
        match self {
            Self::Cdj2000Nxs2 | Self::Cdj3000 | Self::DenonPrime => 24,
            Self::SeratoLaptop => 32,
        }
    }

    pub fn supports_exfat(self) -> bool {
        !matches!(self, Self::Cdj2000Nxs2)
    }

    pub fn supports_codec(self, ext: &str) -> bool {
        let lower = ext.to_ascii_lowercase();
        match self {
            Self::Cdj2000Nxs2 | Self::Cdj3000 => matches!(
                lower.as_str(),
                "mp3" | "wav" | "aif" | "aiff" | "flac" | "alac" | "m4a" | "aac"
            ),
            Self::DenonPrime => matches!(
                lower.as_str(),
                "mp3" | "wav" | "aif" | "aiff" | "flac" | "alac" | "m4a" | "aac" | "ogg"
            ),
            Self::SeratoLaptop => matches!(
                lower.as_str(),
                "mp3" | "wav" | "aif" | "aiff" | "flac" | "alac" | "m4a" | "aac" | "ogg" | "opus"
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueSeverity {
    Ok = 0,
    Info = 1,
    Warning = 2,
    Critical = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IssueCategory {
    HardwareCodec,
    CorruptAudio,
    AcousticQuality,
    LoudnessOutlier,
    MetadataMissing,
    FilenamePath,
    DatabaseHealth,
    Filesystem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesystemInfo {
    pub fs_type: String,
    pub raw_fs_name: String,
    pub compatible_with_profile: bool,
    pub severity: IssueSeverity,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DjDbHealthReport {
    pub has_rekordbox_pdb: bool,
    pub rekordbox_total_tracks: usize,
    pub rekordbox_missing_count: usize,
    pub rekordbox_sample_missing: Vec<String>,
    pub has_rekordbox_xml: bool,
    pub has_engine_dj: bool,
    pub engine_total_tracks: usize,
    pub engine_missing_count: usize,
    pub engine_sample_missing: Vec<String>,
    pub has_serato: bool,
    pub has_traktor: bool,
    pub junk_files_count: usize,
    pub junk_files_bytes: u64,
    pub junk_file_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightTrackIssue {
    pub category: IssueCategory,
    pub severity: IssueSeverity,
    pub code: String,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightTrackReport {
    pub path: PathBuf,
    pub rel_path: String,
    pub filename: String,
    pub extension: String,
    pub file_size_bytes: u64,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub bit_depth: Option<u8>,
    pub duration_seconds: f64,
    pub is_lossless: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub bpm: Option<f64>,
    pub musical_key: Option<String>,
    pub has_artwork: bool,
    pub artwork_bytes: usize,
    pub decode_ok: bool,
    pub acoustic: Option<AcousticQualityReport>,
    pub overall_severity: IssueSeverity,
    pub issues: Vec<PreflightTrackIssue>,
    pub suggested_artist: Option<String>,
    pub suggested_title: Option<String>,
    pub can_convert_cdj_wav: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightProgress {
    pub current: usize,
    pub total: usize,
    pub stage: String,
    pub current_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightOptions {
    pub profile: CabinaHardwareProfile,
    pub run_acoustic: bool,
    pub target_paths: Option<Vec<PathBuf>>,
    pub scope_label: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

impl Default for PreflightOptions {
    fn default() -> Self {
        Self {
            profile: CabinaHardwareProfile::Cdj2000Nxs2,
            run_acoustic: true,
            target_paths: None,
            scope_label: None,
            lang: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub root_path: PathBuf,
    pub profile: CabinaHardwareProfile,
    pub profile_label: String,
    pub scope_label: String,
    pub filesystem: FilesystemInfo,
    pub disk_space: Option<DiskSpaceInfo>,
    pub db_health: DjDbHealthReport,
    pub total_tracks_checked: usize,
    pub ready_tracks_count: usize,
    pub critical_tracks_count: usize,
    pub warning_tracks_count: usize,
    pub info_tracks_count: usize,
    pub acoustic_defects_count: usize,
    pub metadata_issues_count: usize,
    pub fixable_tags_count: usize,
    pub convertable_audio_count: usize,
    pub median_rms_db: Option<f32>,
    pub readiness_score: u8,
    pub verdict: String,
    pub tracks: Vec<PreflightTrackReport>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightTagFix {
    pub path: PathBuf,
    pub artist: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightFixResult {
    pub fixed_count: usize,
    pub failed_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightConvertResult {
    pub converted_count: usize,
    pub failed_count: usize,
    pub backup_dir: Option<String>,
    pub output_paths: Vec<PathBuf>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JunkCleanResult {
    pub removed_count: usize,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightScopePlaylist {
    pub id: String,
    pub name: String,
    pub source: String,
    pub track_count: usize,
    pub track_paths: Vec<PathBuf>,
}

#[derive(Clone, Default)]
struct DbTrackMeta {
    title: Option<String>,
    artist: Option<String>,
    bpm: Option<f64>,
    musical_key: Option<String>,
    analyze_path: Option<String>,
    in_rekordbox: bool,
    in_engine: bool,
}

const IGNORED_DIRS: &[&str] = &[
    ".trashes",
    ".spotlight-v100",
    ".fseventsd",
    "__macosx",
    "system volume information",
    "$recycle.bin",
    "_dj_usb_sync_backup",
    "_dedupp_quarantine",
    ".dedupp_quarantine",
    "lost.dir",
];

fn normalize_fs_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "vfat" | "msdos" | "msdosfs" | "fat32" | "fat16" | "fat" => "FAT32".to_string(),
        "exfat" => "exFAT".to_string(),
        "ntfs" | "ntfs3" | "fuseblk" | "ufsd_ntfs" => "NTFS".to_string(),
        "hfs" | "hfs+" | "hfsplus" => "HFS+".to_string(),
        "apfs" => "APFS".to_string(),
        "ext4" | "ext3" | "ext2" => lower.to_ascii_uppercase(),
        "btrfs" => "Btrfs".to_string(),
        "xfs" => "XFS".to_string(),
        "refs" => "ReFS".to_string(),
        "tmpfs" | "overlay" | "zfs" => lower,
        "" => "Unknown".to_string(),
        _ => raw.to_string(),
    }
}

/// Detects filesystem type (`FAT32`, `exFAT`, `NTFS`, `HFS+`, `APFS`, `ext4`, etc.) for `path`.
pub fn detect_usb_filesystem(path: &Path, profile: CabinaHardwareProfile) -> FilesystemInfo {
    detect_usb_filesystem_with_lang(path, profile, PreflightLang::Es)
}

pub fn detect_usb_filesystem_with_lang(
    path: &Path,
    profile: CabinaHardwareProfile,
    lang: PreflightLang,
) -> FilesystemInfo {
    let (fs_type, raw_fs_name) = probe_filesystem_type(path);
    evaluate_filesystem_compatibility_with_lang(&fs_type, &raw_fs_name, profile, lang)
}

pub fn evaluate_filesystem_compatibility(
    fs_type: &str,
    raw_fs_name: &str,
    profile: CabinaHardwareProfile,
) -> FilesystemInfo {
    evaluate_filesystem_compatibility_with_lang(fs_type, raw_fs_name, profile, PreflightLang::Es)
}

pub fn evaluate_filesystem_compatibility_with_lang(
    fs_type: &str,
    raw_fs_name: &str,
    profile: CabinaHardwareProfile,
    lang: PreflightLang,
) -> FilesystemInfo {
    let fs_upper = fs_type.to_ascii_uppercase();
    let prof_lbl = profile.label();
    let (compatible, severity, message) = match fs_upper.as_str() {
        "FAT32" => (
            true,
            IssueSeverity::Ok,
            lang.tr(
                "FAT32: 100% compatible con todas las cabinas Pioneer, Denon y ordenadores (máx. 4 GB/archivo).",
                "FAT32: 100% compatible with all Pioneer, Denon booths and computers (max 4 GB/file).",
                "FAT32 : 100 % compatible avec toutes les régies Pioneer, Denon et ordinateurs (max 4 Go/fichier).",
            ),
        ),
        "EXFAT" => {
            if profile.supports_exfat() {
                (
                    true,
                    IssueSeverity::Ok,
                    match lang {
                        PreflightLang::Es => format!("exFAT compatible con {prof_lbl}."),
                        PreflightLang::En => format!("exFAT is compatible with {prof_lbl}."),
                        PreflightLang::Fr => format!("exFAT est compatible avec {prof_lbl}."),
                    },
                )
            } else {
                (
                    false,
                    IssueSeverity::Critical,
                    lang.tr(
                        "exFAT NO es compatible con CDJ-2000NXS2 / XDJ-RX2 antiguos: el reproductor no montará este USB. Formatea en FAT32.",
                        "exFAT is NOT compatible with older CDJ-2000NXS2 / XDJ-RX2 players: the deck will fail to mount this USB. Format as FAT32.",
                        "exFAT N'EST PAS compatible avec les anciens CDJ-2000NXS2 / XDJ-RX2 : la platine ne montera pas la clé USB. Formatez en FAT32.",
                    ),
                )
            }
        }
        "HFS+" => match profile {
            CabinaHardwareProfile::Cdj2000Nxs2 | CabinaHardwareProfile::Cdj3000 => (
                true,
                IssueSeverity::Ok,
                lang.tr(
                    "HFS+ (Mac OS Plus) compatible con cabinas Pioneer CDJ/XDJ.",
                    "HFS+ (Mac OS Extended) is compatible with Pioneer CDJ/XDJ players.",
                    "HFS+ (Mac OS étendu) compatible avec les régies Pioneer CDJ/XDJ.",
                ),
            ),
            CabinaHardwareProfile::DenonPrime => (
                false,
                IssueSeverity::Warning,
                lang.tr(
                    "HFS+ tiene compatibilidad limitada en equipos Engine OS autónomos; usa FAT32 o exFAT.",
                    "HFS+ has limited support on standalone Engine OS hardware; use FAT32 or exFAT.",
                    "HFS+ a une compatibilité limitée sur Engine OS autonome ; utilisez FAT32 ou exFAT.",
                ),
            ),
            CabinaHardwareProfile::SeratoLaptop => (
                true,
                IssueSeverity::Info,
                lang.tr(
                    "HFS+: funciona en macOS, pero requiere utilidades en Windows.",
                    "HFS+: works natively on macOS, requires third-party drivers on Windows.",
                    "HFS+ : fonctionne sur macOS, nécessite un pilote tiers sur Windows.",
                ),
            ),
        },
        "NTFS" => match profile {
            CabinaHardwareProfile::SeratoLaptop => (
                true,
                IssueSeverity::Warning,
                lang.tr(
                    "NTFS: funciona en Windows, pero es de solo lectura en macOS.",
                    "NTFS: works on Windows, but is read-only on macOS.",
                    "NTFS : fonctionne sur Windows, mais est en lecture seule sur macOS.",
                ),
            ),
            _ => (
                false,
                IssueSeverity::Critical,
                match lang {
                    PreflightLang::Es => format!("NTFS NO es compatible con {prof_lbl}. Usa FAT32 (o exFAT si tu cabina lo soporta)."),
                    PreflightLang::En => format!("NTFS is NOT compatible with {prof_lbl}. Use FAT32 (or exFAT if your hardware supports it)."),
                    PreflightLang::Fr => format!("NTFS N'EST PAS compatible avec {prof_lbl}. Utilisez FAT32 (ou exFAT si supporté)."),
                },
            ),
        },
        "APFS" | "EXT4" | "EXT3" | "EXT2" | "BTRFS" | "XFS" | "REFS" => match profile {
            CabinaHardwareProfile::SeratoLaptop => (
                true,
                IssueSeverity::Ok,
                match lang {
                    PreflightLang::Es => format!("Sistema de archivos {fs_type} apto para ordenador/portátil."),
                    PreflightLang::En => format!("{fs_type} filesystem ready for laptop DJ software."),
                    PreflightLang::Fr => format!("Système de fichiers {fs_type} prêt pour ordinateur."),
                },
            ),
            _ => (
                false,
                IssueSeverity::Critical,
                match lang {
                    PreflightLang::Es => format!("{fs_type} NO funciona en hardware autónomo {prof_lbl}. Usa FAT32 (universal)."),
                    PreflightLang::En => format!("{fs_type} does NOT work on standalone hardware ({prof_lbl}). Use FAT32."),
                    PreflightLang::Fr => format!("{fs_type} NE FONCTIONNE PAS sur matériel autonome ({prof_lbl}). Utilisez FAT32."),
                },
            ),
        },
        _ => (
            true,
            IssueSeverity::Info,
            match lang {
                PreflightLang::Es => format!("Sistema de archivos detectado: {fs_type}."),
                PreflightLang::En => format!("Detected filesystem: {fs_type}."),
                PreflightLang::Fr => format!("Système de fichiers détecté : {fs_type}."),
            },
        ),
    };

    FilesystemInfo {
        fs_type: fs_type.to_string(),
        raw_fs_name: raw_fs_name.to_string(),
        compatible_with_profile: compatible,
        severity,
        message,
    }
}

fn probe_filesystem_type(path: &Path) -> (String, String) {
    #[cfg(target_os = "linux")]
    {
        if let Some((norm, raw)) = probe_linux_proc_mounts(path) {
            return (norm, raw);
        }
        if let Some((norm, raw)) = probe_unix_statfs(path) {
            return (norm, raw);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some((norm, raw)) = probe_unix_statfs(path) {
            return (norm, raw);
        }
    }

    #[cfg(target_os = "android")]
    {
        if let Some((norm, raw)) = probe_unix_statfs(path) {
            return (norm, raw);
        }
    }

    #[cfg(windows)]
    {
        if let Some((norm, raw)) = probe_windows_fs(path) {
            return (norm, raw);
        }
    }

    ("Unknown".to_string(), String::new())
}

#[cfg(windows)]
fn probe_windows_fs(path: &Path) -> Option<(String, String)> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Component;

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root_str = match canonical.components().next() {
        Some(Component::Prefix(prefix)) => {
            let p_str = prefix.as_os_str().to_string_lossy();
            let clean = p_str.strip_prefix(r"\\?\").unwrap_or(&p_str);
            if clean.ends_with('\\') {
                clean.to_string()
            } else {
                format!("{clean}\\")
            }
        }
        _ => "C:\\".to_string(),
    };

    let mut wide_root: Vec<u16> = std::ffi::OsStr::new(&root_str).encode_wide().collect();
    wide_root.push(0);

    let mut fs_buf = [0u16; 64];

    extern "system" {
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }

    let ok = unsafe {
        GetVolumeInformationW(
            wide_root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };

    if ok != 0 {
        let end = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
        let raw = String::from_utf16_lossy(&fs_buf[..end]).trim().to_string();
        if !raw.is_empty() {
            return Some((normalize_fs_name(&raw), raw));
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn probe_linux_proc_mounts(path: &Path) -> Option<(String, String)> {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mounts = fs::read_to_string("/proc/mounts").ok()?;
    let mut best_len = 0usize;
    let mut best_fs: Option<String> = None;

    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let _dev = parts.next()?;
        let raw_mp = parts.next()?;
        let fs_type = parts.next()?;
        let mp_unescaped = raw_mp.replace("\\040", " ");
        let mp_path = Path::new(&mp_unescaped);
        if canonical.starts_with(mp_path) {
            let len = mp_unescaped.len();
            if len >= best_len {
                best_len = len;
                best_fs = Some(fs_type.to_string());
            }
        }
    }

    best_fs.map(|raw| (normalize_fs_name(&raw), raw))
}

#[cfg(unix)]
fn probe_unix_statfs(path: &Path) -> Option<(String, String)> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let target = if path.exists() {
        path.to_path_buf()
    } else {
        path.parent()?.to_path_buf()
    };
    let c_path = CString::new(target.as_os_str().as_bytes()).ok()?;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        let mut buf: libc::statfs = std::mem::zeroed();
        if libc::statfs(c_path.as_ptr(), &mut buf) == 0 {
            let magic = buf.f_type as u64;
            let raw = match magic {
                0x4d44 => "vfat",
                0x2011_bab0 => "exfat",
                0x5346_544e | 0x7366_746e => "ntfs",
                0xef53 => "ext4",
                0x9123_683e => "btrfs",
                0x5846_5342 => "xfs",
                _ => return None,
            };
            return Some((normalize_fs_name(raw), raw.to_string()));
        }
    }

    #[cfg(target_os = "macos")]
    unsafe {
        use std::ffi::CStr;
        let mut buf: libc::statfs = std::mem::zeroed();
        if libc::statfs(c_path.as_ptr(), &mut buf) == 0 {
            let raw = CStr::from_ptr(buf.f_fstypename.as_ptr())
                .to_string_lossy()
                .to_string();
            return Some((normalize_fs_name(&raw), raw));
        }
    }

    None
}

fn verify_audio_decodes(path: &Path) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let Ok(mut format) =
        symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
    else {
        return false;
    };
    let Some(track) = format.default_track(TrackType::Audio) else {
        return false;
    };
    let track_id = track.id;
    let Some(audio_params) = track.codec_params.as_ref().and_then(|c| c.audio()) else {
        return false;
    };
    let Ok(mut decoder) =
        symphonia::default::get_codecs().make_audio_decoder(audio_params, &AudioDecoderOptions::default())
    else {
        return false;
    };

    for _ in 0..16 {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) | Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(_) => return true,
            Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => return false,
        }
    }
    false
}

fn should_ignore_rel(rel_lower: &str) -> bool {
    let mut parts = rel_lower.split('/');
    let first = parts.next().unwrap_or("");
    if IGNORED_DIRS.contains(&first) {
        return true;
    }
    rel_lower.split('/').any(|seg| IGNORED_DIRS.contains(&seg))
}

fn is_junk_filename(name: &str) -> bool {
    name.starts_with("._")
        || name.eq_ignore_ascii_case(".ds_store")
        || name.eq_ignore_ascii_case("thumbs.db")
}

fn collect_usb_audio_and_junk(
    root: &Path,
    target_paths: Option<&[PathBuf]>,
) -> (Vec<(PathBuf, String, u64)>, usize, u64, Vec<PathBuf>) {
    let mut audio_files = Vec::new();
    let mut junk_count = 0usize;
    let mut junk_bytes = 0u64;
    let mut junk_paths = Vec::new();

    if let Some(targets) = target_paths {
        let mut seen = HashSet::new();
        for p in targets {
            if !p.is_file() || !seen.insert(p.clone()) {
                continue;
            }
            let rel = ensure_usb_relative_path(
                &p.strip_prefix(root)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
            let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            audio_files.push((p.clone(), rel, size));
        }
        return (audio_files, 0, 0, Vec::new());
    }

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            !should_ignore_rel(&rel)
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy();
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

        if is_junk_filename(&name) {
            junk_count += 1;
            junk_bytes += size;
            if junk_paths.len() < 2000 {
                junk_paths.push(path.to_path_buf());
            }
            continue;
        }

        if name.starts_with('.') || !is_audio_filename(&name) {
            continue;
        }

        let rel = ensure_usb_relative_path(
            &path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/"),
        );
        audio_files.push((path.to_path_buf(), rel, size));
    }

    (audio_files, junk_count, junk_bytes, junk_paths)
}

#[allow(clippy::too_many_arguments)]
fn merge_db_record_meta(
    index: &mut HashMap<String, DbTrackMeta>,
    usb_path: &str,
    title: String,
    artist: String,
    bpm: Option<f64>,
    musical_key: Option<String>,
    analyze_path: Option<String>,
    mark_rekordbox: bool,
    mark_engine: bool,
) {
    let key = ensure_usb_relative_path(usb_path).to_ascii_lowercase();
    let entry = index.entry(key).or_default();
    if mark_rekordbox {
        entry.in_rekordbox = true;
    }
    if mark_engine {
        entry.in_engine = true;
    }
    if entry.title.is_none() && !title.trim().is_empty() {
        entry.title = Some(title);
    }
    if entry.artist.is_none() && !artist.trim().is_empty() && artist != "Unknown Artist" {
        entry.artist = Some(artist);
    }
    if entry.bpm.is_none() {
        entry.bpm = bpm.filter(|v| *v > 0.0);
    }
    if entry.musical_key.is_none() {
        entry.musical_key = musical_key.filter(|k| !k.trim().is_empty());
    }
    if entry.analyze_path.is_none() {
        entry.analyze_path = analyze_path.filter(|s| !s.trim().is_empty());
    }
}

fn detect_library_root(root: &Path, libs: &DetectedLibraries) -> PathBuf {
    if let Some(rb_dir) = libs.rekordbox_dir.as_ref() {
        let mut p = rb_dir.as_path();
        if p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("rekordbox"))
        {
            if let Some(par) = p.parent() {
                p = par;
            }
        }
        if p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("pioneer"))
        {
            if let Some(par) = p.parent() {
                return par.to_path_buf();
            }
        }
    }
    if let Some(eng_db) = libs.engine_dj_db_path.as_ref() {
        let mut p = eng_db.parent().unwrap_or(root);
        if p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("database2"))
        {
            if let Some(par) = p.parent() {
                p = par;
            }
        }
        if p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("engine library"))
        {
            if let Some(par) = p.parent() {
                return par.to_path_buf();
            }
        }
    }
    root.to_path_buf()
}

fn load_db_index_and_health(
    root: &Path,
) -> (DjDbHealthReport, HashMap<String, DbTrackMeta>, PathBuf) {
    let mut health = DjDbHealthReport::default();
    let mut index: HashMap<String, DbTrackMeta> = HashMap::new();
    let libs = DetectedLibraries::detect_in_root(root);
    let db_root = detect_library_root(root, &libs);

    health.has_rekordbox_xml = libs.rekordbox_xml.as_ref().is_some_and(|p| p.is_file());
    health.has_serato = libs.has_serato;
    health.has_traktor = db_root.join("Traktor").join("collection.nml").is_file()
        || db_root.join("collection.nml").is_file();

    if let Some(rb_dir) = libs.rekordbox_dir.as_ref() {
        let pdb_path = rb_dir.join("export.pdb");
        if pdb_path.is_file() {
            health.has_rekordbox_pdb = true;
            if let Ok(bytes) = fs::read(&pdb_path) {
                if let Ok(parsed) = parse_rekordbox_pdb(&bytes) {
                    health.rekordbox_total_tracks = parsed.tracks.len();
                    for t in parsed.tracks {
                        merge_db_record_meta(
                            &mut index,
                            &t.usb_path,
                            t.title,
                            t.artist,
                            t.bpm,
                            t.musical_key,
                            t.analyze_path,
                            true,
                            false,
                        );
                    }
                }
            }
            if let Some(pdb_db) = RekordboxPdbDatabase::find_in_drive(&db_root) {
                if let Ok(missing) = pdb_db.get_missing_tracks() {
                    health.rekordbox_missing_count = missing.len();
                    health.rekordbox_sample_missing = missing
                        .into_iter()
                        .take(8)
                        .map(|m| {
                            if !m.title.trim().is_empty() {
                                format!("{} — {}", m.artist, m.title)
                            } else {
                                m.pdb_path
                            }
                        })
                        .collect();
                }
            }
        }
    }

    if let Some(eng_db_path) = libs.engine_dj_db_path.as_ref() {
        if eng_db_path.is_file() {
            health.has_engine_dj = true;
            let db_dir = eng_db_path
                .parent()
                .and_then(|p| p.strip_prefix(&db_root).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| "Engine Library/Database2".to_string());
            let engine_db = EngineDjDatabase::new(eng_db_path);
            if let Ok(records) = engine_db.scan_preflight_summary(&db_dir) {
                health.engine_total_tracks = records.len();
                let mut missing_cnt = 0usize;
                let mut missing_samples = Vec::new();
                for t in records {
                    if t.missing_on_disk {
                        missing_cnt += 1;
                        if missing_samples.len() < 8 {
                            let label = if !t.title.trim().is_empty() {
                                format!("{} — {}", t.artist, t.title)
                            } else {
                                t.raw_path.clone()
                            };
                            missing_samples.push(label);
                        }
                    }
                    merge_db_record_meta(
                        &mut index,
                        &t.usb_path,
                        t.title,
                        t.artist,
                        t.bpm,
                        t.musical_key,
                        None,
                        false,
                        true,
                    );
                }
                health.engine_missing_count = missing_cnt;
                health.engine_sample_missing = missing_samples;
            }
        }
    }

    (health, index, db_root)
}

/// Fast playlist list for Pre-Flight scope selector (independent from Studio tab).
pub fn list_usb_preflight_scopes(root_path: &Path) -> Vec<PreflightScopePlaylist> {
    if !root_path.exists() {
        return Vec::new();
    }
    let libs = DetectedLibraries::detect_in_root(root_path);
    let db_root = detect_library_root(root_path, &libs);
    let mut scopes = Vec::new();

    if let Some(rb_dir) = libs.rekordbox_dir.as_ref() {
        let pdb_path = rb_dir.join("export.pdb");
        if pdb_path.is_file() {
            if let Ok(bytes) = fs::read(&pdb_path) {
                if let Ok(parsed) = parse_rekordbox_pdb(&bytes) {
                    let track_map: HashMap<u32, PathBuf> = parsed
                        .tracks
                        .into_iter()
                        .map(|t| {
                            let rel = ensure_usb_relative_path(&t.usb_path);
                            (t.id, db_root.join(&rel))
                        })
                        .collect();
                    for pl in parsed.playlists {
                        let paths: Vec<PathBuf> = pl
                            .track_ids
                            .iter()
                            .filter_map(|tid| track_map.get(tid))
                            .filter(|p| p.is_file())
                            .cloned()
                            .collect();
                        if !paths.is_empty() {
                            scopes.push(PreflightScopePlaylist {
                                id: format!("rb:{}", pl.id),
                                name: pl.name,
                                source: "Rekordbox".to_string(),
                                track_count: paths.len(),
                                track_paths: paths,
                            });
                        }
                    }
                }
            }
        }
    }

    if let Some(eng_db_path) = libs.engine_dj_db_path.as_ref() {
        if eng_db_path.is_file() {
            let db_dir = eng_db_path
                .parent()
                .and_then(|p| p.strip_prefix(&db_root).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| "Engine Library/Database2".to_string());
            let eng = EngineDjDatabase::new(eng_db_path);
            if let Ok(pls) = eng.scan_preflight_playlists(&db_dir) {
                for pl in pls {
                    let paths: Vec<PathBuf> = pl
                        .track_usb_paths
                        .into_iter()
                        .map(|rel| db_root.join(ensure_usb_relative_path(&rel)))
                        .filter(|p| p.is_file())
                        .collect();
                    if !paths.is_empty() {
                        scopes.push(PreflightScopePlaylist {
                            id: format!("eng:{}", pl.id),
                            name: pl.title,
                            source: "Engine DJ".to_string(),
                            track_count: paths.len(),
                            track_paths: paths,
                        });
                    }
                }
            }
        }
    }

    if let Some(serato_dir) = libs.serato_dir.as_ref() {
        let subcrates = serato_dir.join("Subcrates");
        if subcrates.is_dir() {
            if let Ok(entries) = fs::read_dir(&subcrates) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("crate")) {
                        if let Ok(raw_tracks) = parse_serato_crate(&p) {
                            let crate_name = p
                                .file_stem()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "Crate".to_string());
                            let paths: Vec<PathBuf> = raw_tracks
                                .into_iter()
                                .map(|raw| db_root.join(ensure_usb_relative_path(&raw)))
                                .filter(|fp| fp.is_file())
                                .collect();
                            if !paths.is_empty() {
                                scopes.push(PreflightScopePlaylist {
                                    id: format!("ser:{crate_name}"),
                                    name: crate_name,
                                    source: "Serato".to_string(),
                                    track_count: paths.len(),
                                    track_paths: paths,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    let playlists_dir = db_root.join("Playlists");
    if playlists_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&playlists_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("m3u8") || x.eq_ignore_ascii_case("m3u"))
                {
                    if let Ok(content) = fs::read_to_string(&p) {
                        let parsed = parse_m3u8(&content);
                        let paths: Vec<PathBuf> = parsed
                            .tracks
                            .into_iter()
                            .map(|t| db_root.join(ensure_usb_relative_path(&t.path)))
                            .filter(|fp| fp.is_file())
                            .collect();
                        if !paths.is_empty() {
                            let name = p
                                .file_stem()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "M3U8".to_string());
                            scopes.push(PreflightScopePlaylist {
                                id: format!("m3u:{}", name),
                                name,
                                source: "M3U8".to_string(),
                                track_count: paths.len(),
                                track_paths: paths,
                            });
                        }
                    }
                }
            }
        }
    }

    scopes.sort_by(|a, b| a.source.cmp(&b.source).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    scopes
}

fn is_placeholder_artist(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("unknown artist")
        || t.eq_ignore_ascii_case("desconocido")
        || t.eq_ignore_ascii_case("unknown")
        || t.eq_ignore_ascii_case("sin artista")
}

fn suggest_artist_title_fix(
    filename: &str,
    tag_artist: Option<&str>,
    tag_title: Option<&str>,
    lofty_ok: bool,
) -> (Option<String>, Option<String>, bool) {
    if !lofty_ok {
        return (None, None, false);
    }

    let clean_artist = tag_artist.map(str::trim).filter(|s| !is_placeholder_artist(s));
    let clean_title = tag_title.map(str::trim).filter(|s| !s.is_empty());

    if clean_artist.is_none() {
        if let Some(t) = clean_title {
            if let Some((parsed_a, parsed_t)) = split_artist_title_dash(t) {
                if !is_placeholder_artist(&parsed_a) {
                    return (Some(parsed_a), Some(parsed_t), true);
                }
            }
        }
    }

    if clean_artist.is_none() || clean_title.is_none() {
        let stem = Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename);
        if let Some((dash_a, dash_t)) = split_artist_title_dash(stem) {
            let next_a = clean_artist
                .map(str::to_string)
                .or_else(|| (!is_placeholder_artist(&dash_a)).then_some(dash_a));
            let next_t = clean_title.map(str::to_string).or_else(|| Some(dash_t));
            let fixable = next_a.is_some() && next_t.is_some();
            return (next_a, next_t, fixable);
        }

        let (fn_a, fn_t) = parse_artist_title_from_filename(filename);
        let next_a = clean_artist
            .map(str::to_string)
            .or_else(|| (!is_placeholder_artist(&fn_a)).then(|| fn_a.trim().to_string()));
        let next_t = clean_title
            .map(str::to_string)
            .or_else(|| (!fn_t.trim().is_empty()).then(|| fn_t.trim().to_string()));
        let fixable = next_a.is_some() && next_t.is_some();
        return (next_a, next_t, fixable);
    }

    (None, None, false)
}

fn split_artist_title_dash(raw: &str) -> Option<(String, String)> {
    for sep in [" - ", " \u{2013} ", " \u{2014} ", " -", "\u{2013} ", "\u{2014} "] {
        if let Some((left, right)) = raw.split_once(sep) {
            let a = left.trim();
            let t = right.trim();
            if !a.is_empty() && !t.is_empty() && !is_placeholder_artist(a) {
                return Some((a.to_string(), t.to_string()));
            }
        }
    }
    None
}

fn resolve_usbanlz_exists(db_root: &Path, analyze_path: &str) -> bool {
    let raw_clean = analyze_path
        .trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string();
    if raw_clean.is_empty() {
        return false;
    }
    let clean = raw_clean
        .trim_start_matches(".PIONEER/")
        .trim_start_matches("PIONEER/")
        .to_string();
    for rel in [&clean, &raw_clean] {
        if db_root.join(rel).is_file() {
            return true;
        }
        let alt_dat = rel.replace(".EXT", ".DAT").replace(".ext", ".DAT");
        if db_root.join(&alt_dat).is_file() {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightScoreSummary {
    pub readiness_score: u8,
    pub verdict: String,
}

#[allow(clippy::too_many_arguments)]
fn audit_single_track(
    path: &Path,
    rel_path: &str,
    file_size_bytes: u64,
    profile: CabinaHardwareProfile,
    fs_type: &str,
    run_acoustic: bool,
    fast_acoustic: bool,
    db_meta: Option<&DbTrackMeta>,
    db_health: &DjDbHealthReport,
    db_root: &Path,
    lang: PreflightLang,
) -> PreflightTrackReport {
    let filename = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let is_lossless = matches!(
        extension.as_str(),
        "flac" | "wav" | "aif" | "aiff" | "alac"
    );

    let mut issues: Vec<PreflightTrackIssue> = Vec::new();

    if file_size_bytes < 128 {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::CorruptAudio,
            severity: IssueSeverity::Critical,
            code: "FILE_EMPTY".to_string(),
            message: lang.tr(
                "Archivo vacío o truncado (< 128 bytes).",
                "Empty or truncated file (< 128 bytes).",
                "Fichier vide ou tronqué (< 128 octets).",
            ),
            suggestion: lang.tr(
                "Reemplaza o elimina este archivo del USB.",
                "Replace or remove this file from the USB drive.",
                "Remplacez ou supprimez ce fichier de la clé USB.",
            ),
        });
    }

    if fs_type.eq_ignore_ascii_case("FAT32") && file_size_bytes >= 4_294_967_295 {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::FilenamePath,
            severity: IssueSeverity::Critical,
            code: "FAT32_FILE_TOO_LARGE".to_string(),
            message: lang.tr(
                "Archivo >= 4 GB incompatible con FAT32.",
                "File >= 4 GB is incompatible with FAT32.",
                "Fichier >= 4 Go incompatible avec FAT32.",
            ),
            suggestion: lang.tr(
                "Reduce formato o divide el set largo en bloques.",
                "Split long recordings or use a smaller format.",
                "Découpez le set ou utilisez un format plus léger.",
            ),
        });
    }

    if rel_path.len() > 240 {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::FilenamePath,
            severity: IssueSeverity::Warning,
            code: "PATH_TOO_LONG".to_string(),
            message: match lang {
                PreflightLang::Es => format!("Ruta demasiado larga ({} chars > 240).", rel_path.len()),
                PreflightLang::En => format!("Path too long ({} chars > 240).", rel_path.len()),
                PreflightLang::Fr => format!("Chemin trop long ({} car. > 240).", rel_path.len()),
            },
            suggestion: lang.tr(
                "Acorta el nombre de carpeta o pista para evitar cortes en DeviceSQL.",
                "Shorten folder or filename to prevent truncation in DeviceSQL.",
                "Raccourcissez le nom du dossier ou du fichier.",
            ),
        });
    }

    if filename
        .chars()
        .any(|c| matches!(c, '?' | '*' | '<' | '>' | '|' | '"' | ':') || c.is_control())
    {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::FilenamePath,
            severity: IssueSeverity::Warning,
            code: "UNSAFE_FILENAME".to_string(),
            message: lang.tr(
                "Nombre de archivo con caracteres problemáticos para FAT32/CDJ.",
                "Filename contains characters unsafe for FAT32/CDJ hardware.",
                "Le nom du fichier contient des caractères risqués pour FAT32/CDJ.",
            ),
            suggestion: lang.tr(
                "Renombra quitando ?, *, <, >, :, | o comillas.",
                "Rename removing ?, *, <, >, :, | or quotes.",
                "Renommez sans ?, *, <, >, :, | ni guillemets.",
            ),
        });
    }

    let mut bitrate_kbps = 0u32;
    let mut sample_rate_hz = 44_100u32;
    let mut bit_depth = None;
    let mut duration_seconds = 0.0f64;
    let mut has_artwork = false;
    let mut artwork_bytes = 0usize;
    let mut tag_artist = None;
    let mut tag_title = None;
    let mut bpm = None;
    let mut musical_key = None;
    let mut lofty_ok = false;

    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        lofty_ok = true;
        let props = tagged.properties();
        duration_seconds = props.duration().as_secs_f64();
        bitrate_kbps = props.audio_bitrate().unwrap_or(0);
        sample_rate_hz = props.sample_rate().unwrap_or(44_100);
        bit_depth = props.bit_depth();

        if let Some(tag) = tagged
            .tag(lofty::tag::TagType::Id3v2)
            .or_else(|| tagged.primary_tag())
            .or_else(|| tagged.first_tag())
        {
            tag_title = tag
                .title()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            tag_artist = tag
                .artist()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let pics = tag.pictures();
            has_artwork = !pics.is_empty();
            artwork_bytes = pics.iter().map(|p| p.data().len()).max().unwrap_or(0);
            bpm = tag
                .get_string(&ItemKey::Bpm)
                .or_else(|| tag.get_string(&ItemKey::IntegerBpm))
                .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
                .filter(|b| *b > 20.0 && *b < 300.0)
                .map(|b| (b * 100.0).round() / 100.0);
            musical_key = tag
                .get_string(&ItemKey::InitialKey)
                .map(|raw| {
                    let trimmed = raw.trim();
                    if let Some(idx) = dj_libraries::harmonic::camelot_to_engine_key(Some(trimmed)) {
                        dj_libraries::harmonic::engine_key_to_camelot(Some(idx), Some(true))
                    } else {
                        trimmed.to_string()
                    }
                })
                .filter(|s| !s.is_empty());
        }
    }

    if let Some(dbm) = db_meta {
        if bpm.is_none() {
            bpm = dbm.bpm;
        }
        if musical_key.is_none() {
            musical_key = dbm.musical_key.clone();
        }
        if tag_title.is_none() {
            tag_title = dbm.title.clone();
        }
        if tag_artist.is_none() {
            tag_artist = dbm.artist.clone();
        }
    }

    // Embedded cover art size warning on standalone booth players
    if artwork_bytes > MAX_SAFE_ARTWORK_BYTES && profile != CabinaHardwareProfile::SeratoLaptop {
        let mb = artwork_bytes as f64 / (1024.0 * 1024.0);
        issues.push(PreflightTrackIssue {
            category: IssueCategory::MetadataMissing,
            severity: IssueSeverity::Warning,
            code: "HEAVY_ARTWORK".to_string(),
            message: match lang {
                PreflightLang::Es => format!("Carátula incrustada muy pesada ({mb:.1} MB > 1.5 MB)."),
                PreflightLang::En => format!("Oversized embedded cover art ({mb:.1} MB > 1.5 MB)."),
                PreflightLang::Fr => format!("Pochette intégrée trop lourde ({mb:.1} Mo > 1.5 Mo)."),
            },
            suggestion: lang.tr(
                "Portadas >1.5 MB ralentizan o bloquean la carga en CDJ-2000NXS2; redimensiónala a 800x800 JPEG.",
                "Artwork >1.5 MB slows track loading on CDJs; resize cover to ~800x800 JPEG.",
                "Une pochette >1.5 Mo ralentit le chargement sur CDJ ; réduisez-la en JPEG ~800x800.",
            ),
        });
    }

    let mut needs_codec_convert = false;
    if !profile.supports_codec(&extension) {
        needs_codec_convert = true;
        issues.push(PreflightTrackIssue {
            category: IssueCategory::HardwareCodec,
            severity: IssueSeverity::Critical,
            code: "UNSUPPORTED_CODEC".to_string(),
            message: match lang {
                PreflightLang::Es => format!("Formato .{} NO soportado por {}.", extension.to_ascii_uppercase(), profile.label()),
                PreflightLang::En => format!(".{} format is NOT supported by {}.", extension.to_ascii_uppercase(), profile.label()),
                PreflightLang::Fr => format!("Format .{} NON supporté par {}.", extension.to_ascii_uppercase(), profile.label()),
            },
            suggestion: lang.tr(
                "Usa el botón 'WAV 24b CDJ' o convierte a AIFF / WAV / MP3 320.",
                "Use 'WAV 24b CDJ' button or convert to AIFF / WAV / MP3 320.",
                "Utilisez le bouton « WAV 24b CDJ » ou convertissez en AIFF / WAV / MP3 320.",
            ),
        });
    }

    let max_sr = profile.max_sample_rate_hz();
    if sample_rate_hz > max_sr {
        needs_codec_convert = true;
        issues.push(PreflightTrackIssue {
            category: IssueCategory::HardwareCodec,
            severity: IssueSeverity::Critical,
            code: "UNSUPPORTED_SAMPLE_RATE".to_string(),
            message: match lang {
                PreflightLang::Es => format!(
                    "Sample rate {} Hz supera el máximo de {} ({} Hz) — riesgo de error E-8305 en cabina.",
                    sample_rate_hz, profile.label(), max_sr
                ),
                PreflightLang::En => format!(
                    "Sample rate {} Hz exceeds {} limit ({} Hz) — E-8305 load error risk.",
                    sample_rate_hz, profile.label(), max_sr
                ),
                PreflightLang::Fr => format!(
                    "Fréquence {} Hz supérieure au max de {} ({} Hz) — risque d'erreur E-8305.",
                    sample_rate_hz, profile.label(), max_sr
                ),
            },
            suggestion: match lang {
                PreflightLang::Es => format!("Usa 'WAV 24b CDJ' para resamplear a 44.1 / {} kHz.", max_sr / 1000),
                PreflightLang::En => format!("Click 'WAV 24b CDJ' to resample down to {} kHz.", max_sr / 1000),
                PreflightLang::Fr => format!("Cliquez sur « WAV 24b CDJ » pour rééchantillonner à {} kHz.", max_sr / 1000),
            },
        });
    }

    if let Some(bd) = bit_depth {
        let max_bd = profile.max_bit_depth();
        if bd > max_bd {
            needs_codec_convert = true;
            issues.push(PreflightTrackIssue {
                category: IssueCategory::HardwareCodec,
                severity: IssueSeverity::Critical,
                code: "UNSUPPORTED_BIT_DEPTH".to_string(),
                message: match lang {
                    PreflightLang::Es => format!("{bd}-bit supera el máximo de {} ({max_bd}-bit).", profile.label()),
                    PreflightLang::En => format!("{bd}-bit exceeds {} limit ({max_bd}-bit).", profile.label()),
                    PreflightLang::Fr => format!("{bd}-bit dépasse le maximum de {} ({max_bd}-bit).", profile.label()),
                },
                suggestion: lang.tr(
                    "Pulsa 'WAV 24b CDJ' para convertir a 24-bit PCM sin perder compatibilidad.",
                    "Click 'WAV 24b CDJ' to convert cleanly to 24-bit PCM.",
                    "Cliquez sur « WAV 24b CDJ » pour convertir en PCM 24-bit.",
                ),
            });
        }
    }

    let mut decode_ok = file_size_bytes >= 128;
    let acoustic = if file_size_bytes >= 128 {
        if run_acoustic {
            let report = if fast_acoustic {
                analyze_acoustic_quality_fast(path, is_lossless, bitrate_kbps, duration_seconds)
            } else {
                analyze_acoustic_quality(path, is_lossless, bitrate_kbps, duration_seconds)
            };
            if report.is_none() {
                decode_ok = verify_audio_decodes(path);
            }
            report
        } else {
            decode_ok = verify_audio_decodes(path);
            None
        }
    } else {
        decode_ok = false;
        None
    };

    if !lofty_ok && !decode_ok {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::CorruptAudio,
            severity: IssueSeverity::Critical,
            code: "CORRUPT_DECODE".to_string(),
            message: lang.tr(
                "No se pudo decodificar la pista (archivo corrupto, chunk malformado o DRM).",
                "Track could not be decoded (corrupt file, malformed chunk, or DRM).",
                "Impossible de décoder la piste (fichier corrompu, chunk invalide ou DRM).",
            ),
            suggestion: lang.tr(
                "Re-exporta una copia limpia; puede fallar al cargar en cabina.",
                "Re-export a clean copy; booth deck may fail to load it.",
                "Réexportez une copie propre ; la platine risque de la rejeter.",
            ),
        });
    } else if !decode_ok {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::CorruptAudio,
            severity: IssueSeverity::Critical,
            code: "CORRUPT_DECODE".to_string(),
            message: lang.tr(
                "Cabecera presente pero flujo PCM corrupto o ilegible para el decodificador.",
                "Header present but PCM audio stream is corrupt/unreadable.",
                "En-tête présent mais flux PCM corrompu ou illisible.",
            ),
            suggestion: lang.tr(
                "Re-exporta el archivo en WAV/AIFF/MP3 válido.",
                "Re-export as a valid WAV/AIFF/MP3 file.",
                "Réexportez en WAV/AIFF/MP3 valide.",
            ),
        });
    }

    if let Some(ref ac) = acoustic {
        let khz = ac.cutoff_hz as f32 / 1000.0;
        match ac.verdict {
            AcousticVerdict::FakeLossless => issues.push(PreflightTrackIssue {
                category: IssueCategory::AcousticQuality,
                severity: IssueSeverity::Warning,
                code: "FAKE_LOSSLESS".to_string(),
                message: match lang {
                    PreflightLang::Es => format!("Falso lossless: corte espectral brusco en {khz:.1} kHz (probable origen 128k)."),
                    PreflightLang::En => format!("Fake lossless: brick-wall spectral cutoff at {khz:.1} kHz (likely 128k rip)."),
                    PreflightLang::Fr => format!("Faux lossless : coupure spectrale à {khz:.1} kHz (probable source 128k)."),
                },
                suggestion: lang.tr(
                    "En equipo grande sonará apagado/metálico; busca master real.",
                    "Will sound harsh/hollow on club PA; source a true master.",
                    "Sonnera métallique sur gros système club ; cherchez un vrai master.",
                ),
            }),
            AcousticVerdict::TranscodedLossless => issues.push(PreflightTrackIssue {
                category: IssueCategory::AcousticQuality,
                severity: IssueSeverity::Warning,
                code: "TRANSCODED_LOSSLESS".to_string(),
                message: match lang {
                    PreflightLang::Es => format!("Transcode lossless: espectro cortado en {khz:.1} kHz (probable ~192k)."),
                    PreflightLang::En => format!("Lossless transcode: spectrum capped at {khz:.1} kHz (~192k source)."),
                    PreflightLang::Fr => format!("Transcodage lossless : spectre coupé à {khz:.1} kHz (source ~192k)."),
                },
                suggestion: lang.tr(
                    "Reemplaza por archivo original sin recomprimir si puedes.",
                    "Replace with original un-transcoded audio if available.",
                    "Remplacez par le fichier original si possible.",
                ),
            }),
            AcousticVerdict::FakeHighBitrate => issues.push(PreflightTrackIssue {
                category: IssueCategory::AcousticQuality,
                severity: IssueSeverity::Warning,
                code: "FAKE_HIGH_BITRATE".to_string(),
                message: match lang {
                    PreflightLang::Es => format!("Falso 320 kbps: corte en {khz:.1} kHz."),
                    PreflightLang::En => format!("Fake 320 kbps: spectrum capped at {khz:.1} kHz."),
                    PreflightLang::Fr => format!("Faux 320 kbps : spectre limité à {khz:.1} kHz."),
                },
                suggestion: lang.tr(
                    "Audio recomprimido desde baja calidad.",
                    "Re-encoded from low-bitrate audio.",
                    "Réencodé depuis une source basse qualité.",
                ),
            }),
            AcousticVerdict::MinorClipping => issues.push(PreflightTrackIssue {
                category: IssueCategory::AcousticQuality,
                severity: IssueSeverity::Warning,
                code: "ACOUSTIC_CLIPPING".to_string(),
                message: match lang {
                    PreflightLang::Es => format!("Clipping digital severo ({:.0} eventos/M, pico {:.1} dBFS).", ac.clipped_per_million, ac.peak_db),
                    PreflightLang::En => format!("Digital clipping detected ({:.0} events/M, peak {:.1} dBFS).", ac.clipped_per_million, ac.peak_db),
                    PreflightLang::Fr => format!("Saturation numérique ({:.0} év./M, crête {:.1} dBFS).", ac.clipped_per_million, ac.peak_db),
                },
                suggestion: lang.tr(
                    "Reduce Trim / ganancia al pincharlo en equipo grande.",
                    "Keep Trim / channel gain conservative on club PA.",
                    "Réduisez le gain (Trim) en régie.",
                ),
            }),
            AcousticVerdict::LowDynamicOrCorrupt => issues.push(PreflightTrackIssue {
                category: IssueCategory::CorruptAudio,
                severity: IssueSeverity::Critical,
                code: "ACOUSTIC_SILENT_CORRUPT".to_string(),
                message: lang.tr(
                    "Señal de audio casi muda o sin energía musical activa.",
                    "Audio signal nearly silent or contains no musical energy.",
                    "Signal quasi muet ou sans énergie musicale active.",
                ),
                suggestion: lang.tr(
                    "Escucha el tema con ▶ antes de llevarlo a cabina.",
                    "Audition track with ▶ before playing live.",
                    "Écoutez le morceau avec ▶ avant le set.",
                ),
            }),
            AcousticVerdict::VerifiedClean => {}
        }
    }

    let (suggested_artist, suggested_title, fixable_tags) = suggest_artist_title_fix(
        &filename,
        tag_artist.as_deref(),
        tag_title.as_deref(),
        lofty_ok,
    );

    let missing_artist = tag_artist
        .as_deref()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("unknown artist")
                && !s.eq_ignore_ascii_case("desconocido")
        })
        .is_none();
    let missing_title = tag_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none();

    if missing_artist || missing_title {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::MetadataMissing,
            severity: IssueSeverity::Warning,
            code: "MISSING_ARTIST_TITLE".to_string(),
            message: match (missing_artist, missing_title) {
                (true, true) => lang.tr("Faltan Artista y Título en metadatos.", "Missing both Artist & Title tags.", "Artiste et Titre manquants dans les tags."),
                (true, false) => lang.tr("Falta etiqueta Artista en metadatos.", "Missing Artist metadata tag.", "Tag Artiste manquant."),
                (false, true) => lang.tr("Falta etiqueta Título en metadatos.", "Missing Title metadata tag.", "Tag Titre manquant."),
                _ => unreachable!(),
            },
            suggestion: if fixable_tags {
                format!(
                    "Auto-fix → {} — {}",
                    suggested_artist.as_deref().unwrap_or(""),
                    suggested_title.as_deref().unwrap_or("")
                )
            } else {
                lang.tr(
                    "Edita el nombre para no ver 'Unknown Artist' en el CDJ.",
                    "Update metadata to avoid 'Unknown Artist' on booth screen.",
                    "Complétez les tags pour éviter « Unknown Artist » sur platine.",
                )
            },
        });
    }

    if bpm.is_none() {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::MetadataMissing,
            severity: IssueSeverity::Warning,
            code: "MISSING_BPM".to_string(),
            message: lang.tr(
                "Sin BPM en etiquetas ni base de datos DJ.",
                "Missing BPM in file tags and DJ database.",
                "BPM absent des tags et de la base DJ.",
            ),
            suggestion: lang.tr(
                "Analízala en Dedupp Studio o en tu software DJ antes del bolo.",
                "Analyze in Dedupp Studio or DJ software before the gig.",
                "Analysez la piste avant le set.",
            ),
        });
    }

    if musical_key.is_none() {
        issues.push(PreflightTrackIssue {
            category: IssueCategory::MetadataMissing,
            severity: IssueSeverity::Info,
            code: "MISSING_KEY".to_string(),
            message: lang.tr(
                "Sin clave musical (Camelot / Key).",
                "Missing musical key (Camelot / Standard).",
                "Tonalité (Camelot / Key) absente.",
            ),
            suggestion: lang.tr(
                "Opcional: añade clave para mezclas armónicas rápidas.",
                "Optional: tag key for harmonic mixing.",
                "Optionnel : utile pour le mix harmonique.",
            ),
        });
    }

    match profile {
        CabinaHardwareProfile::Cdj2000Nxs2 | CabinaHardwareProfile::Cdj3000 => {
            if db_health.has_rekordbox_pdb {
                if let Some(dbm) = db_meta.filter(|m| m.in_rekordbox) {
                    let anlz_ok = dbm
                        .analyze_path
                        .as_deref()
                        .is_some_and(|ap| resolve_usbanlz_exists(db_root, ap));
                    if !anlz_ok {
                        issues.push(PreflightTrackIssue {
                            category: IssueCategory::DatabaseHealth,
                            severity: IssueSeverity::Warning,
                            code: "USBANLZ_MISSING".to_string(),
                            message: lang.tr(
                                "En export.pdb, pero falta su archivo USBANLZ (.DAT).",
                                "Listed in export.pdb, but USBANLZ (.DAT) analysis file is missing.",
                                "Présent dans export.pdb, mais le fichier USBANLZ (.DAT) est introuvable.",
                            ),
                            suggestion: lang.tr(
                                "En el CDJ cargará sin waveform ni BeatGrid; re-exporta desde Rekordbox o Studio.",
                                "Will load without waveform or BeatGrid on CDJ; re-export from Rekordbox or Studio.",
                                "S'affichera sans forme d'onde ni BeatGrid sur CDJ ; réexportez depuis Rekordbox ou Studio.",
                            ),
                        });
                    }
                } else {
                    issues.push(PreflightTrackIssue {
                        category: IssueCategory::DatabaseHealth,
                        severity: IssueSeverity::Info,
                        code: "NOT_IN_REKORDBOX_PDB".to_string(),
                        message: lang.tr(
                            "En USB, pero sin registrar en PIONEER/rekordbox/export.pdb.",
                            "On USB disk, but not registered in PIONEER/rekordbox/export.pdb.",
                            "Sur la clé USB, mais absent de PIONEER/rekordbox/export.pdb.",
                        ),
                        suggestion: lang.tr(
                            "En CDJ aparecerá solo por Carpetas (Folder) o añádela vía Playlist Studio.",
                            "Only browsable via Folder view on CDJ, or export via Playlist Studio.",
                            "Visible uniquement via Dossiers sur CDJ, ou exportez via Playlist Studio.",
                        ),
                    });
                }
            }
        }
        CabinaHardwareProfile::DenonPrime => {
            if db_health.has_engine_dj && !db_meta.is_some_and(|m| m.in_engine) {
                issues.push(PreflightTrackIssue {
                    category: IssueCategory::DatabaseHealth,
                    severity: IssueSeverity::Info,
                    code: "NOT_IN_ENGINE_DB".to_string(),
                    message: lang.tr(
                        "En USB, pero no indexada en Engine Library/Database2/m.db.",
                        "On USB disk, but not indexed in Engine Library/Database2/m.db.",
                        "Sur la clé USB, mais non indexé dans Engine Library/Database2/m.db.",
                    ),
                    suggestion: lang.tr(
                        "En Denon tarda más al cargar o añádela vía Playlist Studio.",
                        "Engine OS will analyze on load, or export via Playlist Studio.",
                        "Analyse à la volée sur Denon, ou ajoutez-le via Playlist Studio.",
                    ),
                });
            }
        }
        CabinaHardwareProfile::SeratoLaptop => {}
    }

    let overall_severity = issues
        .iter()
        .map(|i| i.severity)
        .max()
        .unwrap_or(IssueSeverity::Ok);

    PreflightTrackReport {
        path: path.to_path_buf(),
        rel_path: rel_path.to_string(),
        filename,
        extension,
        file_size_bytes,
        bitrate_kbps,
        sample_rate_hz,
        bit_depth,
        duration_seconds,
        is_lossless,
        title: tag_title,
        artist: tag_artist,
        bpm,
        musical_key,
        has_artwork,
        artwork_bytes,
        decode_ok,
        acoustic,
        overall_severity,
        issues,
        suggested_artist: if fixable_tags { suggested_artist } else { None },
        suggested_title: if fixable_tags { suggested_title } else { None },
        can_convert_cdj_wav: decode_ok && needs_codec_convert,
    }
}

/// Runs the complete Pre-Flight Cabina audit on a USB drive, folder, or playlist track list.
pub fn run_cabina_preflight<F>(
    root_path: &Path,
    options: &PreflightOptions,
    cancel_flag: Option<&AtomicBool>,
    on_progress: F,
) -> Result<PreflightReport, String>
where
    F: Fn(PreflightProgress) + Send + Sync,
{
    let started = Instant::now();
    let lang = PreflightLang::from_opt(options.lang.as_deref());
    if !root_path.exists() {
        return Err(format!("Path '{}' does not exist.", root_path.display()));
    }

    on_progress(PreflightProgress {
        current: 0,
        total: 0,
        stage: "filesystem".to_string(),
        current_file: lang.tr(
            "Comprobando sistema de archivos y bases de datos DJ…",
            "Checking USB filesystem and DJ databases…",
            "Vérification du système de fichiers et des bases DJ…",
        ),
    });

    let filesystem = detect_usb_filesystem_with_lang(root_path, options.profile, lang);
    let disk_space = DiskSpaceInfo::from_path(root_path);
    let (mut db_health, db_index, db_root) = load_db_index_and_health(root_path);

    let (audio_files, junk_count, junk_bytes, junk_paths) =
        collect_usb_audio_and_junk(root_path, options.target_paths.as_deref());
    db_health.junk_files_count = junk_count;
    db_health.junk_files_bytes = junk_bytes;
    db_health.junk_file_paths = junk_paths;

    let total = audio_files.len();
    on_progress(PreflightProgress {
        current: 0,
        total,
        stage: "scanning".to_string(),
        current_file: format!("{total} tracks → {}…", options.profile.label()),
    });

    let done_counter = AtomicUsize::new(0);
    let cancelled = AtomicBool::new(false);

    let io_threads = if total > 200 { 4 } else { 8 };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(io_threads)
        .build()
        .ok();

    let fast_acoustic = total > 80;
    let run_audit_par = || {
        audio_files
            .par_iter()
            .filter_map(|(path, rel, size)| {
                if cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    cancelled.store(true, Ordering::Relaxed);
                    return None;
                }
                let lookup_rel = path
                    .strip_prefix(&db_root)
                    .map(|p| ensure_usb_relative_path(&p.to_string_lossy().replace('\\', "/")))
                    .unwrap_or_else(|_| rel.clone());
                let db_meta = db_index.get(&lookup_rel.to_ascii_lowercase());
                let item = audit_single_track(
                    path,
                    rel,
                    *size,
                    options.profile,
                    &filesystem.fs_type,
                    options.run_acoustic,
                    fast_acoustic,
                    db_meta,
                    &db_health,
                    &db_root,
                    lang,
                );
                let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
                if done == 1 || done == total || done % 10 == 0 {
                    on_progress(PreflightProgress {
                        current: done,
                        total,
                        stage: "analyzing".to_string(),
                        current_file: item.filename.clone(),
                    });
                }
                Some(item)
            })
            .collect::<Vec<_>>()
    };

    let mut tracks: Vec<PreflightTrackReport> = match pool {
        Some(ref p) => p.install(run_audit_par),
        None => run_audit_par(),
    };

    if cancelled.load(Ordering::Relaxed)
        || cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed))
    {
        return Err(lang.tr(
            "Auditoría Pre-Flight cancelada por el usuario.",
            "Pre-Flight audit cancelled by user.",
            "Audit Pre-Flight annulé par l'utilisateur.",
        ));
    }

    let mut rms_values: Vec<f32> = tracks
        .iter()
        .filter_map(|t| t.acoustic.as_ref().map(|a| a.rms_db))
        .filter(|&r| r > -60.0)
        .collect();
    let median_rms_db = if rms_values.len() >= 3 {
        rms_values.sort_by(|a, b| a.total_cmp(b));
        Some(rms_values[rms_values.len() / 2])
    } else {
        None
    };

    if let Some(med) = median_rms_db {
        for tr in &mut tracks {
            if let Some(ref ac) = tr.acoustic {
                if ac.rms_db > -60.0 && ac.rms_db < -16.0 && (med - ac.rms_db) >= 6.0 {
                    tr.issues.push(PreflightTrackIssue {
                        category: IssueCategory::LoudnessOutlier,
                        severity: IssueSeverity::Warning,
                        code: "LOUDNESS_LOW".to_string(),
                        message: match lang {
                            PreflightLang::Es => format!("Volumen notablemente bajo ({:.1} dBFS vs media {:.1} dBFS).", ac.rms_db, med),
                            PreflightLang::En => format!("Unusually quiet track ({:.1} dBFS vs USB median {:.1} dBFS).", ac.rms_db, med),
                            PreflightLang::Fr => format!("Volume faible ({:.1} dBFS vs moyenne {:.1} dBFS).", ac.rms_db, med),
                        },
                        suggestion: lang.tr(
                            "Prepara ganancia extra (+Trim) al pincharla para evitar caída de energía.",
                            "Prepare extra +Trim gain when mixing in live.",
                            "Préparez un gain supplémentaire (+Trim) lors du mix.",
                        ),
                    });
                    if tr.overall_severity < IssueSeverity::Warning {
                        tr.overall_severity = IssueSeverity::Warning;
                    }
                }
            }
        }
    }

    tracks.sort_by(|a, b| {
        b.overall_severity
            .cmp(&a.overall_severity)
            .then_with(|| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()))
    });

    let total_tracks_checked = tracks.len();
    let critical_tracks_count = tracks
        .iter()
        .filter(|t| t.overall_severity == IssueSeverity::Critical)
        .count();
    let warning_tracks_count = tracks
        .iter()
        .filter(|t| t.overall_severity == IssueSeverity::Warning)
        .count();
    let info_tracks_count = tracks
        .iter()
        .filter(|t| t.overall_severity == IssueSeverity::Info)
        .count();
    let ready_tracks_count = tracks
        .iter()
        .filter(|t| t.overall_severity <= IssueSeverity::Info)
        .count();

    let acoustic_defects_count = tracks
        .iter()
        .filter(|t| {
            t.issues.iter().any(|i| {
                matches!(
                    i.category,
                    IssueCategory::AcousticQuality | IssueCategory::LoudnessOutlier
                )
            })
        })
        .count();
    let metadata_issues_count = tracks
        .iter()
        .filter(|t| {
            t.issues
                .iter()
                .any(|i| matches!(i.category, IssueCategory::MetadataMissing))
        })
        .count();
    let fixable_tags_count = tracks
        .iter()
        .filter(|t| t.suggested_artist.is_some() && t.suggested_title.is_some())
        .count();
    let convertable_audio_count = tracks.iter().filter(|t| t.can_convert_cdj_wav).count();

    let summary = compute_preflight_verdict_and_score(
        &filesystem,
        &disk_space,
        &db_health,
        options.profile,
        total_tracks_checked,
        critical_tracks_count,
        warning_tracks_count,
    );
    let readiness_score = summary.readiness_score;
    let verdict = summary.verdict;

    Ok(PreflightReport {
        root_path: root_path.to_path_buf(),
        profile: options.profile,
        profile_label: options.profile.label().to_string(),
        scope_label: options
            .scope_label
            .clone()
            .unwrap_or_else(|| lang.tr("Todo el USB completo", "Entire USB Drive", "Clé USB complète")),
        filesystem,
        disk_space,
        db_health,
        total_tracks_checked,
        ready_tracks_count,
        critical_tracks_count,
        warning_tracks_count,
        info_tracks_count,
        acoustic_defects_count,
        metadata_issues_count,
        fixable_tags_count,
        convertable_audio_count,
        median_rms_db,
        readiness_score,
        verdict,
        tracks,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

pub fn compute_preflight_verdict_and_score(
    filesystem: &FilesystemInfo,
    disk_space: &Option<DiskSpaceInfo>,
    db_health: &DjDbHealthReport,
    profile: CabinaHardwareProfile,
    total_tracks: usize,
    critical_tracks: usize,
    warning_tracks: usize,
) -> PreflightScoreSummary {
    let readiness_score = compute_readiness_score(
        filesystem,
        disk_space,
        db_health,
        profile,
        total_tracks,
        critical_tracks,
        warning_tracks,
    );
    let verdict = if (!filesystem.compatible_with_profile && filesystem.severity == IssueSeverity::Critical)
        || readiness_score < 65
        || critical_tracks > 0
    {
        if readiness_score < 65 || filesystem.severity == IssueSeverity::Critical {
            "NOT_READY"
        } else {
            "WITH_WARNINGS"
        }
    } else if readiness_score >= 88 && warning_tracks == 0 {
        "CLUB_READY"
    } else {
        "WITH_WARNINGS"
    }
    .to_string();
    PreflightScoreSummary {
        readiness_score,
        verdict,
    }
}

/// Fast incremental re-audit for ONLY the modified/converted track paths (skips full USB walk).
pub fn reaudit_preflight_tracks(
    root_path: &Path,
    profile: CabinaHardwareProfile,
    run_acoustic: bool,
    lang: Option<&str>,
    paths: &[PathBuf],
) -> Result<Vec<PreflightTrackReport>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let resolved_lang = PreflightLang::from_opt(lang);
    let filesystem = detect_usb_filesystem_with_lang(root_path, profile, resolved_lang);
    let (db_health, db_index, db_root) = load_db_index_and_health(root_path);

    let out: Vec<PreflightTrackReport> = paths
        .par_iter()
        .filter(|p| p.is_file())
        .map(|p| {
            let rel = ensure_usb_relative_path(
                &p.strip_prefix(root_path)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
            let lookup_rel = p
                .strip_prefix(&db_root)
                .map(|lp| ensure_usb_relative_path(&lp.to_string_lossy().replace('\\', "/")))
                .unwrap_or_else(|_| rel.clone());
            let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let db_meta = db_index.get(&lookup_rel.to_ascii_lowercase());
            audit_single_track(
                p,
                &rel,
                size,
                profile,
                &filesystem.fs_type,
                run_acoustic,
                false,
                db_meta,
                &db_health,
                &db_root,
                resolved_lang,
            )
        })
        .collect();
    Ok(out)
}

fn compute_readiness_score(
    filesystem: &FilesystemInfo,
    disk_space: &Option<DiskSpaceInfo>,
    db_health: &DjDbHealthReport,
    profile: CabinaHardwareProfile,
    total_tracks: usize,
    critical_tracks: usize,
    warning_tracks: usize,
) -> u8 {
    let mut score: f64 = 100.0;

    if filesystem.severity == IssueSeverity::Critical {
        score -= 42.0;
    } else if filesystem.severity == IssueSeverity::Warning {
        score -= 12.0;
    }

    if let Some(ds) = disk_space {
        let free_pct = if ds.total_bytes > 0 {
            (ds.free_bytes as f64 / ds.total_bytes as f64) * 100.0
        } else {
            100.0
        };
        if free_pct < 3.0 || ds.free_bytes < 250 * 1024 * 1024 {
            score -= 10.0;
        }
    }

    match profile {
        CabinaHardwareProfile::Cdj2000Nxs2 | CabinaHardwareProfile::Cdj3000 => {
            if db_health.rekordbox_missing_count > 0 {
                score -= (db_health.rekordbox_missing_count as f64 * 1.5).clamp(4.0, 18.0);
            }
        }
        CabinaHardwareProfile::DenonPrime => {
            if db_health.engine_missing_count > 0 {
                score -= (db_health.engine_missing_count as f64 * 1.5).clamp(4.0, 18.0);
            }
        }
        CabinaHardwareProfile::SeratoLaptop => {}
    }

    if total_tracks > 0 {
        let crit_ratio = critical_tracks as f64 / total_tracks as f64;
        let warn_ratio = warning_tracks as f64 / total_tracks as f64;
        score -= (crit_ratio * 95.0).min(45.0);
        if critical_tracks > 0 {
            score -= (critical_tracks as f64 * 2.0).min(12.0);
        }
        score -= (warn_ratio * 28.0).min(20.0);
    }

    score.round().clamp(0.0, 100.0) as u8
}

/// Safely applies Artist/Title metadata repairs directly into audio files.
pub fn apply_preflight_tag_fixes(fixes: &[PreflightTagFix]) -> PreflightFixResult {
    let mut fixed_count = 0usize;
    let mut failed_count = 0usize;
    let mut errors = Vec::new();

    for fix in fixes {
        if !fix.path.is_file() {
            failed_count += 1;
            errors.push(format!("File not found: {}", fix.path.display()));
            continue;
        }
        match write_basic_audio_tags(&fix.path, fix.artist.as_deref(), fix.title.as_deref()) {
            Ok(()) => fixed_count += 1,
            Err(e) => {
                failed_count += 1;
                errors.push(e);
            }
        }
    }

    PreflightFixResult {
        fixed_count,
        failed_count,
        errors,
    }
}

/// Decodes full audio with `symphonia` to stereo/mono `f32` frames `(samples, channels, src_sample_rate)`.
fn decode_full_pcm_for_convert(path: &Path) -> Result<(Vec<f32>, usize, u32), String> {
    let file = fs::File::open(path).map_err(|e| format!("Open error: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("Probe error: {e}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "No audio stream found".to_string())?;
    let track_id = track.id;
    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .ok_or_else(|| "Invalid audio codec params".to_string())?;
    let sr = audio_params.sample_rate.unwrap_or(44_100).max(8000);
    let mut channels = audio_params
        .channels
        .as_ref()
        .map(|c| c.count())
        .unwrap_or(2)
        .clamp(1, 2);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Decoder error: {e}"))?;

    let mut pcm_out: Vec<f32> = Vec::new();
    let mut pkt_buf: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymphoniaError::IoError(ref io)) if io.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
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
            channels = 1;
            pcm_out.extend_from_slice(&pkt_buf);
        } else if ch == 2 {
            channels = 2;
            pcm_out.extend_from_slice(&pkt_buf);
        } else {
            channels = 2;
            for frame in pkt_buf.chunks_exact(ch) {
                pcm_out.push(frame[0]);
                pcm_out.push(frame[1]);
            }
        }
    }

    if pcm_out.is_empty() {
        return Err("Decoded audio stream is empty".to_string());
    }
    Ok((pcm_out, channels, sr))
}

fn resample_interleaved_linear(input: &[f32], channels: usize, src_sr: u32, dst_sr: u32) -> Vec<f32> {
    if src_sr == dst_sr || input.is_empty() || channels == 0 {
        return input.to_vec();
    }
    let src_frames = input.len() / channels;
    if src_frames < 2 {
        return input.to_vec();
    }

    // Light 3-tap box/triangular anti-alias smoothing when downsampling significantly
    let filtered: Vec<f32> = if src_sr >= (dst_sr as f64 * 1.4) as u32 {
        let mut smoothed = Vec::with_capacity(input.len());
        for f in 0..src_frames {
            let f_prev = f.saturating_sub(1);
            let f_next = (f + 1).min(src_frames - 1);
            for ch in 0..channels {
                let s = 0.25 * input[f_prev * channels + ch]
                    + 0.50 * input[f * channels + ch]
                    + 0.25 * input[f_next * channels + ch];
                smoothed.push(s);
            }
        }
        smoothed
    } else {
        input.to_vec()
    };

    let dst_frames = ((src_frames as f64) * (dst_sr as f64) / (src_sr as f64))
        .round()
        .max(1.0) as usize;
    let ratio = (src_frames - 1) as f64 / (dst_frames.saturating_sub(1).max(1) as f64);
    let mut out = Vec::with_capacity(dst_frames * channels);

    for i in 0..dst_frames {
        let pos = (i as f64) * ratio;
        let idx = (pos.floor() as usize).min(src_frames - 1);
        let next = (idx + 1).min(src_frames - 1);
        let frac = (pos - idx as f64) as f32;
        for ch in 0..channels {
            let a = filtered[idx * channels + ch];
            let b = filtered[next * channels + ch];
            out.push(a + (b - a) * frac);
        }
    }
    out
}

fn write_24bit_pcm_wav_file(
    dest_tmp: &Path,
    samples: &[f32],
    channels: u16,
    sample_rate: u32,
) -> Result<(), String> {
    let ch = channels.max(1);
    let byte_rate = sample_rate * (ch as u32) * 3;
    let block_align = ch * 3;
    let data_bytes = (samples.len() as u64) * 3;
    if data_bytes > (u32::MAX as u64 - 64) {
        return Err("Output WAV exceeds 4 GB RIFF limit".to_string());
    }
    let riff_size = 36 + (data_bytes as u32);

    let mut file = fs::File::create(dest_tmp)
        .map_err(|e| format!("Failed creating '{}': {e}", dest_tmp.display()))?;
    let mut bw = std::io::BufWriter::with_capacity(256 * 1024, &mut file);

    let mut hdr = [0u8; 44];
    hdr[0..4].copy_from_slice(b"RIFF");
    hdr[4..8].copy_from_slice(&riff_size.to_le_bytes());
    hdr[8..12].copy_from_slice(b"WAVE");
    hdr[12..16].copy_from_slice(b"fmt ");
    hdr[16..20].copy_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    hdr[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM integer
    hdr[22..24].copy_from_slice(&ch.to_le_bytes());
    hdr[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    hdr[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    hdr[32..34].copy_from_slice(&block_align.to_le_bytes());
    hdr[34..36].copy_from_slice(&24u16.to_le_bytes()); // 24-bit integer PCM
    hdr[36..40].copy_from_slice(b"data");
    hdr[40..44].copy_from_slice(&(data_bytes as u32).to_le_bytes());
    bw.write_all(&hdr).map_err(|e| format!("Write error: {e}"))?;

    let mut chunk_buf = Vec::with_capacity(16384 * 3);
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * 8_388_607.0).round() as i32;
        let bytes = q.clamp(-8_388_608, 8_388_607).to_le_bytes();
        chunk_buf.push(bytes[0]);
        chunk_buf.push(bytes[1]);
        chunk_buf.push(bytes[2]);
        if chunk_buf.len() >= 16384 * 3 {
            bw.write_all(&chunk_buf).map_err(|e| format!("Write error: {e}"))?;
            chunk_buf.clear();
        }
    }
    if !chunk_buf.is_empty() {
        bw.write_all(&chunk_buf).map_err(|e| format!("Write error: {e}"))?;
    }
    bw.flush().map_err(|e| format!("Flush error: {e}"))?;
    Ok(())
}

/// Safely converts incompatible audio tracks (32-bit float WAV, >48/96kHz hi-res, OGG/OPUS)
/// into CDJ-compatible 24-bit integer PCM WAV (`<= max_sample_rate_hz`, max 48 kHz),
/// creating a full backup inside `_dj_usb_sync_backup/preflight_audio_backup/` first.
pub fn convert_preflight_tracks_to_cdj_wav<F>(
    usb_root: &Path,
    paths: &[PathBuf],
    max_sample_rate_hz: u32,
    mut on_progress: F,
) -> PreflightConvertResult
where
    F: FnMut(usize, usize, &str),
{
    let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let backup_root = usb_root
        .join("_dj_usb_sync_backup")
        .join(format!("preflight_audio_{stamp}"));

    let mut converted_count = 0usize;
    let mut failed_count = 0usize;
    let mut output_paths = Vec::new();
    let mut errors = Vec::new();
    let mut backup_created = false;
    let total = paths.len();

    for (idx, src) in paths.iter().enumerate() {
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        on_progress(idx + 1, total, &name);

        if !src.is_file() {
            failed_count += 1;
            errors.push(format!("File not found: {}", src.display()));
            continue;
        }

        let ext_lower = src
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let tags = read_extended_audio_tags(src, false);

        let (pcm, channels, src_sr) = match decode_full_pcm_for_convert(src) {
            Ok(d) => d,
            Err(e) => {
                failed_count += 1;
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };

        let target_cap = max_sample_rate_hz.clamp(44_100, 48_000);
        let dst_sr = if src_sr > target_cap {
            target_cap
        } else {
            src_sr.max(44_100)
        };
        let final_pcm = if src_sr != dst_sr {
            resample_interleaved_linear(&pcm, channels, src_sr, dst_sr)
        } else {
            pcm
        };

        let is_same_wav = ext_lower == "wav";
        let final_dest = if is_same_wav {
            src.to_path_buf()
        } else {
            src.with_extension("wav")
        };
        let tmp_dest = final_dest.with_extension("wav.dedupp_tmp");

        if let Err(e) = write_24bit_pcm_wav_file(&tmp_dest, &final_pcm, channels as u16, dst_sr) {
            let _ = fs::remove_file(&tmp_dest);
            failed_count += 1;
            errors.push(format!("{name}: {e}"));
            continue;
        }

        // Preserve original into backup folder before replacing
        let rel = src.strip_prefix(usb_root).unwrap_or_else(|_| Path::new(&name));
        let backup_dest = backup_root.join(rel);
        if let Some(parent) = backup_dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                let _ = fs::remove_file(&tmp_dest);
                failed_count += 1;
                errors.push(format!("{name}: backup dir error: {e}"));
                continue;
            }
        }
        if let Err(e) = fs::copy(src, &backup_dest) {
            let _ = fs::remove_file(&tmp_dest);
            failed_count += 1;
            errors.push(format!("{name}: backup copy failed: {e}"));
            continue;
        }
        backup_created = true;

        if is_same_wav || !final_dest.exists() {
            if is_same_wav {
                let _ = fs::remove_file(src);
            } else {
                // Non-wav source (e.g. .ogg / .flac): remove original after confirmed backup
                let _ = fs::remove_file(src);
            }
        }

        if let Err(e) = fs::rename(&tmp_dest, &final_dest) {
            // Restore original from backup on failure
            let _ = fs::copy(&backup_dest, src);
            let _ = fs::remove_file(&tmp_dest);
            failed_count += 1;
            errors.push(format!("{name}: swap failed: {e}"));
            continue;
        }

        let _ = write_preserved_dj_tags(&final_dest, &tags);
        converted_count += 1;
        output_paths.push(final_dest);
    }

    PreflightConvertResult {
        converted_count,
        failed_count,
        backup_dir: backup_created.then(|| backup_root.display().to_string()),
        output_paths,
        errors,
    }
}

/// Safely removes AppleDouble/OS junk files (`._*`, `.DS_Store`, `Thumbs.db`) from a USB drive.
pub fn remove_usb_junk_files(paths: &[PathBuf]) -> JunkCleanResult {
    let mut removed_count = 0usize;
    let mut freed_bytes = 0u64;
    let mut errors = Vec::new();

    for p in paths {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_junk_filename(name) {
            errors.push(format!("Skipped non-junk file for safety: {}", p.display()));
            continue;
        }
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match fs::remove_file(p) {
            Ok(()) => {
                removed_count += 1;
                freed_bytes += size;
            }
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }

    JunkCleanResult {
        removed_count,
        freed_bytes,
        errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn write_test_wav_pcm(path: &Path, sr: u32, freq_limit_hz: f32, seconds: f32) {
        let n = (sr as f32 * seconds) as usize;
        let data_bytes = (n * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());

        for i in 0..n {
            let t = i as f32 / sr as f32;
            let mut acc = 0.0f32;
            let mut k = 1u32;
            loop {
                let f = 140.0 * (k as f32);
                if f > freq_limit_hz {
                    break;
                }
                acc += (TAU * f * t + (k as f32 * 0.7)).sin();
                k += 2;
            }
            let sample = ((acc / 16.0).clamp(-0.9, 0.9) * 32767.0) as i16;
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        fs::write(path, wav).unwrap();
    }

    fn write_test_wav_32bit_float(path: &Path, sr: u32, seconds: f32) {
        let n = (sr as f32 * seconds) as usize;
        let data_bytes = (n * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&32u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());

        for i in 0..n {
            let t = i as f32 / sr as f32;
            let sample = 0.5 * (TAU * 440.0 * t).sin();
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        fs::write(path, wav).unwrap();
    }

    #[test]
    fn test_profile_json_roundtrip_matches_frontend_ids() {
        for id in ["cdj-2000nxs2", "cdj-3000", "denon-prime", "serato-laptop"] {
            let quoted = format!("\"{id}\"");
            let parsed: CabinaHardwareProfile = serde_json::from_str(&quoted)
                .unwrap_or_else(|e| panic!("failed to parse {id}: {e}"));
            let back = serde_json::to_string(&parsed).unwrap();
            assert_eq!(back, quoted);
        }
    }

    #[test]
    fn test_filesystem_profile_rules() {
        let exfat_nxs2 = evaluate_filesystem_compatibility("exFAT", "exfat", CabinaHardwareProfile::Cdj2000Nxs2);
        assert!(!exfat_nxs2.compatible_with_profile);
        assert_eq!(exfat_nxs2.severity, IssueSeverity::Critical);

        let exfat_3000 = evaluate_filesystem_compatibility("exFAT", "exfat", CabinaHardwareProfile::Cdj3000);
        assert!(exfat_3000.compatible_with_profile);
        assert_eq!(exfat_3000.severity, IssueSeverity::Ok);

        let fat32_nxs2 = evaluate_filesystem_compatibility("FAT32", "vfat", CabinaHardwareProfile::Cdj2000Nxs2);
        assert!(fat32_nxs2.compatible_with_profile);
        assert_eq!(fat32_nxs2.severity, IssueSeverity::Ok);
    }

    #[test]
    fn test_trilingual_localization_es_en_fr() {
        let en = evaluate_filesystem_compatibility_with_lang("exFAT", "exfat", CabinaHardwareProfile::Cdj2000Nxs2, PreflightLang::En);
        let fr = evaluate_filesystem_compatibility_with_lang("exFAT", "exfat", CabinaHardwareProfile::Cdj2000Nxs2, PreflightLang::Fr);
        assert!(en.message.contains("NOT compatible"));
        assert!(fr.message.contains("N'EST PAS compatible"));
    }

    #[test]
    fn test_suggest_artist_title_rejects_desconocido_and_handles_endash() {
        // En-dash U+2013 splits artist/title cleanly when lofty_ok = true
        let (a1, t1, ok1) = suggest_artist_title_fix(
            "ABBA \u{2013} Gimme! Gimme! (Edit).mp3",
            None,
            None,
            true,
        );
        assert!(ok1);
        assert_eq!(a1.as_deref(), Some("ABBA"));
        assert_eq!(t1.as_deref(), Some("Gimme! Gimme! (Edit)"));

        // Corrupt / unreadable container (lofty_ok = false) must never suggest Fix
        let (_, _, ok_bad) = suggest_artist_title_fix("ABBA - Gimme.aif", None, None, false);
        assert!(!ok_bad);

        // Track without artist delimiter must NOT suggest "Desconocido"
        let (a2, _, ok2) = suggest_artist_title_fix(
            "Avicii vs Nicky Romero I Could Be The One.wav",
            None,
            Some("Avicii vs Nicky Romero I Could Be The One"),
            true,
        );
        assert!(!ok2);
        assert!(a2.is_none());

        // Single-space-dash variant "Tiesto -LETHAL INDUSTRY.wav" parses cleanly
        let (a3, t3, ok3) = suggest_artist_title_fix("Tiesto -LETHAL INDUSTRY.wav", None, None, true);
        assert!(ok3);
        assert_eq!(a3.as_deref(), Some("Tiesto"));
        assert_eq!(t3.as_deref(), Some("LETHAL INDUSTRY"));
    }

    #[test]
    fn test_preflight_catches_corrupt_hires_and_fixable_tags() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_preflight_{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        let corrupt = dir.join("Broken Track.mp3");
        fs::write(&corrupt, b"<html>not really an mp3 file at all, just text payload</html>".repeat(4)).unwrap();

        let hires = dir.join("Fisher - Losing It.wav");
        write_test_wav_pcm(&hires, 96_000, 20_500.0, 2.0);

        let junk = dir.join("._Fisher - Losing It.wav");
        fs::write(&junk, b"AppleDouble").unwrap();

        let opts_nxs2 = PreflightOptions {
            profile: CabinaHardwareProfile::Cdj2000Nxs2,
            run_acoustic: true,
            target_paths: None,
            scope_label: None,
            lang: Some("en".to_string()),
        };
        let rep = run_cabina_preflight(&dir, &opts_nxs2, None, |_| {}).unwrap();

        assert_eq!(rep.total_tracks_checked, 2);
        assert_eq!(rep.critical_tracks_count, 2);
        assert_eq!(rep.db_health.junk_files_count, 1);
        assert_eq!(rep.convertable_audio_count, 1);

        let hires_rep = rep.tracks.iter().find(|t| t.filename == "Fisher - Losing It.wav").unwrap();
        assert!(hires_rep.issues.iter().any(|i| i.code == "UNSUPPORTED_SAMPLE_RATE"));
        assert!(hires_rep.can_convert_cdj_wav);
        assert_eq!(hires_rep.suggested_artist.as_deref(), Some("Fisher"));
        assert_eq!(hires_rep.suggested_title.as_deref(), Some("Losing It"));

        let corrupt_rep = rep.tracks.iter().find(|t| t.filename == "Broken Track.mp3").unwrap();
        assert!(!corrupt_rep.decode_ok);
        assert!(!corrupt_rep.can_convert_cdj_wav);
        assert!(corrupt_rep.issues.iter().any(|i| i.code == "CORRUPT_DECODE"));

        let clean_res = remove_usb_junk_files(&[junk.clone(), hires.clone()]);
        assert_eq!(clean_res.removed_count, 1);
        assert!(!junk.exists());
        assert!(hires.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_convert_32bit_96khz_wav_to_24bit_48khz_cdj_wav() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dedupp_convert_{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        let wav_path = dir.join("Don Omar - Virtual Diva.wav");
        write_test_wav_32bit_float(&wav_path, 96_000, 1.5);
        write_preserved_dj_tags(
            &wav_path,
            &crate::audio::ExtendedAudioTags {
                artist: Some("Don Omar".into()),
                title: Some("Virtual Diva".into()),
                bpm: Some(128.0),
                musical_key: Some("8A".into()),
                ..Default::default()
            },
        )
        .unwrap();

        let conv = convert_preflight_tracks_to_cdj_wav(&dir, &[wav_path.clone()], 48_000, |_, _, _| {});
        assert_eq!(conv.converted_count, 1, "errors: {:?}", conv.errors);
        assert_eq!(conv.failed_count, 0);
        assert!(conv.backup_dir.is_some());

        // Backup preserved 32-bit file
        let backup_file = PathBuf::from(conv.backup_dir.unwrap()).join("Don Omar - Virtual Diva.wav");
        assert!(backup_file.is_file());

        // Converted file is now 48kHz 24-bit and keeps Artist/Title/BPM/Key
        let rep = run_cabina_preflight(
            &dir,
            &PreflightOptions {
                profile: CabinaHardwareProfile::Cdj2000Nxs2,
                run_acoustic: false,
                target_paths: Some(vec![wav_path.clone()]),
                scope_label: None,
                lang: None,
            },
            None,
            |_| {},
        )
        .unwrap();

        let tr = &rep.tracks[0];
        assert!(tr.decode_ok);
        assert_eq!(tr.sample_rate_hz, 48_000);
        assert_eq!(tr.bit_depth, Some(24));
        assert_eq!(tr.artist.as_deref(), Some("Don Omar"));
        assert_eq!(tr.title.as_deref(), Some("Virtual Diva"));
        assert_eq!(tr.bpm, Some(128.0));
        assert!(!tr.issues.iter().any(|i| i.severity == IssueSeverity::Critical));

        let _ = fs::remove_dir_all(&dir);
    }
}
