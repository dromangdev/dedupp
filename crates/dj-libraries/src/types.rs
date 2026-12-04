use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DjSoftwareId {
    #[serde(rename = "rekordbox-pdb")]
    RekordboxPdb,
    #[serde(rename = "rekordbox-xml")]
    RekordboxXml,
    #[serde(rename = "enginedj")]
    EngineDj,
    #[serde(rename = "serato")]
    Serato,
    #[serde(rename = "traktor")]
    Traktor,
    #[serde(rename = "m3u8")]
    M3u8,
}

impl DjSoftwareId {
    pub fn label(&self) -> &'static str {
        match self {
            Self::RekordboxPdb => "Rekordbox USB (CDJ/XDJ · export.pdb)",
            Self::RekordboxXml => "Rekordbox Desktop (rekordbox.xml)",
            Self::EngineDj => "Engine DJ / Denon Prime (m.db)",
            Self::Serato => "Serato DJ (.crate & database V2)",
            Self::Traktor => "Traktor Pro (collection.nml)",
            Self::M3u8 => "VirtualDJ / Universal (.m3u8 + XML)",
        }
    }

    pub fn short_badge(&self) -> &'static str {
        match self {
            Self::RekordboxPdb => "REK PDB",
            Self::RekordboxXml => "REK XML",
            Self::EngineDj => "ENG",
            Self::Serato => "SER",
            Self::Traktor => "TRK",
            Self::M3u8 => "M3U8",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioSourceKind {
    #[serde(rename = "local-file")]
    LocalFile,
    #[serde(rename = "usb-file")]
    UsbFile,
}

/// BeatGrid marker / anchor extracted from DJ software (Rekordbox, Engine DJ, Serato)
/// or edited manually by the DJ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatGridMarker {
    /// Position in seconds from the start of the track.
    pub position_sec: f64,
    /// Instantaneous tempo in BPM at this marker (`0.0` if derived from beat intervals).
    #[serde(default)]
    pub bpm: f64,
    /// 1-based beat index within the bar (`1` = downbeat / 1.1, `2..4` = other beats, `0` = unknown).
    #[serde(default)]
    pub beat_number: u8,
}

/// A hot cue / memory marker associated with a track in the Studio deck or DJ database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCuePoint {
    /// 0-based hot cue slot (0..7 for pads 1-8).
    pub slot: u8,
    /// Position in seconds from the start of the track.
    pub position_sec: f64,
    /// Display label for the cue point.
    #[serde(default)]
    pub name: String,
    /// Hex RGB color string (e.g. "#e8590c").
    #[serde(default)]
    pub color: String,
}

pub const DEFAULT_HOT_CUE_COLORS: [&str; 8] = [
    "#e8590c", "#0b7285", "#2b8a3e", "#d97706",
    "#c92a2a", "#6741d9", "#0c8599", "#e64980",
];

pub fn default_cue_color_hex(slot: u8) -> &'static str {
    DEFAULT_HOT_CUE_COLORS[(slot as usize) % DEFAULT_HOT_CUE_COLORS.len()]
}

pub fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        ) {
            return (r, g, b);
        }
    }
    (232, 89, 12)
}

pub fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Returns true if a cue label looks like an auto-generated Energy cue (e.g. "Energy 4", "Energy 6").
pub fn is_energy_cue_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "energy" {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("energy") {
        let rest = rest.trim_start();
        if let Some(rest) = rest.strip_prefix(':').or(Some(rest)) {
            let digits = rest.trim();
            return !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
        }
    }
    false
}

/// Policy controlling how hot cues (especially auto-generated Energy cues) are handled during export/transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransferCuesMode {
    /// Keep user cues and strip automatic Energy cues (e.g. "Energy 1".."Energy 10").
    #[default]
    UserOnly,
    /// Preserve every cue including Energy cues.
    IncludeAll,
    /// Remove all hot cues so pads 1-8 remain free on the player.
    StripAll,
}

pub fn filter_cues_by_mode(cues: &[StudioCuePoint], mode: TransferCuesMode) -> Vec<StudioCuePoint> {
    match mode {
        TransferCuesMode::IncludeAll => cues.to_vec(),
        TransferCuesMode::UserOnly => cues
            .iter()
            .filter(|c| !is_energy_cue_name(&c.name))
            .cloned()
            .collect(),
        TransferCuesMode::StripAll => Vec::new(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTrack {
    pub id: String,
    pub filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_relative_path: Option<String>,
    pub file_size: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub bpm: f64,
    pub musical_key: String,
    pub duration_sec: u32,
    pub bitrate: u32,
    pub sample_rate: u32,
    pub year: u16,
    pub comment: String,
    pub rating: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_data_url: Option<String>,
    #[serde(default)]
    pub cue_points: Vec<StudioCuePoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat_grid: Vec<BeatGridMarker>,
    pub source_kind: AudioSourceKind,
    pub present_in_formats: Vec<DjSoftwareId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTrackRef {
    pub match_key: String,
    pub title: String,
    pub artist: String,
    pub filename: String,
    pub usb_relative_path: String,
    pub duration_sec: u32,
    pub bpm: f64,
    pub musical_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cue_points: Vec<StudioCuePoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat_grid: Vec<BeatGridMarker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPlaylist {
    pub id: String,
    pub name: String,
    pub format: DjSoftwareId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_persisted: Option<bool>,
    pub tracks: Vec<StudioTrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbFolderStat {
    pub folder: String,
    pub track_count: usize,
    pub total_bytes: u64,
    pub formats: Vec<DjSoftwareId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecStat {
    pub ext: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbStudioSummary {
    pub drive_label: String,
    pub root_path: String,
    pub connected_at: String,
    pub detected_formats: Vec<DjSoftwareId>,
    pub existing_playlists: Vec<StudioPlaylist>,
    pub existing_tracks: Vec<StudioTrack>,
    pub total_files_scanned: usize,
    pub audio_files_count: usize,
    pub total_audio_bytes: u64,
    pub folder_stats: Vec<UsbFolderStat>,
    pub codec_stats: Vec<CodecStat>,
    pub engine_running: bool,
    pub rekordbox_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictStrategy {
    Update,
    Merge,
    Rename,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDiffSummary {
    pub added: Vec<StudioTrack>,
    pub kept: Vec<StudioTrack>,
    pub removed_from_existing: Vec<StudioTrackRef>,
    pub order_changed: bool,
    pub bytes_to_copy: u64,
    pub reused_files_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatConflictReport {
    pub format: DjSoftwareId,
    pub format_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing_playlist: Option<StudioPlaylist>,
    pub strategy: ConflictStrategy,
    pub renamed_title: String,
    pub diff: PlaylistDiffSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioExportProgress {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioExportResult {
    pub exported_formats: Vec<DjSoftwareId>,
    pub written_files: Vec<String>,
    pub copied_audio_files: usize,
    pub reused_audio_files: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_folder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbTransferPlaylistInput {
    pub id: String,
    pub name: String,
    pub source_format: DjSoftwareId,
    #[serde(default)]
    pub target_formats: Vec<DjSoftwareId>,
    pub tracks: Vec<StudioTrackRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbTransferAnalysis {
    pub playlist_count: usize,
    pub total_track_refs: usize,
    pub unique_tracks_count: usize,
    pub existing_on_target_count: usize,
    pub missing_on_source_count: usize,
    pub bytes_to_copy: u64,
    pub colliding_playlists: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbTransferResult {
    pub exported_playlists: usize,
    pub exported_formats: Vec<DjSoftwareId>,
    pub written_files: Vec<String>,
    pub copied_audio_files: usize,
    pub reused_audio_files: usize,
    pub skipped_missing_tracks: usize,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_folder: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_energy_cue_detection_and_filtering() {
        assert!(is_energy_cue_name("Energy 4"));
        assert!(is_energy_cue_name("energy 10"));
        assert!(is_energy_cue_name("  Energy  "));
        assert!(is_energy_cue_name("Energy: 7"));
        assert!(!is_energy_cue_name("Drop"));
        assert!(!is_energy_cue_name("Energy Intro"));
        assert!(!is_energy_cue_name(""));

        let sample = vec![
            StudioCuePoint {
                slot: 0,
                position_sec: 5.0,
                name: "Energy 6".into(),
                color: "#e8590c".into(),
            },
            StudioCuePoint {
                slot: 1,
                position_sec: 32.0,
                name: "Intro Vocal".into(),
                color: "#0b7285".into(),
            },
        ];
        assert_eq!(filter_cues_by_mode(&sample, TransferCuesMode::UserOnly).len(), 1);
        assert_eq!(
            filter_cues_by_mode(&sample, TransferCuesMode::UserOnly)[0].name,
            "Intro Vocal"
        );
        assert_eq!(filter_cues_by_mode(&sample, TransferCuesMode::IncludeAll).len(), 2);
        assert!(filter_cues_by_mode(&sample, TransferCuesMode::StripAll).is_empty());
    }
}
