use crate::acoustic::AcousticVerdict;
use crate::audio::AudioMetadata;
use crate::matching::DuplicateGroup;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiLang {
    #[default]
    Es,
    En,
    Fr,
}

impl UiLang {
    pub fn from_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            s if s.starts_with("en") => Self::En,
            s if s.starts_with("fr") => Self::Fr,
            _ => Self::Es,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DedupeCriterion {
    /// Prioriza la mayor calidad técnica (Lossless > MP3 320k > Bitrate > Sample Rate)
    HighestQuality,
    /// Prioriza la fecha de modificación más reciente del archivo
    LatestVersion,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscardItem {
    pub track: AudioMetadata,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DedupeDecision {
    pub group_key: String,
    pub keep: AudioMetadata,
    pub discard: Vec<DiscardItem>,
    pub summary_reason: String,
    #[serde(default)]
    pub reason_kind: String,
}

pub struct DecisionEngine {
    pub criterion: DedupeCriterion,
    pub protect_dj_cues: bool,
    pub lang: UiLang,
}

impl DecisionEngine {
    pub fn new(criterion: DedupeCriterion, protect_dj_cues: bool) -> Self {
        Self::with_lang(criterion, protect_dj_cues, UiLang::Es)
    }

    pub fn with_lang(criterion: DedupeCriterion, protect_dj_cues: bool, lang: UiLang) -> Self {
        Self {
            criterion,
            protect_dj_cues,
            lang,
        }
    }

    /// Evalúa un grupo de duplicados y selecciona al ganador según el criterio configurado
    pub fn decide(&self, group: &DuplicateGroup) -> Option<DedupeDecision> {
        if group.tracks.len() < 2 {
            return None;
        }

        let mut sorted = group.tracks.clone();

        match self.criterion {
            DedupeCriterion::HighestQuality => {
                sorted.sort_by(|a, b| {
                    // 1. Calidad técnica + análisis acústico espectral (si está disponible)
                    let q_cmp = b.effective_quality_score().cmp(&a.effective_quality_score());
                    if q_cmp != std::cmp::Ordering::Equal {
                        return q_cmp;
                    }

                    // 2. Si se activa protección de datos DJ, priorizar temas con Cues/Playlists
                    if self.protect_dj_cues {
                        let dj_cmp = b.dj_info.dj_importance_score().cmp(&a.dj_info.dj_importance_score());
                        if dj_cmp != std::cmp::Ordering::Equal {
                            return dj_cmp;
                        }
                    }

                    // 3. Desempate: fecha más reciente
                    b.modified_time.cmp(&a.modified_time)
                });
            }
            DedupeCriterion::LatestVersion => {
                sorted.sort_by(|a, b| {
                    // 1. Fecha de modificación más reciente
                    let date_cmp = b.modified_time.cmp(&a.modified_time);
                    if date_cmp != std::cmp::Ordering::Equal {
                        return date_cmp;
                    }

                    // 2. Calidad técnica + acústica
                    let q_cmp = b.effective_quality_score().cmp(&a.effective_quality_score());
                    if q_cmp != std::cmp::Ordering::Equal {
                        return q_cmp;
                    }

                    // 3. Score DJ
                    b.dj_info.dj_importance_score().cmp(&a.dj_info.dj_importance_score())
                });
            }
        }

        let winner = sorted.remove(0);
        let mut discard_items = Vec::new();
        let mut first_kind: Option<&'static str> = None;

        for discarded in sorted {
            let (reason, kind) = self.explain_discard(&winner, &discarded);
            if first_kind.is_none() {
                first_kind = Some(kind);
            }
            discard_items.push(DiscardItem {
                track: discarded,
                reason,
            });
        }

        let summary_reason = if let Some(first) = discard_items.first() {
            first.reason.clone()
        } else {
            match self.lang {
                UiLang::Es => "Duplicado identificado".to_string(),
                UiLang::En => "Duplicate identified".to_string(),
                UiLang::Fr => "Doublon identifié".to_string(),
            }
        };

        Some(DedupeDecision {
            group_key: group.key.clone(),
            keep: winner,
            discard: discard_items,
            summary_reason,
            reason_kind: first_kind.unwrap_or("quality").to_string(),
        })
    }

    fn explain_discard(&self, winner: &AudioMetadata, discarded: &AudioMetadata) -> (String, &'static str) {
        let acoustic_defect_reason = discarded.acoustic.as_ref().and_then(|ac| match ac.verdict {
            AcousticVerdict::FakeLossless => Some(match self.lang {
                UiLang::Es => format!(
                    "Calidad real verificada por IA: descartado {} por falso lossless (corte {:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::En => format!(
                    "AI spectral check: discarded {} fake lossless (cutoff {:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::Fr => format!(
                    "Analyse spectrale IA : {} faux lossless écarté (coupure {:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
            }),
            AcousticVerdict::TranscodedLossless => Some(match self.lang {
                UiLang::Es => format!(
                    "Calidad real verificada por IA: descartado {} transcodificado ({:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::En => format!(
                    "AI spectral check: discarded transcoded {} ({:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::Fr => format!(
                    "Analyse spectrale IA : {} transcodé écarté ({:.1} kHz)",
                    discarded.extension.to_uppercase(),
                    ac.cutoff_hz as f32 / 1000.0
                ),
            }),
            AcousticVerdict::FakeHighBitrate => Some(match self.lang {
                UiLang::Es => format!(
                    "Calidad real verificada por IA: descartado falso {}k ({:.1} kHz)",
                    discarded.bitrate_kbps,
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::En => format!(
                    "AI spectral check: discarded fake {}k ({:.1} kHz)",
                    discarded.bitrate_kbps,
                    ac.cutoff_hz as f32 / 1000.0
                ),
                UiLang::Fr => format!(
                    "Analyse spectrale IA : faux {}k écarté ({:.1} kHz)",
                    discarded.bitrate_kbps,
                    ac.cutoff_hz as f32 / 1000.0
                ),
            }),
            AcousticVerdict::MinorClipping => Some(match self.lang {
                UiLang::Es => format!(
                    "Audio más limpio (IA): descartado por clipping digital ({:.0} clip/M)",
                    ac.clipped_per_million
                ),
                UiLang::En => format!(
                    "Cleaner audio (AI): discarded for digital clipping ({:.0} clip/M)",
                    ac.clipped_per_million
                ),
                UiLang::Fr => format!(
                    "Audio plus propre (IA) : écarté pour clipping ({:.0} clip/M)",
                    ac.clipped_per_million
                ),
            }),
            AcousticVerdict::LowDynamicOrCorrupt => Some(match self.lang {
                UiLang::Es => "Archivo sano conservado frente a pista casi muda o corrupta (IA)".to_string(),
                UiLang::En => "Healthy track kept over near-silent or corrupt file (AI)".to_string(),
                UiLang::Fr => "Fichier sain conservé face à une piste quasi muette ou corrompue (IA)".to_string(),
            }),
            AcousticVerdict::VerifiedClean => None,
        });

        let tr_dj = |w: u32, d: u32| -> (String, &'static str) {
            let msg = match self.lang {
                UiLang::Es => format!("Mayor integración DJ (Cues/Playlists): {} vs {}", w, d),
                UiLang::En => format!("Higher DJ integration (Cues/Playlists): {} vs {}", w, d),
                UiLang::Fr => format!("Meilleure intégration DJ (Cues/Playlists) : {} vs {}", w, d),
            };
            (msg, "cues")
        };

        let tr_same_quality_newer = |date: String| -> (String, &'static str) {
            let msg = match self.lang {
                UiLang::Es => format!("Misma calidad, versión más reciente: {}", date),
                UiLang::En => format!("Same quality, newer version: {}", date),
                UiLang::Fr => format!("Même qualité, version plus récente : {}", date),
            };
            (msg, "recent")
        };

        let tr_equal_quality = || -> (String, &'static str) {
            let msg = match self.lang {
                UiLang::Es => "Calidad técnica superior o idéntica".to_string(),
                UiLang::En => "Higher or equal technical quality".to_string(),
                UiLang::Fr => "Qualité technique supérieure ou identique".to_string(),
            };
            (msg, "quality")
        };

        match self.criterion {
            DedupeCriterion::HighestQuality => {
                if let Some(reason) = acoustic_defect_reason.filter(|_| {
                    winner.effective_quality_score() > discarded.effective_quality_score()
                        && (winner.acoustic.as_ref().map(|a| a.verdict) == Some(AcousticVerdict::VerifiedClean)
                            || winner.effective_quality_score() > winner.quality_score() as i64 - 1000)
                }) {
                    return (reason, "quality");
                }
                if winner.is_lossless && !discarded.is_lossless {
                    let msg = match self.lang {
                        UiLang::Es => format!("Conservado Lossless ({}) vs Descartado con pérdida ({})", winner.extension, discarded.extension),
                        UiLang::En => format!("Kept Lossless ({}) vs Discarded lossy ({})", winner.extension, discarded.extension),
                        UiLang::Fr => format!("Lossless conservé ({}) vs Lossy écarté ({})", winner.extension, discarded.extension),
                    };
                    (msg, "quality")
                } else if winner.bitrate_kbps > discarded.bitrate_kbps {
                    let msg = match self.lang {
                        UiLang::Es => format!("Mayor bitrate: {} kbps vs {} kbps", winner.bitrate_kbps, discarded.bitrate_kbps),
                        UiLang::En => format!("Higher bitrate: {} kbps vs {} kbps", winner.bitrate_kbps, discarded.bitrate_kbps),
                        UiLang::Fr => format!("Débit supérieur : {} kbps vs {} kbps", winner.bitrate_kbps, discarded.bitrate_kbps),
                    };
                    (msg, "quality")
                } else if winner.sample_rate_hz > discarded.sample_rate_hz {
                    let msg = match self.lang {
                        UiLang::Es => format!("Mayor frecuencia de muestreo: {} Hz vs {} Hz", winner.sample_rate_hz, discarded.sample_rate_hz),
                        UiLang::En => format!("Higher sample rate: {} Hz vs {} Hz", winner.sample_rate_hz, discarded.sample_rate_hz),
                        UiLang::Fr => format!("Fréquence supérieure : {} Hz vs {} Hz", winner.sample_rate_hz, discarded.sample_rate_hz),
                    };
                    (msg, "quality")
                } else if let (Some(wa), Some(da)) = (&winner.acoustic, &discarded.acoustic) {
                    if wa.acoustic_score > da.acoustic_score {
                        let msg = match self.lang {
                            UiLang::Es => format!("Mayor calidad espectral real: {} vs {}", wa.summary, da.summary),
                            UiLang::En => format!("Higher spectral audio quality: {} vs {}", wa.summary, da.summary),
                            UiLang::Fr => format!("Qualité spectrale supérieure : {} vs {}", wa.summary, da.summary),
                        };
                        (msg, "quality")
                    } else if winner.dj_info.dj_importance_score() > discarded.dj_info.dj_importance_score() {
                        tr_dj(winner.dj_info.dj_importance_score(), discarded.dj_info.dj_importance_score())
                    } else if winner.modified_time > discarded.modified_time {
                        tr_same_quality_newer(winner.modified_time.format("%Y-%m-%d").to_string())
                    } else {
                        tr_equal_quality()
                    }
                } else if winner.dj_info.dj_importance_score() > discarded.dj_info.dj_importance_score() {
                    tr_dj(winner.dj_info.dj_importance_score(), discarded.dj_info.dj_importance_score())
                } else if winner.modified_time > discarded.modified_time {
                    tr_same_quality_newer(winner.modified_time.format("%Y-%m-%d").to_string())
                } else {
                    tr_equal_quality()
                }
            }
            DedupeCriterion::LatestVersion => {
                if winner.modified_time > discarded.modified_time {
                    let msg = match self.lang {
                        UiLang::Es => format!("Fecha más reciente: {} vs {}", winner.modified_time.format("%Y-%m-%d"), discarded.modified_time.format("%Y-%m-%d")),
                        UiLang::En => format!("Newer file date: {} vs {}", winner.modified_time.format("%Y-%m-%d"), discarded.modified_time.format("%Y-%m-%d")),
                        UiLang::Fr => format!("Date plus récente : {} vs {}", winner.modified_time.format("%Y-%m-%d"), discarded.modified_time.format("%Y-%m-%d")),
                    };
                    (msg, "recent")
                } else if winner.effective_quality_score() > discarded.effective_quality_score() {
                    let msg = match self.lang {
                        UiLang::Es => format!("Misma fecha, mayor calidad real: {} kbps ({})", winner.bitrate_kbps, winner.extension),
                        UiLang::En => format!("Same date, higher real quality: {} kbps ({})", winner.bitrate_kbps, winner.extension),
                        UiLang::Fr => format!("Même date, meilleure qualité : {} kbps ({})", winner.bitrate_kbps, winner.extension),
                    };
                    (msg, "quality")
                } else {
                    let msg = match self.lang {
                        UiLang::Es => "Versión más reciente seleccionada".to_string(),
                        UiLang::En => "Latest version selected".to_string(),
                        UiLang::Fr => "Version la plus récente sélectionnée".to_string(),
                    };
                    (msg, "recent")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioFormatTier;
    use chrono::Utc;
    use std::path::PathBuf;

    fn dummy_track(path: &str, tier: AudioFormatTier, bitrate: u32, is_lossless: bool) -> AudioMetadata {
        AudioMetadata {
            path: PathBuf::from(path),
            filename: path.to_string(),
            extension: if is_lossless { "flac".into() } else { "mp3".into() },
            title: Some("Track".into()),
            artist: Some("Artist".into()),
            album: None,
            duration_seconds: 240.0,
            bitrate_kbps: bitrate,
            sample_rate_hz: 44100,
            bit_depth: Some(16),
            file_size_bytes: 10_000_000,
            modified_time: Utc::now(),
            quality_tier: tier,
            is_lossless,
            dj_info: Default::default(),
            acoustic: None,
        }
    }

    #[test]
    fn test_decision_reasons_localized_es_en_fr() {
        let group = DuplicateGroup {
            key: "artist - track".into(),
            tracks: vec![
                dummy_track("a.flac", AudioFormatTier::Lossless, 0, true),
                dummy_track("b.mp3", AudioFormatTier::LossyHigh, 320, false),
            ],
        };

        let es = DecisionEngine::with_lang(DedupeCriterion::HighestQuality, true, UiLang::Es)
            .decide(&group)
            .unwrap();
        assert_eq!(es.reason_kind, "quality");
        assert!(es.summary_reason.contains("Lossless"));

        let en = DecisionEngine::with_lang(DedupeCriterion::HighestQuality, true, UiLang::En)
            .decide(&group)
            .unwrap();
        assert_eq!(en.reason_kind, "quality");
        assert!(en.summary_reason.starts_with("Kept Lossless"));

        let fr = DecisionEngine::with_lang(DedupeCriterion::HighestQuality, true, UiLang::Fr)
            .decide(&group)
            .unwrap();
        assert_eq!(fr.reason_kind, "quality");
        assert!(fr.summary_reason.starts_with("Lossless conservé"));
    }
}
