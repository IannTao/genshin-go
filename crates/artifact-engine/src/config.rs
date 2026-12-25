//! Typed configuration payloads persisted per UID by `genshin-go-core`.
//!
//! These records are serialized into the `*_json` columns of the artifact
//! configuration tables. Every struct uses serde defaults on optional fields so
//! older rows remain readable when later phases add fields.

use serde::{Deserialize, Serialize};

use crate::error::EngineError;

fn default_true() -> bool {
    true
}

fn default_high_level_min() -> u8 {
    16
}

fn default_daily_resin() -> u32 {
    180
}

fn default_planning_days() -> u32 {
    30
}

fn default_resin_per_run() -> u32 {
    20
}

/// Equipment sharing strategy for a multi-team scenario.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentPolicy {
    /// Allow borrowing another character's equipped artifact.
    Borrow,
    /// Only idle artifacts and the character's own equipped ones are usable.
    #[default]
    Protected,
}

/// Allocation strategy across simultaneous demands in a scenario.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AllocationPolicy {
    /// Assign artifacts in demand priority order.
    #[default]
    Priority,
    /// Optimize each demand independently and report conflicts.
    Independent,
}

/// Borrow and allocation policy stored for one simultaneous-use scenario.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScenarioPolicy {
    /// Whether borrowing equipped artifacts across characters is allowed.
    pub equipment: EquipmentPolicy,
    /// Whether demands allocate by priority or independently.
    pub allocation: AllocationPolicy,
}

impl ScenarioPolicy {
    /// Validates the policy record.
    pub fn validate(&self) -> Result<(), EngineError> {
        Ok(())
    }
}

/// One simultaneous-use scenario with a display name and policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScenario {
    /// Stable scenario identity, unique per UID.
    pub scenario_id: String,
    /// Display name shown in the planning view.
    pub name: String,
    /// Borrow and allocation policy for the scenario.
    #[serde(default)]
    pub policy: ScenarioPolicy,
}

impl ArtifactScenario {
    /// Validates identity, display name, and policy.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.scenario_id.trim().is_empty() {
            return Err(EngineError::InvalidConfig(
                "scenario_id must not be empty".into(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(EngineError::InvalidConfig(
                "scenario name must not be empty".into(),
            ));
        }
        self.policy.validate()?;
        Ok(())
    }
}

/// Triage protection settings persisted for one UID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TriageSettings {
    /// Protect every four-star artifact from material suggestions.
    pub protect_four_star: bool,
    /// Protect artifacts at or above [`Self::high_level_min`].
    pub protect_high_level: bool,
    /// Lowest enhancement level covered by high-level protection.
    pub high_level_min: u8,
    /// Protect artifacts currently equipped by any character.
    pub protect_equipped: bool,
}

impl Default for TriageSettings {
    fn default() -> Self {
        Self {
            protect_four_star: default_true(),
            protect_high_level: default_true(),
            high_level_min: default_high_level_min(),
            protect_equipped: default_true(),
        }
    }
}

impl TriageSettings {
    /// Validates the high-level protection threshold.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.high_level_min > crate::model::MAX_ARTIFACT_LEVEL {
            return Err(EngineError::InvalidConfig(format!(
                "high_level_min must be in 0..={}",
                crate::model::MAX_ARTIFACT_LEVEL
            )));
        }
        Ok(())
    }
}

/// Resource-planning state and assumptions persisted for one UID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ResourceState {
    /// Optional manual/auto-filled Sanctifying Elixir budget; `None` defers to
    /// the latest material snapshot.
    pub elixir_budget: Option<u32>,
    /// Optional manual/auto-filled Dust of Enlightenment budget.
    pub dust_budget: Option<u32>,
    /// Progress numerator from `0/6` to `5/6` in the enlightenment guarantee.
    pub enlightenment_progress: u8,
    /// Current enlightenment guarantee stage in `0..=2` (`3`, `3`, `4` hits
    /// after crossing the next six-dust threshold, cycling back to zero).
    pub enlightenment_stage: u8,
    /// Daily natural resin assumed by the farming comparison.
    pub daily_resin: u32,
    /// Horizon in days for the long-term farming comparison.
    pub planning_days: u32,
    /// Resin cost of one domain run.
    pub resin_per_run: u32,
}

impl Default for ResourceState {
    fn default() -> Self {
        Self {
            elixir_budget: None,
            dust_budget: None,
            enlightenment_progress: 0,
            enlightenment_stage: 0,
            daily_resin: default_daily_resin(),
            planning_days: default_planning_days(),
            resin_per_run: default_resin_per_run(),
        }
    }
}

impl ResourceState {
    /// Validates enlightenment progress and farming assumption bounds.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.enlightenment_progress > 5 {
            return Err(EngineError::InvalidConfig(
                "enlightenment_progress must be in 0..=5".into(),
            ));
        }
        if self.enlightenment_stage > 2 {
            return Err(EngineError::InvalidConfig(
                "enlightenment_stage must be in 0..=2".into(),
            ));
        }
        if self.daily_resin == 0 {
            return Err(EngineError::InvalidConfig(
                "daily_resin must be positive".into(),
            ));
        }
        if self.planning_days == 0 {
            return Err(EngineError::InvalidConfig(
                "planning_days must be positive".into(),
            ));
        }
        if self.resin_per_run == 0 {
            return Err(EngineError::InvalidConfig(
                "resin_per_run must be positive".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;

    #[test]
    fn defaults_serialize_and_validate() {
        let triage = TriageSettings::default();
        assert!(triage.protect_four_star);
        assert!(triage.protect_equipped);
        assert!(triage.protect_high_level);
        assert_eq!(triage.high_level_min, 16);
        assert!(triage.validate().is_ok());

        let resource = ResourceState::default();
        assert_eq!(resource.enlightenment_progress, 0);
        assert_eq!(resource.enlightenment_stage, 0);
        assert_eq!(resource.daily_resin, 180);
        assert_eq!(resource.planning_days, 30);
        assert_eq!(resource.resin_per_run, 20);
        assert!(resource.validate().is_ok());

        let parsed: TriageSettings =
            serde_json::from_str(r#"{"protectFourStar":false}"#).expect("partial triage");
        assert!(!parsed.protect_four_star);
        assert_eq!(parsed.high_level_min, 16);

        let parsed: ResourceState =
            serde_json::from_str(r#"{"enlightenmentProgress":3,"enlightenmentStage":2}"#)
                .expect("partial resource");
        assert_eq!(parsed.enlightenment_progress, 3);
        assert_eq!(parsed.enlightenment_stage, 2);
        assert_eq!(parsed.daily_resin, 180);
        let legacy: ResourceState =
            serde_json::from_str(r#"{"enlightenmentProgress":3}"#).expect("legacy resource");
        assert_eq!(legacy.enlightenment_stage, 0);

        let policy = ScenarioPolicy::default();
        assert_eq!(policy.equipment, EquipmentPolicy::Protected);
        assert_eq!(policy.allocation, AllocationPolicy::Priority);
        assert!(policy.validate().is_ok());
    }

    #[test]
    fn validation_rejects_out_of_range_records() {
        let triage = TriageSettings {
            high_level_min: 21,
            ..TriageSettings::default()
        };
        assert!(triage.validate().is_err());

        let resource = ResourceState {
            enlightenment_progress: 6,
            ..ResourceState::default()
        };
        assert!(resource.validate().is_err());
        let resource = ResourceState {
            enlightenment_stage: 3,
            ..ResourceState::default()
        };
        assert!(resource.validate().is_err());
        let resource = ResourceState {
            enlightenment_progress: 5,
            daily_resin: 0,
            ..ResourceState::default()
        };
        assert!(resource.validate().is_err());
        let resource = ResourceState {
            planning_days: 0,
            ..ResourceState::default()
        };
        assert!(resource.validate().is_err());
        let resource = ResourceState {
            resin_per_run: 0,
            ..ResourceState::default()
        };
        assert!(resource.validate().is_err());

        let mut scenario = ArtifactScenario {
            scenario_id: "  ".into(),
            name: "双队同场".into(),
            policy: ScenarioPolicy::default(),
        };
        assert!(scenario.validate().is_err());
        scenario.scenario_id = "scenario-1".into();
        scenario.name.clear();
        assert!(scenario.validate().is_err());
    }
}
