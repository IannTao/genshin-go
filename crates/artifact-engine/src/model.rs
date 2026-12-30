//! Immutable artifact input models and derived substat upgrade state.

use std::{collections::BTreeSet, fmt, str::FromStr};

use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use serde::{Deserialize, Serialize};

use crate::error::EngineError;

/// Highest artifact enhancement level accepted by the model.
pub const MAX_ARTIFACT_LEVEL: u8 = 20;

/// Highest artifact rarity accepted by the model.
pub const MAX_ARTIFACT_RARITY: u8 = 5;

/// Stable local content-hash identity of one artifact.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ArtifactId(String);

impl ArtifactId {
    /// Creates an artifact identity from a non-empty local content hash.
    pub fn new(raw: impl Into<String>) -> Result<Self, EngineError> {
        let raw = raw.into();
        if raw.trim().is_empty() {
            return Err(EngineError::InvalidArtifact(
                "artifact identity must not be empty".into(),
            ));
        }
        Ok(Self(raw))
    }

    /// Returns the identity text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the identity and returns its text.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for ArtifactId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for ArtifactId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for ArtifactId {
    type Err = EngineError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::new(raw)
    }
}

impl TryFrom<String> for ArtifactId {
    type Error = EngineError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::new(raw)
    }
}

impl From<ArtifactId> for String {
    fn from(value: ArtifactId) -> Self {
        value.0
    }
}

/// One active or unactivated artifact substat in GOOD display units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSubstat {
    /// Substat key.
    pub key: StatKey,
    /// Aggregated substat value in display units.
    pub value: f64,
    /// First roll value when recorded by capture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_value: Option<f64>,
    /// Individual roll values when recorded by capture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rolls: Vec<f64>,
}

impl ArtifactSubstat {
    /// Returns whether individual roll values are available.
    pub fn has_rolls(&self) -> bool {
        !self.rolls.is_empty()
    }

    fn validate(&self, label: &str) -> Result<(), EngineError> {
        if !self.value.is_finite() || self.value < 0.0 {
            return Err(EngineError::InvalidArtifact(format!(
                "{label} value must be finite and non-negative"
            )));
        }
        if let Some(initial) = self.initial_value
            && (!initial.is_finite() || initial < 0.0)
        {
            return Err(EngineError::InvalidArtifact(format!(
                "{label} initial value must be finite and non-negative"
            )));
        }
        if self
            .rolls
            .iter()
            .any(|roll| !roll.is_finite() || *roll < 0.0)
        {
            return Err(EngineError::InvalidArtifact(format!(
                "{label} rolls must be finite and non-negative"
            )));
        }
        Ok(())
    }

    fn roll_count(&self) -> u32 {
        u32::try_from(self.rolls.len()).unwrap_or(u32::MAX)
    }
}

/// Immutable artifact snapshot with derived upgrade metadata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    /// Local content-hash identity.
    pub id: ArtifactId,
    /// GOOD artifact set key.
    pub set_key: ArtifactSetKey,
    /// Equipment slot.
    pub slot: SlotKey,
    /// Artifact rarity from one to five stars.
    pub rarity: u8,
    /// Enhancement level from zero to twenty.
    pub level: u8,
    /// Main stat key.
    pub main_stat: StatKey,
    /// Active substats.
    #[serde(default)]
    pub substats: Vec<ArtifactSubstat>,
    /// Pending substats that are not active yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unactivated_substats: Vec<ArtifactSubstat>,
    /// Equipped character key, when equipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<CharacterKey>,
    /// Whether the player locked the artifact.
    #[serde(default)]
    pub locked: bool,
}

/// Conservative range for the inferred initial substat count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubstatCountRange {
    /// Lower bound, always at least three.
    pub min: u8,
    /// Upper bound, always at most four.
    pub max: u8,
}

/// Derived substat upgrade state for one artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradeState {
    /// Best estimate of the initial substat count, either three or four.
    pub initial_substat_count: u8,
    /// Conservative bounds around [`Self::initial_substat_count`].
    pub initial_substat_range: SubstatCountRange,
    /// Enhancement checkpoints already crossed.
    pub upgrade_rolls_used: u8,
    /// Enhancement checkpoints still available for this rarity.
    pub remaining_upgrade_rolls: u8,
    /// Total roll count across active substats when every roll list exists.
    pub total_active_rolls: Option<u32>,
    /// Whether the initial count came from exact roll counts.
    pub exact_rolls: bool,
}

impl Artifact {
    /// Validates rarity, level, substat counts, uniqueness, and numeric values.
    pub fn validate(&self) -> Result<(), EngineError> {
        if !(1..=MAX_ARTIFACT_RARITY).contains(&self.rarity) {
            return Err(EngineError::InvalidArtifact(format!(
                "rarity must be in 1..={MAX_ARTIFACT_RARITY}"
            )));
        }
        if self.level > MAX_ARTIFACT_LEVEL {
            return Err(EngineError::InvalidArtifact(format!(
                "level must be in 0..={MAX_ARTIFACT_LEVEL}"
            )));
        }
        if self.substats.len() > 4 {
            return Err(EngineError::InvalidArtifact(
                "an artifact cannot have more than four active substats".into(),
            ));
        }
        if self.substats.len() + self.unactivated_substats.len() > 4 {
            return Err(EngineError::InvalidArtifact(
                "an artifact cannot have more than four substat slots".into(),
            ));
        }
        let mut active_keys = BTreeSet::new();
        for (index, substat) in self.substats.iter().enumerate() {
            substat.validate(&format!("active substat {}", index + 1))?;
            if !active_keys.insert(substat.key) {
                return Err(EngineError::InvalidArtifact(format!(
                    "duplicate active substat `{}`",
                    substat.key
                )));
            }
        }
        let mut pending_keys = BTreeSet::new();
        for (index, substat) in self.unactivated_substats.iter().enumerate() {
            substat.validate(&format!("unactivated substat {}", index + 1))?;
            if !pending_keys.insert(substat.key) {
                return Err(EngineError::InvalidArtifact(format!(
                    "duplicate unactivated substat `{}`",
                    substat.key
                )));
            }
            if active_keys.contains(&substat.key) {
                return Err(EngineError::InvalidArtifact(format!(
                    "substat `{}` is both active and unactivated",
                    substat.key
                )));
            }
        }
        Ok(())
    }

    /// Derives initial substat count, upgrade checkpoints, and remaining rolls.
    pub fn upgrade_state(&self) -> UpgradeState {
        let roll_counts =
            if !self.substats.is_empty() && self.substats.iter().all(ArtifactSubstat::has_rolls) {
                Some(
                    self.substats
                        .iter()
                        .map(ArtifactSubstat::roll_count)
                        .collect::<Vec<_>>(),
                )
            } else {
                None
            };
        upgrade_state_for(
            self.rarity,
            self.level,
            self.substats.len(),
            roll_counts.as_deref(),
        )
    }
}

/// Derives artifact upgrade and initial-substat metadata from roll counts.
///
/// This is the single authoritative implementation shared by the engine model
/// and persisted snapshot adapters. `roll_counts` is `None` when at least one
/// active substat lacks individual roll detail.
#[must_use]
pub fn upgrade_state_for(
    rarity: u8,
    level: u8,
    active_substat_count: usize,
    roll_counts: Option<&[u32]>,
) -> UpgradeState {
    let max_upgrade_rolls = rarity.min(MAX_ARTIFACT_RARITY);
    let raw_used = level / 4;
    let upgrade_rolls_used = raw_used.min(max_upgrade_rolls);
    let remaining_upgrade_rolls = max_upgrade_rolls.saturating_sub(upgrade_rolls_used);
    let total_active_rolls =
        roll_counts.map(|counts| counts.iter().copied().fold(0_u32, u32::saturating_add));

    if let Some(total) = total_active_rolls {
        let candidate = total.saturating_sub(u32::from(upgrade_rolls_used));
        if (3..=4).contains(&candidate) {
            let count = u8::try_from(candidate).unwrap_or(3);
            return UpgradeState {
                initial_substat_count: count,
                initial_substat_range: SubstatCountRange {
                    min: count,
                    max: count,
                },
                upgrade_rolls_used,
                remaining_upgrade_rolls,
                total_active_rolls,
                exact_rolls: true,
            };
        }
    }

    let (estimate, range) = conservative_initial_state(active_substat_count, upgrade_rolls_used);
    UpgradeState {
        initial_substat_count: estimate,
        initial_substat_range: range,
        upgrade_rolls_used,
        remaining_upgrade_rolls,
        total_active_rolls,
        exact_rolls: false,
    }
}

fn conservative_initial_state(active: usize, upgrade_rolls_used: u8) -> (u8, SubstatCountRange) {
    if upgrade_rolls_used == 0 {
        if active >= 4 {
            (4, SubstatCountRange { min: 4, max: 4 })
        } else if active == 3 {
            (3, SubstatCountRange { min: 3, max: 3 })
        } else {
            (3, SubstatCountRange { min: 3, max: 4 })
        }
    } else if active >= 4 {
        (4, SubstatCountRange { min: 3, max: 4 })
    } else {
        (3, SubstatCountRange { min: 3, max: 4 })
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::test_support::{artifact, slot_key, stat_key, substat};

    #[test]
    fn exact_rolls_derive_three_and_four_initial_substats() {
        let three_line = artifact(
            "three",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            0,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[3.1]),
                substat("critDMG_", 6.2, &[6.2]),
                substat("atk_", 4.7, &[4.7]),
            ],
        );
        let state = three_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert_eq!(state.initial_substat_range.min, 3);
        assert_eq!(state.initial_substat_range.max, 3);
        assert_eq!(state.upgrade_rolls_used, 0);
        assert_eq!(state.remaining_upgrade_rolls, 5);
        assert_eq!(state.total_active_rolls, Some(3));
        assert!(state.exact_rolls);

        let four_line = artifact(
            "four",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            0,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[3.1]),
                substat("critDMG_", 6.2, &[6.2]),
                substat("atk_", 4.7, &[4.7]),
                substat("hp_", 4.7, &[4.7]),
            ],
        );
        let state = four_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 4);
        assert_eq!(state.initial_substat_range.max, 4);
        assert_eq!(state.total_active_rolls, Some(4));
        assert!(state.exact_rolls);
    }

    #[test]
    fn exact_rolls_track_upgrade_checkpoints_to_level_twenty() {
        let upgraded_three_line = artifact(
            "three-plus-four",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            4,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[3.1]),
                substat("critDMG_", 6.2, &[6.2]),
                substat("atk_", 4.7, &[4.7]),
                substat("hp_", 4.7, &[4.7]),
            ],
        );
        let state = upgraded_three_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert_eq!(state.upgrade_rolls_used, 1);
        assert_eq!(state.remaining_upgrade_rolls, 4);

        let maxed_four_line = artifact(
            "four-pluses",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            20,
            stat_key("hp"),
            vec![
                substat("critRate_", 15.0, &[3.1, 3.5, 3.1, 3.5]),
                substat("critDMG_", 12.0, &[7.0, 5.0]),
                substat("atk_", 9.0, &[5.0, 4.0]),
                substat("hp_", 5.0, &[5.0]),
            ],
        );
        let state = maxed_four_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 4);
        assert_eq!(state.upgrade_rolls_used, 5);
        assert_eq!(state.remaining_upgrade_rolls, 0);
        assert_eq!(state.total_active_rolls, Some(9));
        assert!(state.exact_rolls);
    }

    #[test]
    fn four_star_artifacts_cap_upgrade_rolls_at_four() {
        let four_star = artifact(
            "four-star",
            "GladiatorsFinale",
            slot_key("flower"),
            4,
            16,
            stat_key("hp"),
            vec![
                substat("critRate_", 4.0, &[1.0, 1.0]),
                substat("critDMG_", 5.0, &[2.5, 2.5]),
                substat("atk_", 4.0, &[2.0, 2.0]),
                substat("hp_", 3.0, &[1.0, 2.0]),
            ],
        );
        let state = four_star.upgrade_state();
        assert_eq!(state.upgrade_rolls_used, 4);
        assert_eq!(state.remaining_upgrade_rolls, 0);
        assert_eq!(state.initial_substat_count, 4);
        assert!(state.exact_rolls);
    }

    #[test]
    fn missing_rolls_fall_back_to_a_conservative_range_without_panicking() {
        let three_line = artifact(
            "imported-three",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            0,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[]),
                substat("critDMG_", 6.2, &[]),
                substat("atk_", 4.7, &[]),
            ],
        );
        let state = three_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert_eq!(
            (
                state.initial_substat_range.min,
                state.initial_substat_range.max
            ),
            (3, 3)
        );
        assert_eq!(state.total_active_rolls, None);
        assert!(!state.exact_rolls);

        let four_line = artifact(
            "imported-four",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            0,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[]),
                substat("critDMG_", 6.2, &[]),
                substat("atk_", 4.7, &[]),
                substat("hp_", 4.7, &[]),
            ],
        );
        let state = four_line.upgrade_state();
        assert_eq!(state.initial_substat_count, 4);
        assert_eq!(
            (
                state.initial_substat_range.min,
                state.initial_substat_range.max
            ),
            (4, 4)
        );

        let mid_level = artifact(
            "imported-mid",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            12,
            stat_key("hp"),
            vec![
                substat("critRate_", 10.0, &[]),
                substat("critDMG_", 14.0, &[]),
                substat("atk_", 9.0, &[]),
                substat("hp_", 4.7, &[]),
            ],
        );
        let state = mid_level.upgrade_state();
        assert_eq!(state.initial_substat_count, 4);
        assert_eq!(
            (
                state.initial_substat_range.min,
                state.initial_substat_range.max
            ),
            (3, 4)
        );
        assert_eq!(state.upgrade_rolls_used, 3);
        assert_eq!(state.remaining_upgrade_rolls, 2);
        assert!(!state.exact_rolls);

        let sparse = artifact(
            "imported-sparse",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            8,
            stat_key("hp"),
            vec![substat("critRate_", 3.1, &[])],
        );
        let state = sparse.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert!(!state.exact_rolls);
    }

    #[test]
    fn validation_rejects_invalid_rarity_level_counts_and_values() {
        let base = artifact(
            "valid",
            "GladiatorsFinale",
            slot_key("flower"),
            5,
            20,
            stat_key("hp"),
            vec![
                substat("critRate_", 3.1, &[]),
                substat("critDMG_", 6.2, &[]),
                substat("atk_", 4.7, &[]),
                substat("hp_", 4.7, &[]),
            ],
        );
        assert!(base.validate().is_ok());

        let mut bad_rarity = base.clone();
        bad_rarity.rarity = 0;
        assert!(bad_rarity.validate().is_err());

        let mut bad_level = base.clone();
        bad_level.level = 21;
        assert!(bad_level.validate().is_err());

        let mut duplicate = base.clone();
        duplicate.substats[1].key = duplicate.substats[0].key;
        assert!(duplicate.validate().is_err());

        let mut overfull = base.clone();
        overfull.substats.push(substat("eleMas", 16.0, &[]));
        assert!(overfull.validate().is_err());

        let mut negative = base.clone();
        negative.substats[0].value = -0.1;
        assert!(negative.validate().is_err());

        let mut non_finite = base;
        non_finite.substats[0].rolls = vec![f64::NAN];
        assert!(non_finite.validate().is_err());
    }

    #[test]
    fn artifact_id_validates_and_round_trips_serde() {
        assert!(ArtifactId::new("  ").is_err());
        let id = ArtifactId::new("artifact-abc").expect("valid id");
        assert_eq!(id.as_str(), "artifact-abc");
        let encoded = serde_json::to_string(&id).expect("serializes");
        assert_eq!(encoded, "\"artifact-abc\"");
        let decoded: ArtifactId = serde_json::from_str(&encoded).expect("deserializes");
        assert_eq!(decoded, id);
    }
}
