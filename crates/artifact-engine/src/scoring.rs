//! Deterministic artifact scoring with transparent effective-roll and
//! normalized-score outputs.
//!
//! [`ScoringEngine`] precomputes the display-unit tier reference from
//! `genshin-data`'s `artifact_sub_stat_tiers` and `artifact_main_stat_tiers`
//! tables once. Percentage-like stats are stored as fractions in the game data
//! tables and converted to GOOD display percentage points (`value * 100`);
//! flat HP/ATK/DEF/Elemental Mastery values are already in display units.
//!
//! # Formulas
//!
//! For one active substat roll (or the aggregate value when `rolls` is absent):
//!
//! ```text
//! effective_roll = roll_value / max_substat_tier(rarity, stat)
//!                    * max_substat_tier(rarity, stat) / max_substat_tier(5★, stat)
//!                 = roll_value / max_substat_tier(5★, stat)
//! weighted_roll   = effective_roll * weight / 100
//! ```
//!
//! Dividing by the 5★ maximum tier makes one maximum 5★ roll worth `1.0`, so a
//! fully upgraded four-initial-substat 5★ artifact has a theoretical maximum of
//! `9.0` weighted rolls; 4★ values contribute less according to their own tier
//! table. The optional crit-rate cap scales the counted crit-rate share of main
//! stats and substats proportionally before scoring.
//!
//! The normalized score is in `0..=100`:
//!
//! ```text
//! main_ratio    = accepted_main_weight / best_accepted_main_weight   (0..=1)
//! substat_ratio = min(weighted_rolls / 9.0, 1.0)                     (0..=1)
//! normalized    = 100 * (0.30 * main_ratio + 0.70 * substat_ratio)   (0..=100)
//! ```
//!
//! A set score sums `weighted_rolls` across its artifacts, averages the five
//! per-slot normalized scores with missing slots counted as `0`, and applies the
//! crit-rate cap and energy-recharge floor across the combined set.

use std::collections::{BTreeMap, BTreeSet};

use genshin_data::{
    calc::{artifact_main_stat_tiers, artifact_sub_stat_tiers},
    entities::Rarity,
    growth::GrowthTable,
    keys::{ArtifactSetKey, SlotKey, StatKey},
};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{BuildTarget, SetConstraint},
    error::EngineError,
    model::{Artifact, ArtifactId, MAX_ARTIFACT_LEVEL, UpgradeState},
};

/// Number of substat rolls on a maximum-level four-initial-substat 5★ artifact.
pub const FULL_SUBSTAT_ROLLS: f64 = 9.0;

/// Share of the normalized score contributed by main-stat matching.
pub const MAIN_STAT_SCORE_SHARE: f64 = 0.30;

/// Share of the normalized score contributed by weighted substat rolls.
pub const SUBSTAT_SCORE_SHARE: f64 = 0.70;

const EPSILON: f64 = 1e-9;

/// Returns the multiplier that converts one game-data tier value to display units.
///
/// Flat HP, ATK, DEF, and Elemental Mastery stay unscaled; every percentage stat
/// uses fractional game-data values and is multiplied by one hundred.
pub const fn display_unit_scale(stat: StatKey) -> f64 {
    match stat {
        StatKey::Hp | StatKey::Atk | StatKey::Def | StatKey::ElementalMastery => 1.0,
        _ => 100.0,
    }
}

/// Display-unit tier reference derived from one rarity and stat row.
#[derive(Clone, Debug, PartialEq)]
pub struct SubstatTierReference {
    /// Rarity the tiers belong to.
    pub rarity: Rarity,
    /// Substat key.
    pub stat: StatKey,
    /// Every distinct display-unit roll tier from lowest to highest.
    pub tiers: Vec<f64>,
    /// Lowest display-unit tier.
    pub min: f64,
    /// Arithmetic mean of the display-unit tiers.
    pub mean: f64,
    /// Highest display-unit tier (the full-roll denominator).
    pub max: f64,
}

#[derive(Clone, Debug)]
struct MainStatSeries {
    stat: StatKey,
    values_by_level: Vec<Option<f64>>,
}

struct PreparedArtifact<'a> {
    artifact: &'a Artifact,
    main_stat_value: f64,
    main_stat_match: f64,
    crit_rate_total: f64,
    energy_recharge_total: f64,
}

/// Precomputed scoring tables and scoring entry points.
#[derive(Clone, Debug)]
pub struct ScoringEngine {
    substat_tiers: BTreeMap<(u8, StatKey), SubstatTierReference>,
    main_stat_tiers: BTreeMap<(SlotKey, u8), Vec<MainStatSeries>>,
}

impl ScoringEngine {
    /// Builds the engine from one validated growth table.
    pub fn new(growth: &GrowthTable) -> Result<Self, EngineError> {
        let mut substat_tiers = BTreeMap::new();
        for &rarity in Rarity::ALL {
            let series_rows = artifact_sub_stat_tiers(&growth.artifact_sub_stats, rarity)?;
            for series in series_rows {
                let scale = display_unit_scale(series.stat);
                let tiers: Vec<f64> = series.tiers.iter().map(|value| value * scale).collect();
                let min = tiers
                    .first()
                    .copied()
                    .ok_or_else(|| EngineError::MissingTier {
                        table: "artifactSubStats",
                        key: format!("{}:{}", rarity.value(), series.stat),
                    })?;
                let max = tiers
                    .last()
                    .copied()
                    .ok_or_else(|| EngineError::MissingTier {
                        table: "artifactSubStats",
                        key: format!("{}:{}", rarity.value(), series.stat),
                    })?;
                let count = u32::try_from(tiers.len()).map_err(|_| EngineError::MissingTier {
                    table: "artifactSubStats",
                    key: format!("{}:{}", rarity.value(), series.stat),
                })?;
                let mean = tiers.iter().sum::<f64>() / f64::from(count);
                substat_tiers.insert(
                    (rarity.value(), series.stat),
                    SubstatTierReference {
                        rarity,
                        stat: series.stat,
                        tiers,
                        min,
                        mean,
                        max,
                    },
                );
            }
        }

        let mut main_stat_tiers = BTreeMap::new();
        for &rarity in Rarity::ALL {
            for &slot in SlotKey::ALL {
                let series_rows =
                    artifact_main_stat_tiers(&growth.artifact_main_stats, slot, rarity)?;
                let mut entries = Vec::with_capacity(series_rows.len());
                for series in series_rows {
                    let scale = display_unit_scale(series.stat);
                    let mut values_by_level =
                        vec![None; usize::from(MAX_ARTIFACT_LEVEL).saturating_add(1)];
                    for tier in series.tiers {
                        if let Some(cell) = values_by_level.get_mut(usize::from(tier.level)) {
                            *cell = Some(tier.value * scale);
                        }
                    }
                    entries.push(MainStatSeries {
                        stat: series.stat,
                        values_by_level,
                    });
                }
                main_stat_tiers.insert((slot, rarity.value()), entries);
            }
        }

        Ok(Self {
            substat_tiers,
            main_stat_tiers,
        })
    }

    /// Builds the engine from the checked-in baseline growth table.
    pub fn baseline() -> Result<Self, EngineError> {
        Self::new(GrowthTable::baseline()?)
    }

    /// Returns the display-unit tier reference for one rarity and substat.
    pub fn substat_reference(
        &self,
        rarity: Rarity,
        stat: StatKey,
    ) -> Result<&SubstatTierReference, EngineError> {
        self.substat_tiers
            .get(&(rarity.value(), stat))
            .ok_or_else(|| EngineError::MissingTier {
                table: "artifactSubStats",
                key: format!("{}:{stat}", rarity.value()),
            })
    }

    /// Returns the display-unit main-stat value for one slot, rarity, and level.
    pub fn main_stat_value(
        &self,
        slot: SlotKey,
        rarity: Rarity,
        level: u8,
        stat: StatKey,
    ) -> Result<f64, EngineError> {
        let series = self
            .main_stat_tiers
            .get(&(slot, rarity.value()))
            .ok_or_else(|| EngineError::MissingTier {
                table: "artifactMainStats",
                key: format!("{}:{}", rarity.value(), slot),
            })?;
        let entry = series
            .iter()
            .find(|series| series.stat == stat)
            .ok_or(EngineError::InvalidMainStat { slot, stat })?;
        entry
            .values_by_level
            .get(usize::from(level))
            .copied()
            .flatten()
            .ok_or_else(|| EngineError::MissingTier {
                table: "artifactMainStats",
                key: format!("{}:{level}:{stat}", rarity.value()),
            })
    }

    /// Scores one artifact against one build target.
    pub fn score_artifact(
        &self,
        artifact: &Artifact,
        target: &BuildTarget,
    ) -> Result<ArtifactScore, EngineError> {
        let scores = self.score_artifacts(&[artifact], target)?;
        scores
            .into_iter()
            .next()
            .ok_or_else(|| EngineError::InvalidSet("scoring produced no artifact score".into()))
    }

    /// Scores up to five artifacts as one set against one build target.
    pub fn score_set(
        &self,
        artifacts: &[Artifact],
        target: &BuildTarget,
    ) -> Result<SetScore, EngineError> {
        if artifacts.len() > SlotKey::ALL.len() {
            return Err(EngineError::InvalidSet(
                "a set evaluation accepts at most five artifacts".into(),
            ));
        }
        let mut seen_slots = BTreeSet::new();
        for artifact in artifacts {
            if !seen_slots.insert(artifact.slot) {
                return Err(EngineError::InvalidSet(format!(
                    "slot {} appears more than once",
                    artifact.slot
                )));
            }
        }
        let refs: Vec<&Artifact> = artifacts.iter().collect();
        let artifact_scores = self.score_artifacts(&refs, target)?;
        let weighted_rolls: f64 = artifact_scores
            .iter()
            .map(|score| score.weighted_rolls)
            .sum();
        let normalized_sum: f64 = artifact_scores
            .iter()
            .map(|score| score.normalized_score)
            .sum();
        let slot_count = f64::from(
            u32::try_from(SlotKey::ALL.len())
                .map_err(|_| EngineError::InvalidSet("slot count overflow".into()))?,
        );
        let normalized_score = normalized_sum / slot_count;

        let crit_rate_total: f64 = artifact_scores
            .iter()
            .map(|score| score.crit_rate_total)
            .sum();
        let crit_rate_counted: f64 = artifact_scores
            .iter()
            .map(|score| score.crit_rate_counted)
            .sum();
        let crit_rate_capped = target
            .crit_rate_cap
            .is_some_and(|cap| crit_rate_total > cap + EPSILON);
        let crit_rate_excess = target
            .crit_rate_cap
            .map_or(0.0, |cap| (crit_rate_total - cap).max(0.0));

        let energy_recharge_total: f64 = artifact_scores
            .iter()
            .map(|score| score.energy_recharge_total)
            .sum();
        let energy_recharge_shortfall = target
            .energy_recharge_min
            .map_or(0.0, |minimum| (minimum - energy_recharge_total).max(0.0));
        let meets_energy_recharge_min = target
            .energy_recharge_min
            .is_none_or(|minimum| energy_recharge_total + EPSILON >= minimum);

        let mut set_counts = BTreeMap::<ArtifactSetKey, usize>::new();
        for artifact in artifacts {
            *set_counts.entry(artifact.set_key.clone()).or_insert(0) += 1;
        }
        let set_constraint_satisfied = match &target.set_constraint {
            SetConstraint::Any => true,
            SetConstraint::FourPiece { set_key } => {
                set_counts.get(set_key).copied().unwrap_or(0) >= 4
            }
            SetConstraint::TwoPlusTwo { first, second } => {
                set_counts.get(first).copied().unwrap_or(0) >= 2
                    && set_counts.get(second).copied().unwrap_or(0) >= 2
            }
        };
        let missing_slots = SlotKey::ALL
            .iter()
            .copied()
            .filter(|slot| !seen_slots.contains(slot))
            .collect();

        Ok(SetScore {
            weighted_rolls,
            normalized_score,
            artifact_scores,
            slots_evaluated: seen_slots.len(),
            missing_slots,
            set_constraint_satisfied,
            set_counts,
            crit_rate_total,
            crit_rate_counted,
            crit_rate_capped,
            crit_rate_excess,
            energy_recharge_total,
            energy_recharge_min: target.energy_recharge_min,
            energy_recharge_shortfall,
            meets_energy_recharge_min,
        })
    }

    fn score_artifacts(
        &self,
        artifacts: &[&Artifact],
        target: &BuildTarget,
    ) -> Result<Vec<ArtifactScore>, EngineError> {
        target.validate()?;
        let mut prepared = Vec::with_capacity(artifacts.len());
        for artifact in artifacts {
            prepared.push(self.prepare_artifact(artifact, target)?);
        }
        let total_crit_rate: f64 = prepared.iter().map(|item| item.crit_rate_total).sum();
        let crit_scale = target.crit_rate_cap.map_or(1.0, |cap| {
            if total_crit_rate > cap + EPSILON && total_crit_rate > 0.0 {
                (cap / total_crit_rate).clamp(0.0, 1.0)
            } else {
                1.0
            }
        });
        prepared
            .iter()
            .map(|item| self.score_prepared(item, target, crit_scale))
            .collect()
    }

    fn prepare_artifact<'a>(
        &self,
        artifact: &'a Artifact,
        target: &BuildTarget,
    ) -> Result<PreparedArtifact<'a>, EngineError> {
        artifact.validate()?;
        let rarity = Rarity::from_value(artifact.rarity)?;
        let main_stat_value =
            self.main_stat_value(artifact.slot, rarity, artifact.level, artifact.main_stat)?;
        let max_main_weight = target.max_main_stat_weight(artifact.slot);
        let main_stat_match = if max_main_weight == 0 {
            0.0
        } else {
            f64::from(target.main_stat_weight(artifact.slot, artifact.main_stat))
                / f64::from(max_main_weight)
        };
        let mut crit_rate_total = if artifact.main_stat == StatKey::CritRate {
            main_stat_value
        } else {
            0.0
        };
        let mut energy_recharge_total = if artifact.main_stat == StatKey::EnergyRecharge {
            main_stat_value
        } else {
            0.0
        };
        for substat in &artifact.substats {
            if substat.key == StatKey::CritRate {
                crit_rate_total += substat.value;
            }
            if substat.key == StatKey::EnergyRecharge {
                energy_recharge_total += substat.value;
            }
        }
        Ok(PreparedArtifact {
            artifact,
            main_stat_value,
            main_stat_match,
            crit_rate_total,
            energy_recharge_total,
        })
    }

    fn score_prepared(
        &self,
        item: &PreparedArtifact<'_>,
        target: &BuildTarget,
        crit_scale: f64,
    ) -> Result<ArtifactScore, EngineError> {
        let rarity = Rarity::from_value(item.artifact.rarity)?;
        let mut contributions = Vec::with_capacity(item.artifact.substats.len());
        let mut weighted_rolls = 0.0;
        for substat in &item.artifact.substats {
            let mut effective_rolls = if substat.has_rolls() {
                let mut total = 0.0;
                for roll in &substat.rolls {
                    total += self.effective_rolls(rarity, substat.key, *roll)?;
                }
                total
            } else {
                self.effective_rolls(rarity, substat.key, substat.value)?
            };
            if substat.key == StatKey::CritRate {
                effective_rolls *= crit_scale;
            }
            let weight = target.substat_weight(substat.key);
            let weighted = effective_rolls * f64::from(weight) / 100.0;
            weighted_rolls += weighted;
            contributions.push(SubstatContribution {
                stat: substat.key,
                value: substat.value,
                effective_rolls,
                weight,
                weighted_rolls: weighted,
            });
        }
        let substat_ratio = (weighted_rolls / FULL_SUBSTAT_ROLLS).clamp(0.0, 1.0);
        let normalized_score = (MAIN_STAT_SCORE_SHARE * item.main_stat_match
            + SUBSTAT_SCORE_SHARE * substat_ratio)
            * 100.0;
        let crit_rate_counted = item.crit_rate_total * crit_scale;
        let energy_recharge_shortfall = target.energy_recharge_min.map_or(0.0, |minimum| {
            (minimum - item.energy_recharge_total).max(0.0)
        });
        let meets_energy_recharge_min = target
            .energy_recharge_min
            .is_none_or(|minimum| item.energy_recharge_total + EPSILON >= minimum);
        Ok(ArtifactScore {
            artifact_id: item.artifact.id.clone(),
            slot: item.artifact.slot,
            main_stat: item.artifact.main_stat,
            main_stat_value: item.main_stat_value,
            main_stat_match: item.main_stat_match,
            weighted_rolls,
            normalized_score,
            contributions,
            crit_rate_total: item.crit_rate_total,
            crit_rate_counted,
            crit_rate_capped: item.crit_rate_total > crit_rate_counted + EPSILON,
            crit_rate_excess: (item.crit_rate_total - crit_rate_counted).max(0.0),
            energy_recharge_total: item.energy_recharge_total,
            energy_recharge_min: target.energy_recharge_min,
            energy_recharge_shortfall,
            meets_energy_recharge_min,
            upgrade_state: item.artifact.upgrade_state(),
        })
    }

    fn effective_rolls(
        &self,
        artifact_rarity: Rarity,
        stat: StatKey,
        value: f64,
    ) -> Result<f64, EngineError> {
        let own = self.substat_reference(artifact_rarity, stat)?;
        let standard = self.substat_reference(Rarity::Five, stat)?;
        if own.max <= 0.0 || standard.max <= 0.0 {
            return Err(EngineError::MissingTier {
                table: "artifactSubStats",
                key: format!("{}:{stat}", artifact_rarity.value()),
            });
        }
        let own_rarity_rolls = value / own.max;
        let cross_rarity_scale = own.max / standard.max;
        Ok(own_rarity_rolls * cross_rarity_scale)
    }
}

/// One active substat's transparent score contribution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubstatContribution {
    /// Substat key.
    pub stat: StatKey,
    /// Aggregated display-unit value from the artifact.
    pub value: f64,
    /// Effective 5★-equivalent rolls counted after the crit-rate cap.
    pub effective_rolls: f64,
    /// Build target substat weight in `0..=100`.
    pub weight: u8,
    /// Effective rolls times weight divided by one hundred.
    pub weighted_rolls: f64,
}

/// Complete single-artifact score with explainable components.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScore {
    /// Artifact content identity.
    pub artifact_id: ArtifactId,
    /// Artifact slot.
    pub slot: SlotKey,
    /// Artifact main stat.
    pub main_stat: StatKey,
    /// Main-stat value at the artifact's rarity and level in display units.
    pub main_stat_value: f64,
    /// Accepted main weight divided by the slot's best accepted weight.
    pub main_stat_match: f64,
    /// Weighted effective substat rolls.
    pub weighted_rolls: f64,
    /// Normalized main-plus-substat score in `0..=100`.
    pub normalized_score: f64,
    /// Per-substat contribution breakdown.
    pub contributions: Vec<SubstatContribution>,
    /// Artifact-layer crit rate before capping.
    pub crit_rate_total: f64,
    /// Artifact-layer crit rate counted after capping.
    pub crit_rate_counted: f64,
    /// Whether this artifact's crit-rate contribution was reduced by the cap.
    pub crit_rate_capped: bool,
    /// Artifact-layer crit rate discarded by the cap.
    pub crit_rate_excess: f64,
    /// Artifact-layer energy recharge from main stat and substats.
    pub energy_recharge_total: f64,
    /// Configured energy-recharge floor, when any.
    pub energy_recharge_min: Option<f64>,
    /// Shortfall below the configured energy-recharge floor.
    pub energy_recharge_shortfall: f64,
    /// Whether this artifact alone reaches the energy-recharge floor.
    pub meets_energy_recharge_min: bool,
    /// Derived initial substat and upgrade roll state.
    pub upgrade_state: UpgradeState,
}

/// Complete set score across up to five slots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetScore {
    /// Sum of weighted effective substat rolls across scored artifacts.
    pub weighted_rolls: f64,
    /// Average of five slot scores with missing slots counted as zero.
    pub normalized_score: f64,
    /// Per-slot artifact scores under the combined-set cap context.
    pub artifact_scores: Vec<ArtifactScore>,
    /// Number of slots present in this evaluation.
    pub slots_evaluated: usize,
    /// Slots not covered by the supplied artifacts.
    pub missing_slots: Vec<SlotKey>,
    /// Whether the supplied artifacts satisfy the target set constraint.
    pub set_constraint_satisfied: bool,
    /// Number of supplied artifacts per set key.
    pub set_counts: BTreeMap<ArtifactSetKey, usize>,
    /// Combined artifact-layer crit rate before capping.
    pub crit_rate_total: f64,
    /// Combined artifact-layer crit rate counted after capping.
    pub crit_rate_counted: f64,
    /// Whether the combined crit rate exceeded the configured cap.
    pub crit_rate_capped: bool,
    /// Combined crit rate discarded by the cap.
    pub crit_rate_excess: f64,
    /// Combined artifact-layer energy recharge.
    pub energy_recharge_total: f64,
    /// Configured energy-recharge floor, when any.
    pub energy_recharge_min: Option<f64>,
    /// Shortfall below the configured energy-recharge floor.
    pub energy_recharge_shortfall: f64,
    /// Whether the combined set reaches the energy-recharge floor.
    pub meets_energy_recharge_min: bool,
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "scoring fixture and assertion helpers fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::{
        templates::element_damage_stat,
        test_support::{artifact, crit_target, stat_key, substat, target_with_weights},
    };

    fn assert_close(left: f64, right: f64) {
        assert!(
            (left - right).abs() <= 1e-6,
            "expected {left} to be close to {right}"
        );
    }

    fn slot_main(slot: SlotKey) -> StatKey {
        match slot {
            SlotKey::Flower => StatKey::Hp,
            SlotKey::Plume => StatKey::Atk,
            SlotKey::Sands => StatKey::AtkPercent,
            SlotKey::Goblet => StatKey::PyroDamageBonus,
            SlotKey::Circlet => StatKey::CritRate,
        }
    }

    fn empty_slot_artifact(id: &str, set: &str, slot: SlotKey) -> Artifact {
        artifact(id, set, slot, 5, 0, slot_main(slot), Vec::new())
    }

    #[test]
    fn tier_reference_reads_five_and_four_star_tables_in_display_units() {
        let engine = ScoringEngine::baseline().expect("baseline scoring engine");
        let growth = GrowthTable::baseline().expect("baseline growth table");
        for rarity in [Rarity::Four, Rarity::Five] {
            let crit_series = artifact_sub_stat_tiers(&growth.artifact_sub_stats, rarity)
                .expect("crit series")
                .into_iter()
                .find(|series| series.stat == StatKey::CritRate)
                .expect("crit tier row");
            let raw_max = crit_series.tiers.last().copied().expect("max tier");
            let raw_min = crit_series.tiers.first().copied().expect("min tier");
            let raw_mean = crit_series.tiers.iter().sum::<f64>()
                / f64::from(u32::try_from(crit_series.tiers.len()).expect("tier count"));
            let reference = engine
                .substat_reference(rarity, StatKey::CritRate)
                .expect("crit reference");
            assert_eq!(reference.rarity, rarity);
            assert_close(reference.max, raw_max * 100.0);
            assert_close(reference.min, raw_min * 100.0);
            assert_close(reference.mean, raw_mean * 100.0);

            let hp_series = artifact_sub_stat_tiers(&growth.artifact_sub_stats, rarity)
                .expect("hp series")
                .into_iter()
                .find(|series| series.stat == StatKey::Hp)
                .expect("hp tier row");
            let hp_reference = engine
                .substat_reference(rarity, StatKey::Hp)
                .expect("hp reference");
            assert_close(
                hp_reference.max,
                hp_series.tiers.last().copied().expect("hp max"),
            );
        }

        let main_series =
            artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Goblet, Rarity::Four)
                .expect("main series")
                .into_iter()
                .find(|series| series.stat == StatKey::PyroDamageBonus)
                .expect("pyro series");
        let level_sixteen = main_series
            .tiers
            .iter()
            .find(|tier| tier.level == 16)
            .expect("four-star level 16");
        assert_close(
            engine
                .main_stat_value(SlotKey::Goblet, Rarity::Four, 16, StatKey::PyroDamageBonus)
                .expect("four-star main value"),
            level_sixteen.value * 100.0,
        );
        let five_star_flower =
            artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Flower, Rarity::Five)
                .expect("flower series")
                .into_iter()
                .find(|series| series.stat == StatKey::Hp)
                .expect("hp main series");
        let level_twenty = five_star_flower
            .tiers
            .iter()
            .find(|tier| tier.level == 20)
            .expect("five-star level 20");
        assert_close(
            engine
                .main_stat_value(SlotKey::Flower, Rarity::Five, 20, StatKey::Hp)
                .expect("five-star main value"),
            level_twenty.value,
        );
    }

    #[test]
    fn weighted_rolls_follow_tier_max_and_weights_with_rolls_or_values() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let crit_rate = engine
            .substat_reference(Rarity::Five, StatKey::CritRate)
            .expect("crit rate ref");
        let crit_damage = engine
            .substat_reference(Rarity::Five, StatKey::CritDamage)
            .expect("crit damage ref");
        let atk_percent = engine
            .substat_reference(Rarity::Five, StatKey::AtkPercent)
            .expect("atk ref");
        let target = target_with_weights(
            "weighted",
            &[("critRate_", 100), ("critDMG_", 80), ("atk_", 50)],
            None,
            None,
        );
        let relic = artifact(
            "weighted",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![
                substat(
                    "critRate_",
                    crit_rate.max + crit_rate.min,
                    &[crit_rate.max, crit_rate.min],
                ),
                substat("critDMG_", crit_damage.max, &[crit_damage.max]),
                substat("atk_", atk_percent.max * 0.5, &[]),
            ],
        );
        let score = engine
            .score_artifact(&relic, &target)
            .expect("weighted score");
        let expected = (1.0 + crit_rate.min / crit_rate.max) + 0.8 + 0.25;
        assert_close(score.weighted_rolls, expected);
        assert_eq!(score.contributions.len(), 3);
        assert_close(
            score.contributions[0].effective_rolls,
            1.0 + crit_rate.min / crit_rate.max,
        );
        assert_close(score.contributions[1].weighted_rolls, 0.8);
        assert_close(score.contributions[2].weighted_rolls, 0.25);
        assert_close(score.main_stat_match, 1.0);
        assert_close(
            score.main_stat_value,
            engine
                .main_stat_value(SlotKey::Flower, Rarity::Five, 20, StatKey::Hp)
                .expect("main value"),
        );
        assert_close(
            score.normalized_score,
            (0.30 + 0.70 * (expected / FULL_SUBSTAT_ROLLS)) * 100.0,
        );
        assert!(!score.crit_rate_capped);
        assert!(score.meets_energy_recharge_min);
    }

    #[test]
    fn theoretical_max_artifact_scores_one_hundred_and_zero_rolls_scores_main_only() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let crit_rate = engine
            .substat_reference(Rarity::Five, StatKey::CritRate)
            .expect("crit rate ref");
        let crit_damage = engine
            .substat_reference(Rarity::Five, StatKey::CritDamage)
            .expect("crit damage ref");
        let atk_percent = engine
            .substat_reference(Rarity::Five, StatKey::AtkPercent)
            .expect("atk ref");
        let elemental_mastery = engine
            .substat_reference(Rarity::Five, StatKey::ElementalMastery)
            .expect("em ref");
        let target = target_with_weights(
            "perfect",
            &[
                ("critRate_", 100),
                ("critDMG_", 100),
                ("atk_", 100),
                ("eleMas", 100),
            ],
            None,
            None,
        );
        let perfect = artifact(
            "perfect",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![
                substat("critRate_", crit_rate.max * 4.0, &[crit_rate.max; 4]),
                substat("critDMG_", crit_damage.max * 2.0, &[crit_damage.max; 2]),
                substat("atk_", atk_percent.max * 2.0, &[atk_percent.max; 2]),
                substat("eleMas", elemental_mastery.max, &[elemental_mastery.max]),
            ],
        );
        let score = engine
            .score_artifact(&perfect, &target)
            .expect("perfect score");
        assert_close(score.weighted_rolls, FULL_SUBSTAT_ROLLS);
        assert_close(score.normalized_score, 100.0);

        let bare = artifact(
            "bare",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            Vec::new(),
        );
        let bare_score = engine.score_artifact(&bare, &target).expect("bare score");
        assert_close(bare_score.weighted_rolls, 0.0);
        assert_close(bare_score.normalized_score, 30.0);

        let wrong_goblet = artifact(
            "wrong-goblet",
            "GladiatorsFinale",
            SlotKey::Goblet,
            5,
            20,
            StatKey::HydroDamageBonus,
            Vec::new(),
        );
        let mistargeted = engine
            .score_artifact(&wrong_goblet, &crit_target("goblet"))
            .expect("mismatched main score");
        assert_close(mistargeted.main_stat_match, 0.0);
        assert_close(mistargeted.normalized_score, 0.0);

        let partial_main = artifact(
            "er-sands",
            "EmblemOfSeveredFate",
            SlotKey::Sands,
            5,
            20,
            StatKey::EnergyRecharge,
            Vec::new(),
        );
        let partial_target = crit_target("sands");
        let partial = engine
            .score_artifact(&partial_main, &partial_target)
            .expect("partial main score");
        assert_close(partial.main_stat_match, 0.7);
        assert_close(partial.normalized_score, 21.0);
    }

    #[test]
    fn crit_rate_cap_scales_single_and_combined_crit_contributions() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let crit_rate = engine
            .substat_reference(Rarity::Five, StatKey::CritRate)
            .expect("crit rate ref");
        let uncapped_target = target_with_weights("uncapped", &[("critRate_", 100)], None, None);
        let capped_target = target_with_weights("capped", &[("critRate_", 100)], Some(20.0), None);

        let six_rolls = artifact(
            "six-rolls",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat(
                "critRate_",
                crit_rate.max * 6.0,
                &[crit_rate.max; 6],
            )],
        );
        let nine_rolls = artifact(
            "nine-rolls",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat(
                "critRate_",
                crit_rate.max * 9.0,
                &[crit_rate.max; 9],
            )],
        );
        let uncapped = engine
            .score_artifact(&six_rolls, &uncapped_target)
            .expect("uncapped");
        let capped_six = engine
            .score_artifact(&six_rolls, &capped_target)
            .expect("capped six");
        let capped_nine = engine
            .score_artifact(&nine_rolls, &capped_target)
            .expect("capped nine");
        assert_close(uncapped.weighted_rolls, 6.0);
        assert_close(capped_six.crit_rate_total, crit_rate.max * 6.0);
        assert_close(capped_six.crit_rate_counted, 20.0);
        assert_close(capped_six.crit_rate_excess, crit_rate.max * 6.0 - 20.0);
        assert_close(capped_six.weighted_rolls, 20.0 / crit_rate.max);
        assert!(capped_six.crit_rate_capped);
        assert_close(capped_nine.weighted_rolls, capped_six.weighted_rolls);
        assert_close(capped_nine.crit_rate_counted, 20.0);

        let mut target = capped_target;
        target.set_constraint = SetConstraint::Any;
        let first = artifact(
            "first",
            "SetA",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat("critRate_", 15.0, &[])],
        );
        let second = artifact(
            "second",
            "SetA",
            SlotKey::Plume,
            5,
            20,
            StatKey::Atk,
            vec![substat("critRate_", 15.0, &[])],
        );
        let set_score = engine
            .score_set(&[first, second], &target)
            .expect("capped set");
        assert!(set_score.crit_rate_capped);
        assert_close(set_score.crit_rate_total, 30.0);
        assert_close(set_score.crit_rate_counted, 20.0);
        assert_close(set_score.crit_rate_excess, 10.0);
        assert_close(set_score.weighted_rolls, 20.0 / crit_rate.max);
        for score in &set_score.artifact_scores {
            assert_close(score.crit_rate_counted, 10.0);
            assert!(score.crit_rate_capped);
        }
    }

    #[test]
    fn energy_recharge_floor_checks_single_artifact_and_combined_set() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let er_value = engine
            .main_stat_value(SlotKey::Sands, Rarity::Five, 20, StatKey::EnergyRecharge)
            .expect("ER main value");
        assert!(er_value > 0.0);
        let sands = artifact(
            "er-sands",
            "EmblemOfSeveredFate",
            SlotKey::Sands,
            5,
            20,
            StatKey::EnergyRecharge,
            Vec::new(),
        );
        let failing = target_with_weights("er", &[("critRate_", 100)], None, Some(80.0));
        let score = engine
            .score_artifact(&sands, &failing)
            .expect("short score");
        assert_close(score.energy_recharge_total, er_value);
        assert_close(score.energy_recharge_shortfall, 80.0 - er_value);
        assert!(!score.meets_energy_recharge_min);

        let passing = target_with_weights("er", &[("critRate_", 100)], None, Some(40.0));
        let score = engine
            .score_artifact(&sands, &passing)
            .expect("passing score");
        assert!(score.meets_energy_recharge_min);
        assert_close(score.energy_recharge_shortfall, 0.0);

        let no_floor = target_with_weights("er", &[("critRate_", 100)], None, None);
        let score = engine
            .score_artifact(&sands, &no_floor)
            .expect("unbounded score");
        assert!(score.meets_energy_recharge_min);
        assert_close(score.energy_recharge_shortfall, 0.0);

        let flower = artifact(
            "flower-er",
            "EmblemOfSeveredFate",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat("enerRech_", 30.0, &[])],
        );
        let set_pass = engine
            .score_set(&[sands.clone(), flower.clone()], &failing)
            .expect("set ER pass");
        assert!(set_pass.meets_energy_recharge_min);
        assert_close(set_pass.energy_recharge_total, er_value + 30.0);
        assert_close(set_pass.energy_recharge_shortfall, 0.0);

        let stricter = target_with_weights("er", &[("critRate_", 100)], None, Some(120.0));
        let set_fail = engine
            .score_set(&[sands, flower], &stricter)
            .expect("set ER fail");
        assert!(!set_fail.meets_energy_recharge_min);
        assert_close(
            set_fail.energy_recharge_shortfall,
            120.0 - (er_value + 30.0),
        );
    }

    #[test]
    fn set_constraints_cover_four_piece_two_plus_two_any_and_slot_coverage() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let base_target = crit_target("sets");

        let build = |sets: &[(&str, SlotKey)]| -> Vec<Artifact> {
            sets.iter()
                .enumerate()
                .map(|(index, &(set, slot))| {
                    empty_slot_artifact(&format!("art-{index}"), set, slot)
                })
                .collect()
        };

        let four_plus_one = build(&[
            ("SetA", SlotKey::Flower),
            ("SetA", SlotKey::Plume),
            ("SetA", SlotKey::Sands),
            ("SetA", SlotKey::Goblet),
            ("SetB", SlotKey::Circlet),
        ]);
        let three_plus_two = build(&[
            ("SetA", SlotKey::Flower),
            ("SetA", SlotKey::Plume),
            ("SetA", SlotKey::Sands),
            ("SetB", SlotKey::Goblet),
            ("SetB", SlotKey::Circlet),
        ]);
        let mut four_target = base_target.clone();
        four_target.set_constraint = SetConstraint::FourPiece {
            set_key: crate::test_support::set_key("SetA"),
        };
        let satisfied = engine
            .score_set(&four_plus_one, &four_target)
            .expect("four-piece set");
        assert!(satisfied.set_constraint_satisfied);
        assert_eq!(satisfied.slots_evaluated, 5);
        assert_eq!(satisfied.missing_slots.len(), 0);
        assert_close(satisfied.normalized_score, 30.0);
        let unsatisfied = engine
            .score_set(&three_plus_two, &four_target)
            .expect("four-piece fail");
        assert!(!unsatisfied.set_constraint_satisfied);

        let mut two_target = base_target.clone();
        two_target.set_constraint = SetConstraint::TwoPlusTwo {
            first: crate::test_support::set_key("SetA"),
            second: crate::test_support::set_key("SetB"),
        };
        let two_plus_two = build(&[
            ("SetA", SlotKey::Flower),
            ("SetA", SlotKey::Plume),
            ("SetB", SlotKey::Sands),
            ("SetB", SlotKey::Goblet),
            ("SetC", SlotKey::Circlet),
        ]);
        let satisfied = engine
            .score_set(&two_plus_two, &two_target)
            .expect("two-plus-two set");
        assert!(satisfied.set_constraint_satisfied);
        let incomplete = build(&[
            ("SetA", SlotKey::Flower),
            ("SetA", SlotKey::Plume),
            ("SetB", SlotKey::Sands),
            ("SetC", SlotKey::Goblet),
            ("SetC", SlotKey::Circlet),
        ]);
        let unsatisfied = engine
            .score_set(&incomplete, &two_target)
            .expect("two-plus-two fail");
        assert!(!unsatisfied.set_constraint_satisfied);

        let partial = build(&[("SetA", SlotKey::Flower), ("SetB", SlotKey::Plume)]);
        let partial_score = engine
            .score_set(&partial, &base_target)
            .expect("partial set");
        assert!(partial_score.set_constraint_satisfied);
        assert_eq!(partial_score.slots_evaluated, 2);
        assert_eq!(partial_score.missing_slots.len(), 3);
        assert_eq!(partial_score.set_counts.values().sum::<usize>(), 2);
        assert_close(partial_score.normalized_score, 12.0);

        let duplicate = vec![
            empty_slot_artifact("dup-1", "SetA", SlotKey::Flower),
            empty_slot_artifact("dup-2", "SetA", SlotKey::Flower),
        ];
        assert!(matches!(
            engine.score_set(&duplicate, &base_target),
            Err(EngineError::InvalidSet(_))
        ));
        let mut too_many = four_plus_one;
        too_many.push(empty_slot_artifact("extra", "SetA", SlotKey::Circlet));
        assert!(matches!(
            engine.score_set(&too_many, &base_target),
            Err(EngineError::InvalidSet(_))
        ));
    }

    #[test]
    fn normalized_scores_compare_builds_and_scale_four_star_rolls() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let crit_rate = engine
            .substat_reference(Rarity::Five, StatKey::CritRate)
            .expect("crit rate ref");
        let four_crit_rate = engine
            .substat_reference(Rarity::Four, StatKey::CritRate)
            .expect("four-star crit rate ref");
        let hp_percent = engine
            .substat_reference(Rarity::Five, StatKey::HpPercent)
            .expect("hp ref");
        let crit_build = target_with_weights("crit", &[("critRate_", 100)], Some(100.0), None);
        let hp_build = target_with_weights("hp", &[("hp_", 100)], Some(100.0), None);
        let crit_piece = artifact(
            "crit-piece",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat(
                "critRate_",
                crit_rate.max * 4.0,
                &[crit_rate.max; 4],
            )],
        );
        let hp_piece = artifact(
            "hp-piece",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat("hp_", hp_percent.max * 4.0, &[hp_percent.max; 4])],
        );
        let crit_for_crit = engine
            .score_artifact(&crit_piece, &crit_build)
            .expect("crit on crit");
        let crit_for_hp = engine
            .score_artifact(&crit_piece, &hp_build)
            .expect("crit on hp");
        let hp_for_hp = engine
            .score_artifact(&hp_piece, &hp_build)
            .expect("hp on hp");
        let hp_for_crit = engine
            .score_artifact(&hp_piece, &crit_build)
            .expect("hp on crit");
        assert!(crit_for_crit.normalized_score > crit_for_hp.normalized_score);
        assert!(hp_for_hp.normalized_score > hp_for_crit.normalized_score);
        for score in [crit_for_crit, crit_for_hp, hp_for_hp, hp_for_crit] {
            assert!((0.0..=100.0).contains(&score.normalized_score));
        }

        let four_star = artifact(
            "four-star",
            "GladiatorsFinale",
            SlotKey::Flower,
            4,
            16,
            StatKey::Hp,
            vec![substat(
                "critRate_",
                four_crit_rate.max * 8.0,
                &[four_crit_rate.max; 8],
            )],
        );
        let five_star = artifact(
            "five-star",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat(
                "critRate_",
                crit_rate.max * 8.0,
                &[crit_rate.max; 8],
            )],
        );
        let four_score = engine
            .score_artifact(&four_star, &crit_build)
            .expect("four-star score");
        let five_score = engine
            .score_artifact(&five_star, &crit_build)
            .expect("five-star score");
        let scale = four_crit_rate.max / crit_rate.max;
        assert_close(four_score.weighted_rolls, 8.0 * scale);
        assert_close(five_score.weighted_rolls, 8.0);
        assert!(four_score.normalized_score < five_score.normalized_score);
    }

    #[test]
    fn imported_values_without_rolls_score_finite_and_invalid_inputs_error() {
        let engine = ScoringEngine::baseline().expect("baseline engine");
        let target = crit_target("imported");
        let imported = artifact(
            "imported",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat("critRate_", 7.8, &[])],
        );
        let score = engine
            .score_artifact(&imported, &target)
            .expect("imported score");
        assert!(score.weighted_rolls.is_finite());
        assert!(score.normalized_score.is_finite());
        assert!((0.0..=100.0).contains(&score.normalized_score));
        assert!(!score.upgrade_state.exact_rolls);
        assert_eq!(
            (
                score.upgrade_state.initial_substat_range.min,
                score.upgrade_state.initial_substat_range.max
            ),
            (3, 4)
        );

        let bad_main = artifact(
            "bad-main",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::CritRate,
            Vec::new(),
        );
        assert!(matches!(
            engine.score_artifact(&bad_main, &target),
            Err(EngineError::InvalidMainStat { .. })
        ));

        let mut bad_target = target;
        bad_target.substat_weights.insert(StatKey::CritRate, 101);
        assert!(matches!(
            engine.score_artifact(&imported, &bad_target),
            Err(EngineError::InvalidBuildTarget(_))
        ));

        let hydro_goblet = element_damage_stat(genshin_data::entities::Element::Hydro);
        assert_eq!(hydro_goblet, StatKey::HydroDamageBonus);
        assert_eq!(stat_key("hp"), StatKey::Hp);
    }
}
