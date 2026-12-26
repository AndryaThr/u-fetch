//! Feedback d'un utilisateur (plan 80) : ce que le formulaire envoie et ce que le
//! serveur du site accepte. Les deux côtés partagent ces types et ces limites.

use serde::{Deserialize, Serialize};

pub const TITLE_MAX: usize = 120;
pub const MESSAGE_MAX: usize = 5_000;
/// Étapes, résultat attendu, résultat obtenu : chacun.
pub const DETAIL_MAX: usize = 2_000;
pub const EMAIL_MAX: usize = 254;
/// Version, système et langue : chacun.
pub const TECHNICAL_MAX: usize = 80;
/// Bits à zéro demandés au début de SHA-256(`challenge` + `.` + `answer`).
pub const PROOF_BITS: u32 = 16;
/// Un formulaire rempli plus vite que cela ne l'a pas été par une personne.
pub const MIN_FILL_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum FeedbackKind {
    Bug,
    Improvement,
    Remark,
    Other,
}

impl FeedbackKind {
    pub const ALL: [Self; 4] = [Self::Bug, Self::Improvement, Self::Remark, Self::Other];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Improvement => "improvement",
            Self::Remark => "remark",
            Self::Other => "other",
        }
    }
}

/// D'où part le feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum FeedbackSource {
    Desktop,
    Web,
    Site,
}

impl FeedbackSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Web => "web",
            Self::Site => "site",
        }
    }
}

/// Informations techniques, jointes seulement si la case est cochée.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FeedbackTechnical {
    pub version: String,
    pub system: String,
    pub language: String,
}

/// Ce que l'utilisateur a écrit et coché, rien d'autre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FeedbackDraft {
    pub kind: FeedbackKind,
    pub title: String,
    pub message: String,
    /// Bug seulement, comme `expected` et `actual`.
    #[serde(default)]
    pub steps: String,
    #[serde(default)]
    pub expected: String,
    #[serde(default)]
    pub actual: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub technical: Option<FeedbackTechnical>,
}

/// Demande reçue par `/api/feedback`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackPost {
    #[serde(flatten)]
    pub draft: FeedbackDraft,
    pub source: FeedbackSource,
    pub challenge: String,
    pub answer: u32,
    /// Temps passé sur le formulaire.
    pub elapsed: u64,
    /// Champ piège, caché à l'écran : une personne le laisse vide.
    #[serde(default)]
    pub website: String,
}

/// Réponse de `/api/feedback/challenge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackChallenge {
    pub challenge: String,
}

/// Réponse de `/api/feedback` : le numéro à donner pour une question ou une suppression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FeedbackReceipt {
    pub ticket: String,
}

/// Vrai si l'empreinte commence par [`PROOF_BITS`] bits à zéro.
pub fn proof_holds(digest: &[u8]) -> bool {
    let mut bits = 0;
    for byte in digest {
        bits += byte.leading_zeros();
        if *byte != 0 {
            break;
        }
    }
    bits >= PROOF_BITS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proof_counts_leading_zero_bits() {
        assert!(proof_holds(&[0, 0, 0xff]));
        assert!(!proof_holds(&[0, 1, 0]));
        assert!(!proof_holds(&[1, 0, 0]));
    }
}
