//! Growth rules, level curves, experience tables, artifact tiers, and wishes.
//!
//! The module owns the pure data and query functions behind character, weapon,
//! and enemy growth: special growth rules, level multipliers, cumulative
//! experience, the extra Masterless Stella Fortuna levels, artifact main and
//! sub-stat tiers, and the complete wish history with the standard five-star
//! roster.
//!
//! [`GrowthTable`] is a standalone serde document and can also travel beside
//! [`crate::entities::EntityCatalog`] through the versioned container. The
//! checked-in baseline is embedded with [`GrowthTable::baseline`], so callers
//! never read a file just to ask for a level multiplier.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::entities::Rarity;
use crate::error::DataError;
use crate::keys::{InternalId, StatKey};

/// Internal ID of the male Wonderland manekin, 奇偶·男性.
pub const PARITY_MALE_ID: InternalId = InternalId::new(10_000_117);

/// Internal ID of the female Wonderland manekin, 奇偶·女性.
pub const PARITY_FEMALE_ID: InternalId = InternalId::new(10_000_118);

/// Internal ID of the quest milestone weapon 星锋剑.
pub const STARFANG_SWORD_ID: InternalId = InternalId::new(11_521);

/// Internal ID of the extra-level material 无主的命星.
pub const MASTERLESS_STELLA_FORTUNA_ID: InternalId = InternalId::new(104_300);

/// Levels at which 星锋剑 can be raised.
pub const STARFANG_SWORD_LEVELS: [u8; 6] = [1, 20, 40, 60, 80, 90];

/// Highest character level, reached through the extra-level ascensions.
pub const CHARACTER_MAX_LEVEL: u8 = 100;

/// Highest weapon level.
pub const WEAPON_MAX_LEVEL: u8 = 90;

/// Highest enemy level covered by the embedded curve.
pub const ENEMY_MAX_LEVEL: u16 = 200;

/// Highest artifact level.
pub const ARTIFACT_MAX_LEVEL: u8 = 20;

/// Baseline growth document embedded at compile time.
const BASELINE_JSON: &str = include_str!("../data/growth.json");

/// One character or weapon growth rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrowthRule {
    /// Standard leveling with ascension caps.
    Standard,
    /// Wonderland manekin 奇偶·男性 (`10000117`) with parity level caps.
    ParityMale,
    /// Wonderland manekin 奇偶·女性 (`10000118`) with parity level caps.
    ParityFemale,
    /// Quest milestone weapon such as 星锋剑 (`11521`).
    QuestMilestone,
}

impl GrowthRule {
    /// Every growth rule in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Standard,
        Self::ParityMale,
        Self::ParityFemale,
        Self::QuestMilestone,
    ];

    /// Returns the stable wire text of this rule.
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::ParityMale => "10000117",
            Self::ParityFemale => "10000118",
            Self::QuestMilestone => "11521",
        }
    }

    /// Parses one rule key and rejects unknown values.
    pub fn from_key(raw: &str) -> Result<Self, DataError> {
        match raw {
            "standard" => Ok(Self::Standard),
            "10000117" => Ok(Self::ParityMale),
            "10000118" => Ok(Self::ParityFemale),
            "11521" => Ok(Self::QuestMilestone),
            other => Err(DataError::UnknownEnumValue {
                kind: "GrowthRule",
                value: other.to_owned(),
            }),
        }
    }

    /// Resolves the rule of one character ID.
    #[must_use]
    pub const fn for_character(id: InternalId) -> Self {
        match id.get() {
            10_000_117 => Self::ParityMale,
            10_000_118 => Self::ParityFemale,
            _ => Self::Standard,
        }
    }

    /// Resolves the rule of one weapon ID.
    #[must_use]
    pub const fn for_weapon(id: InternalId) -> Self {
        match id.get() {
            11_521 => Self::QuestMilestone,
            _ => Self::Standard,
        }
    }

    /// Returns the fixed levels of a quest milestone weapon.
    #[must_use]
    pub const fn quest_levels(self) -> Option<&'static [u8]> {
        match self {
            Self::QuestMilestone => Some(&STARFANG_SWORD_LEVELS),
            _ => None,
        }
    }
}

impl fmt::Display for GrowthRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_key())
    }
}

impl FromStr for GrowthRule {
    type Err = DataError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::from_key(raw)
    }
}

impl Serialize for GrowthRule {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_key())
    }
}

impl<'de> Deserialize<'de> for GrowthRule {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::from_key(&raw).map_err(serde::de::Error::custom)
    }
}

/// One character multiplier pair for a level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCurvePoint {
    /// Level from one to one hundred.
    pub level: u8,
    /// HP multiplier of a four-star character.
    pub hp_four_star: f64,
    /// ATK multiplier of a four-star character.
    pub attack_four_star: f64,
    /// HP multiplier of a five-star character.
    pub hp_five_star: f64,
    /// ATK multiplier of a five-star character.
    pub attack_five_star: f64,
}

/// HP and ATK multipliers selected for one rarity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveMultipliers {
    /// HP multiplier.
    pub hp: f64,
    /// ATK multiplier.
    pub attack: f64,
}

/// Character level curve from one to one hundred.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CharacterCurve(Vec<CharacterCurvePoint>);

impl CharacterCurve {
    /// Returns every curve point in level order.
    #[must_use]
    pub fn points(&self) -> &[CharacterCurvePoint] {
        &self.0
    }

    /// Returns the curve point of one level.
    pub fn point(&self, level: u8) -> Result<&CharacterCurvePoint, DataError> {
        let index = usize::from(level)
            .checked_sub(1)
            .ok_or_else(|| level_error("characterCurve", level, 1, CHARACTER_MAX_LEVEL))?;
        self.0
            .get(index)
            .filter(|point| point.level == level)
            .ok_or_else(|| level_error("characterCurve", level, 1, CHARACTER_MAX_LEVEL))
    }

    /// Returns the HP and ATK multipliers of one rarity and level.
    pub fn multipliers(&self, level: u8, rarity: Rarity) -> Result<CurveMultipliers, DataError> {
        let point = self.point(level)?;
        match rarity {
            Rarity::Four => Ok(CurveMultipliers {
                hp: point.hp_four_star,
                attack: point.attack_four_star,
            }),
            Rarity::Five => Ok(CurveMultipliers {
                hp: point.hp_five_star,
                attack: point.attack_five_star,
            }),
            other => Err(unsupported_rarity("characterCurve", other)),
        }
    }

    fn validate(&self) -> Result<(), DataError> {
        validate_curve_levels(
            "characterCurve",
            self.0.iter().map(|point| u16::from(point.level)),
            usize::from(CHARACTER_MAX_LEVEL),
        )?;
        for point in &self.0 {
            for value in [
                point.hp_four_star,
                point.attack_four_star,
                point.hp_five_star,
                point.attack_five_star,
            ] {
                validate_positive("characterCurve", value)?;
            }
        }
        Ok(())
    }
}

/// One weapon multiplier set for a level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponCurvePoint {
    /// Level from one to ninety.
    pub level: u8,
    /// Attack multipliers for rarity one through five.
    pub attack: [f64; 5],
    /// Critical-rate multipliers for rarity one through three.
    pub critical: [f64; 3],
    /// Attack and critical multipliers keyed by their upstream curve name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub families: BTreeMap<String, f64>,
}

/// Attack and optional critical multiplier of one weapon rarity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponMultipliers {
    /// Attack multiplier.
    pub attack: f64,
    /// Critical-rate multiplier, absent for four- and five-star curves.
    pub critical: Option<f64>,
}

impl WeaponCurvePoint {
    /// Returns the attack and optional critical multiplier of one rarity.
    pub fn multipliers(&self, rarity: Rarity) -> Result<WeaponMultipliers, DataError> {
        let index = usize::from(rarity.value())
            .checked_sub(1)
            .ok_or_else(|| unsupported_rarity("weaponCurve", rarity))?;
        let attack = self
            .attack
            .get(index)
            .copied()
            .ok_or_else(|| unsupported_rarity("weaponCurve", rarity))?;
        Ok(WeaponMultipliers {
            attack,
            critical: self.critical.get(index).copied(),
        })
    }
}

/// Weapon level curve from one to ninety.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WeaponCurve(Vec<WeaponCurvePoint>);

impl WeaponCurve {
    /// Returns every curve point in level order.
    #[must_use]
    pub fn points(&self) -> &[WeaponCurvePoint] {
        &self.0
    }

    /// Returns the curve point of one level.
    pub fn point(&self, level: u8) -> Result<&WeaponCurvePoint, DataError> {
        let index = usize::from(level)
            .checked_sub(1)
            .ok_or_else(|| level_error("weaponCurve", level, 1, WEAPON_MAX_LEVEL))?;
        self.0
            .get(index)
            .filter(|point| point.level == level)
            .ok_or_else(|| level_error("weaponCurve", level, 1, WEAPON_MAX_LEVEL))
    }

    /// Returns the attack and optional critical multiplier of one rarity and level.
    pub fn multipliers(&self, level: u8, rarity: Rarity) -> Result<WeaponMultipliers, DataError> {
        self.point(level)?.multipliers(rarity)
    }

    /// Returns the multiplier of one named upstream growth curve.
    pub fn family_multiplier(&self, level: u8, family: &str) -> Result<f64, DataError> {
        let point = self.point(level)?;
        point
            .families
            .get(family)
            .copied()
            .filter(|value| value.is_finite())
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "weaponCurve",
                key: format!("{level}:{family}"),
            })
    }

    /// Returns the common secondary-stat multiplier of one level.
    ///
    /// Every weapon rarity shares the same critical multiplier at a level, so
    /// callers that do not record a named secondary curve can still scale a
    /// numeric secondary stat.
    pub fn secondary_multiplier(&self, level: u8) -> Result<f64, DataError> {
        let point = self.point(level)?;
        point
            .critical
            .first()
            .copied()
            .filter(|value| value.is_finite())
            .ok_or_else(|| DataError::InvalidTable {
                table: "weaponCurve",
                reason: "缺少副属性倍率".to_owned(),
            })
    }

    fn validate(&self) -> Result<(), DataError> {
        validate_curve_levels(
            "weaponCurve",
            self.0.iter().map(|point| u16::from(point.level)),
            usize::from(WEAPON_MAX_LEVEL),
        )?;
        for point in &self.0 {
            for value in point
                .attack
                .into_iter()
                .chain(point.critical)
                .chain(point.families.values().copied())
            {
                validate_positive("weaponCurve", value)?;
            }
        }
        Ok(())
    }
}

/// One enemy curve point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnemyCurvePoint {
    /// Level from one to two hundred.
    pub level: u16,
    /// HP multiplier.
    pub hp: f64,
    /// ATK multiplier.
    pub attack: f64,
    /// DEF multiplier.
    pub defense: f64,
    /// Kill experience multiplier.
    pub kill_exp: f64,
    /// Little-monster HP multiplier.
    pub hp_little_monster: f64,
    /// MHP multiplier.
    pub mhp: f64,
    /// MATK multiplier.
    pub matk: f64,
    /// Second HP multiplier.
    pub hp2: f64,
    /// Second ATK multiplier.
    pub attack2: f64,
    /// Environment HP multiplier.
    pub environment_hp: f64,
    /// Activity attack multiplier one.
    pub activity_attack1: f64,
    /// Activity HP multiplier one.
    pub activity_hp1: f64,
    /// Activity defense multiplier two.
    pub activity_defense2: f64,
    /// Activity attack multiplier two.
    pub activity_attack2: f64,
    /// Activity HP multiplier two.
    pub activity_hp2: f64,
}

/// Enemy level curve from one to two hundred.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EnemyCurve(Vec<EnemyCurvePoint>);

impl EnemyCurve {
    /// Returns every curve point in level order.
    #[must_use]
    pub fn points(&self) -> &[EnemyCurvePoint] {
        &self.0
    }

    /// Returns the curve point of one level.
    pub fn point(&self, level: u16) -> Result<&EnemyCurvePoint, DataError> {
        let index = usize::from(level)
            .checked_sub(1)
            .ok_or_else(|| level_error_u16("enemyCurve", level, 1, ENEMY_MAX_LEVEL))?;
        self.0
            .get(index)
            .filter(|point| point.level == level)
            .ok_or_else(|| level_error_u16("enemyCurve", level, 1, ENEMY_MAX_LEVEL))
    }

    fn validate(&self) -> Result<(), DataError> {
        validate_curve_levels(
            "enemyCurve",
            self.0.iter().map(|point| point.level),
            usize::from(ENEMY_MAX_LEVEL),
        )?;
        for point in &self.0 {
            for value in [
                point.hp,
                point.attack,
                point.defense,
                point.kill_exp,
                point.hp_little_monster,
                point.mhp,
                point.matk,
                point.hp2,
                point.attack2,
                point.environment_hp,
                point.activity_attack1,
                point.activity_hp1,
                point.activity_defense2,
                point.activity_attack2,
                point.activity_hp2,
            ] {
                validate_positive("enemyCurve", value)?;
            }
        }
        Ok(())
    }
}

/// Cumulative experience needed to reach each level.
///
/// Index zero is level one and always holds zero. The value at index `n` is
/// the total experience needed to reach level `n + 1`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExperienceCurve(Vec<u32>);

impl ExperienceCurve {
    /// Returns the cumulative experience of every level.
    #[must_use]
    pub fn cumulative_by_level(&self) -> &[u32] {
        &self.0
    }

    /// Returns the highest documented level.
    #[must_use]
    pub fn max_level(&self) -> u8 {
        u8::try_from(self.0.len()).unwrap_or(u8::MAX)
    }

    /// Returns the total experience needed to reach `level`.
    pub fn cumulative(&self, level: u8) -> Result<u32, DataError> {
        let index = usize::from(level)
            .checked_sub(1)
            .ok_or_else(|| level_error("experienceCurve", level, 1, self.max_level()))?;
        self.0
            .get(index)
            .copied()
            .ok_or_else(|| level_error("experienceCurve", level, 1, self.max_level()))
    }

    /// Returns the experience needed to advance from `level - 1` to `level`.
    pub fn required(&self, level: u8) -> Result<u32, DataError> {
        let current = self.cumulative(level)?;
        if level == 1 {
            return Ok(0);
        }
        let previous = self.cumulative(level - 1)?;
        current
            .checked_sub(previous)
            .ok_or_else(|| invalid_table("experienceCurve", "累计经验不是单调递增"))
    }

    /// Returns the experience needed to advance from `from` to `to`.
    pub fn between(&self, from: u8, to: u8) -> Result<u32, DataError> {
        if from > to {
            return Err(DataError::InvalidLevelRange {
                from: u16::from(from),
                to: u16::from(to),
            });
        }
        let start = self.cumulative(from)?;
        let end = self.cumulative(to)?;
        end.checked_sub(start)
            .ok_or_else(|| invalid_table("experienceCurve", "累计经验不是单调递增"))
    }

    fn validate(&self, table: &'static str, expected_len: usize) -> Result<(), DataError> {
        if self.0.len() != expected_len {
            return Err(invalid_table(
                table,
                &format!("期望 {expected_len} 个等级，实际 {}", self.0.len()),
            ));
        }
        validate_cumulative(table, &self.0)
    }
}

/// Character experience table from level one to one hundred.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CharacterExperience(ExperienceCurve);

impl CharacterExperience {
    /// Returns the underlying cumulative curve.
    #[must_use]
    pub const fn curve(&self) -> &ExperienceCurve {
        &self.0
    }

    /// Returns the total experience needed to reach `level`.
    pub fn cumulative(&self, level: u8) -> Result<u32, DataError> {
        self.0.cumulative(level)
    }

    /// Returns the experience needed to advance from `level - 1` to `level`.
    pub fn required(&self, level: u8) -> Result<u32, DataError> {
        self.0.required(level)
    }

    /// Returns the experience needed to advance from `from` to `to`.
    pub fn between(&self, from: u8, to: u8) -> Result<u32, DataError> {
        self.0.between(from, to)
    }
}

/// Weapon experience tables, one per rarity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WeaponExperience(Vec<ExperienceCurve>);

impl WeaponExperience {
    /// Returns the curve of one rarity.
    pub fn curve(&self, rarity: Rarity) -> Result<&ExperienceCurve, DataError> {
        let index = usize::from(rarity.value())
            .checked_sub(1)
            .ok_or_else(|| unsupported_rarity("weaponExperience", rarity))?;
        self.0
            .get(index)
            .ok_or_else(|| unsupported_rarity("weaponExperience", rarity))
    }

    /// Returns the total experience needed to reach `level` with one rarity.
    pub fn cumulative(&self, rarity: Rarity, level: u8) -> Result<u32, DataError> {
        self.curve(rarity)?.cumulative(level)
    }

    /// Returns the experience needed to advance from `level - 1` to `level`.
    pub fn required(&self, rarity: Rarity, level: u8) -> Result<u32, DataError> {
        self.curve(rarity)?.required(level)
    }

    /// Returns the experience needed to advance from `from` to `to`.
    pub fn between(&self, rarity: Rarity, from: u8, to: u8) -> Result<u32, DataError> {
        self.curve(rarity)?.between(from, to)
    }

    fn validate(&self) -> Result<(), DataError> {
        const EXPECTED: [usize; 5] = [70, 70, 90, 90, 90];
        if self.0.len() != EXPECTED.len() {
            return Err(invalid_table(
                "weaponExperience",
                &format!("期望 5 个星级，实际 {}", self.0.len()),
            ));
        }
        for (curve, expected) in self.0.iter().zip(EXPECTED) {
            curve.validate("weaponExperience", expected)?;
        }
        Ok(())
    }
}

/// One extra cost paid at a character level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraLevelCost {
    /// Character level the cost raises the character to.
    pub level: u8,
    /// Material consumed by the extra ascent.
    pub material: InternalId,
    /// Number of material items consumed.
    pub count: u32,
}

/// Extra level costs for the 95 and 100 character levels.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExtraLevelCostTable(Vec<ExtraLevelCost>);

impl ExtraLevelCostTable {
    /// Returns every extra level cost in level order.
    #[must_use]
    pub fn costs(&self) -> &[ExtraLevelCost] {
        &self.0
    }

    /// Returns the extra cost paid at one level, or zero when none applies.
    pub fn cost(&self, level: u8) -> Result<u32, DataError> {
        validate_character_level("extraLevelCosts", level)?;
        Ok(self
            .0
            .iter()
            .find(|cost| cost.level == level)
            .map_or(0, |cost| cost.count))
    }

    /// Returns the sum of every extra cost up to and including `level`.
    pub fn cumulative(&self, level: u8) -> Result<u32, DataError> {
        validate_character_level("extraLevelCosts", level)?;
        self.0
            .iter()
            .filter(|cost| cost.level <= level)
            .try_fold(0_u32, |total, cost| {
                total
                    .checked_add(cost.count)
                    .ok_or_else(|| invalid_table("extraLevelCosts", "额外消耗累计值溢出"))
            })
    }

    /// Returns the extra costs paid between `from` and `to`, inclusive of `to`.
    pub fn between(&self, from: u8, to: u8) -> Result<u32, DataError> {
        if from > to {
            return Err(DataError::InvalidLevelRange {
                from: u16::from(from),
                to: u16::from(to),
            });
        }
        let start = self.cumulative(from)?;
        let end = self.cumulative(to)?;
        end.checked_sub(start)
            .ok_or_else(|| invalid_table("extraLevelCosts", "额外消耗累计值不是单调递增"))
    }

    fn validate(&self) -> Result<(), DataError> {
        if self.0.is_empty() {
            return Err(invalid_table("extraLevelCosts", "额外消耗表不能为空"));
        }
        let mut previous = 0;
        for cost in &self.0 {
            validate_character_level("extraLevelCosts", cost.level)?;
            if cost.level <= previous {
                return Err(invalid_table(
                    "extraLevelCosts",
                    "等级必须严格递增且不能重复",
                ));
            }
            if cost.material != MASTERLESS_STELLA_FORTUNA_ID {
                return Err(invalid_table(
                    "extraLevelCosts",
                    &format!(
                        "期望材料 {}，实际 {}",
                        MASTERLESS_STELLA_FORTUNA_ID, cost.material
                    ),
                ));
            }
            if cost.count == 0 {
                return Err(invalid_table("extraLevelCosts", "材料数量必须大于零"));
            }
            previous = cost.level;
        }
        Ok(())
    }
}

/// Artifact main-stat values at one rarity and level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactMainStatRow {
    /// Artifact rarity from one to five stars.
    pub rarity: Rarity,
    /// Artifact level from zero to twenty.
    pub level: u8,
    /// Value of every main stat at this rarity and level.
    pub values: std::collections::BTreeMap<StatKey, f64>,
}

/// Artifact main-stat table from level zero to twenty for every rarity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArtifactMainStatTable(Vec<ArtifactMainStatRow>);

impl ArtifactMainStatTable {
    /// Returns every main-stat row.
    #[must_use]
    pub fn rows(&self) -> &[ArtifactMainStatRow] {
        &self.0
    }

    /// Returns the main-stat value of one rarity, level, and stat.
    pub fn value(&self, rarity: Rarity, level: u8, stat: StatKey) -> Result<f64, DataError> {
        if level > ARTIFACT_MAX_LEVEL {
            return Err(level_error(
                "artifactMainStats",
                level,
                0,
                ARTIFACT_MAX_LEVEL,
            ));
        }
        let row = self
            .0
            .iter()
            .find(|row| row.rarity == rarity && row.level == level)
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "artifactMainStats",
                key: format!("{}:{level}:{stat}", rarity.value()),
            })?;
        row.values
            .get(&stat)
            .copied()
            .filter(|value| value.is_finite())
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "artifactMainStats",
                key: format!("{}:{level}:{stat}", rarity.value()),
            })
    }

    fn validate(&self) -> Result<(), DataError> {
        if self.0.is_empty() {
            return Err(invalid_table("artifactMainStats", "主词条表不能为空"));
        }
        let mut keys = BTreeSet::new();
        for row in &self.0 {
            if row.level > ARTIFACT_MAX_LEVEL {
                return Err(level_error(
                    "artifactMainStats",
                    row.level,
                    0,
                    ARTIFACT_MAX_LEVEL,
                ));
            }
            if !keys.insert((row.rarity.value(), row.level)) {
                return Err(DataError::DuplicateTableEntry {
                    table: "artifactMainStats",
                    key: format!("{}:{}", row.rarity.value(), row.level),
                });
            }
            if row.values.is_empty() {
                return Err(invalid_table("artifactMainStats", "主词条行不能为空"));
            }
            for value in row.values.values() {
                validate_positive("artifactMainStats", *value)?;
            }
        }
        Ok(())
    }
}

/// Sub-stat roll tiers of one artifact rarity and stat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSubStatTier {
    /// Artifact rarity from one to five stars.
    pub rarity: Rarity,
    /// Sub-stat the tiers belong to.
    pub stat: StatKey,
    /// Distinct roll values from lowest to highest.
    pub values: Vec<f64>,
}

/// Artifact sub-stat tier table for every rarity and stat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArtifactSubStatTable(Vec<ArtifactSubStatTier>);

impl ArtifactSubStatTable {
    /// Returns every sub-stat tier row.
    #[must_use]
    pub fn rows(&self) -> &[ArtifactSubStatTier] {
        &self.0
    }

    /// Returns the ordered roll tiers of one rarity and stat.
    pub fn tiers(&self, rarity: Rarity, stat: StatKey) -> Result<&[f64], DataError> {
        self.0
            .iter()
            .find(|row| row.rarity == rarity && row.stat == stat)
            .map(|row| row.values.as_slice())
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "artifactSubStats",
                key: format!("{}:{stat}", rarity.value()),
            })
    }

    fn validate(&self) -> Result<(), DataError> {
        if self.0.is_empty() {
            return Err(invalid_table("artifactSubStats", "副词条表不能为空"));
        }
        let mut keys = BTreeSet::new();
        for row in &self.0 {
            if !keys.insert((row.rarity.value(), row.stat)) {
                return Err(DataError::DuplicateTableEntry {
                    table: "artifactSubStats",
                    key: format!("{}:{}", row.rarity.value(), row.stat),
                });
            }
            if row.values.is_empty() {
                return Err(invalid_table("artifactSubStats", "副词条档位不能为空"));
            }
            let mut previous = 0.0;
            for value in &row.values {
                validate_positive("artifactSubStats", *value)?;
                if *value <= previous {
                    return Err(invalid_table("artifactSubStats", "副词条档位必须严格递增"));
                }
                previous = *value;
            }
        }
        Ok(())
    }
}

/// Wish pool type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum GachaKind {
    /// Character event wish, `301`.
    CharacterEvent = 301,
    /// Weapon event wish, `302`.
    WeaponEvent = 302,
    /// Second character event wish, `400`.
    CharacterEventTwo = 400,
    /// Chronicled wish, `500`.
    Chronicled = 500,
}

impl GachaKind {
    /// Every wish pool type in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::CharacterEvent,
        Self::WeaponEvent,
        Self::CharacterEventTwo,
        Self::Chronicled,
    ];

    /// Returns the numeric wish type.
    #[must_use]
    pub const fn code(self) -> u16 {
        self as u16
    }

    /// Parses one numeric wish type and rejects unknown values.
    pub fn from_code(raw: u16) -> Result<Self, DataError> {
        match raw {
            301 => Ok(Self::CharacterEvent),
            302 => Ok(Self::WeaponEvent),
            400 => Ok(Self::CharacterEventTwo),
            500 => Ok(Self::Chronicled),
            other => Err(DataError::UnknownEnumValue {
                kind: "GachaKind",
                value: other.to_string(),
            }),
        }
    }
}

impl fmt::Display for GachaKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.code())
    }
}

impl Serialize for GachaKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u16(self.code())
    }
}

impl<'de> Deserialize<'de> for GachaKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = u16::deserialize(deserializer)?;
        Self::from_code(code).map_err(serde::de::Error::custom)
    }
}

/// One wish event in the complete pool history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GachaEvent {
    /// Wish pool type.
    pub kind: GachaKind,
    /// Game version the pool belongs to.
    pub version: String,
    /// Order inside one version.
    pub order: u16,
    /// Simplified Chinese pool title.
    pub name: String,
    /// RFC 3339 start timestamp with the server offset.
    pub start: String,
    /// RFC 3339 end timestamp with the server offset.
    pub end: String,
    /// Featured five-star item IDs.
    pub up_five_stars: Vec<InternalId>,
    /// Featured four-star item IDs.
    pub up_four_stars: Vec<InternalId>,
}

/// Complete wish event history for every pool type.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GachaTable(Vec<GachaEvent>);

impl GachaTable {
    /// Returns every wish event in document order.
    #[must_use]
    pub fn events(&self) -> &[GachaEvent] {
        &self.0
    }

    /// Returns every event of one wish pool type.
    pub fn events_of(&self, kind: GachaKind) -> impl Iterator<Item = &GachaEvent> {
        self.0.iter().filter(move |event| event.kind == kind)
    }

    /// Returns the newest event of one wish pool type.
    pub fn latest(&self, kind: GachaKind) -> Result<&GachaEvent, DataError> {
        self.0
            .iter()
            .rev()
            .find(|event| event.kind == kind)
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "gachaEvents",
                key: kind.to_string(),
            })
    }

    /// Returns one exact event by pool type, version, and order.
    pub fn event(
        &self,
        kind: GachaKind,
        version: &str,
        order: u16,
    ) -> Result<&GachaEvent, DataError> {
        self.0
            .iter()
            .find(|event| event.kind == kind && event.version == version && event.order == order)
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "gachaEvents",
                key: format!("{}:{version}:{order}", kind.code()),
            })
    }

    fn validate(&self) -> Result<(), DataError> {
        if self.0.is_empty() {
            return Err(invalid_table("gachaEvents", "卡池历史不能为空"));
        }
        let mut keys = BTreeSet::new();
        for event in &self.0 {
            if event.version.is_empty() || event.name.is_empty() {
                return Err(invalid_table("gachaEvents", "版本与卡池名称不能为空"));
            }
            if event.start.is_empty() || event.end.is_empty() {
                return Err(invalid_table("gachaEvents", "起止时间不能为空"));
            }
            if event.up_five_stars.is_empty() {
                return Err(invalid_table("gachaEvents", "UP 五星列表不能为空"));
            }
            if !keys.insert((event.kind.code(), event.version.clone(), event.order)) {
                return Err(DataError::DuplicateTableEntry {
                    table: "gachaEvents",
                    key: format!("{}:{}:{}", event.kind.code(), event.version, event.order),
                });
            }
        }
        Ok(())
    }
}

/// Experience and extra material needed to raise one character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CharacterLevelCost {
    /// Cumulative experience between the two levels.
    pub experience: u32,
    /// Masterless Stella Fortuna items consumed between the two levels.
    pub stella_fortuna: u32,
}

/// Complete growth data: curves, experience, artifact tiers, and wishes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrowthTable {
    /// Character level curve from one to one hundred.
    pub character_curve: CharacterCurve,
    /// Weapon level curve from one to ninety.
    pub weapon_curve: WeaponCurve,
    /// Enemy level curve from one to two hundred.
    pub enemy_curve: EnemyCurve,
    /// Character experience from one to one hundred.
    pub character_experience: CharacterExperience,
    /// Weapon experience for every rarity.
    pub weapon_experience: WeaponExperience,
    /// Extra costs paid at character level 95 and 100.
    pub extra_level_costs: ExtraLevelCostTable,
    /// Artifact main-stat values from level zero to twenty.
    pub artifact_main_stats: ArtifactMainStatTable,
    /// Artifact sub-stat roll tiers for every rarity.
    pub artifact_sub_stats: ArtifactSubStatTable,
    /// Complete wish event history.
    pub gacha_events: GachaTable,
    /// Internal IDs of the standard five-star characters and weapons.
    pub standard_five_stars: Vec<InternalId>,
}

impl GrowthTable {
    /// Returns the checked-in baseline parsed once and shared by every caller.
    pub fn baseline() -> Result<&'static Self, DataError> {
        static BASELINE: OnceLock<Result<GrowthTable, String>> = OnceLock::new();
        match BASELINE
            .get_or_init(|| Self::from_json(BASELINE_JSON).map_err(|error| error.to_string()))
        {
            Ok(table) => Ok(table),
            Err(message) => Err(invalid_table("growth", message)),
        }
    }

    /// Parses one growth document and validates every table.
    pub fn from_json(raw: &str) -> Result<Self, DataError> {
        let table: Self = serde_json::from_str(raw).map_err(DataError::from_json)?;
        table.validate()?;
        Ok(table)
    }

    /// Serializes the table into its compact JSON document.
    pub fn to_json(&self) -> Result<String, DataError> {
        serde_json::to_string(self).map_err(DataError::from_json)
    }

    /// Returns whether one item ID belongs to the standard five-star roster.
    #[must_use]
    pub fn is_standard_five_star(&self, id: InternalId) -> bool {
        self.standard_five_stars.contains(&id)
    }

    /// Returns the experience and extra material needed between two levels.
    ///
    /// The extra Masterless Stella Fortuna cost takes effect at levels 95 and
    /// 100, so `between(90, 100)` carries three items and no experience.
    pub fn character_level_cost(&self, from: u8, to: u8) -> Result<CharacterLevelCost, DataError> {
        Ok(CharacterLevelCost {
            experience: self.character_experience.between(from, to)?,
            stella_fortuna: self.extra_level_costs.between(from, to)?,
        })
    }

    /// Validates every embedded table and their cross-table invariants.
    pub fn validate(&self) -> Result<(), DataError> {
        self.character_curve.validate()?;
        self.weapon_curve.validate()?;
        self.enemy_curve.validate()?;
        self.character_experience
            .0
            .validate("characterExperience", usize::from(CHARACTER_MAX_LEVEL))?;
        self.weapon_experience.validate()?;
        self.extra_level_costs.validate()?;
        self.artifact_main_stats.validate()?;
        self.artifact_sub_stats.validate()?;
        self.gacha_events.validate()?;
        validate_standard_five_stars(&self.standard_five_stars)
    }
}

fn validate_standard_five_stars(ids: &[InternalId]) -> Result<(), DataError> {
    if ids.is_empty() {
        return Err(invalid_table("standardFiveStars", "常驻五星列表不能为空"));
    }
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.get() == 0 {
            return Err(invalid_table("standardFiveStars", "内部 ID 不能为零"));
        }
        if !seen.insert(*id) {
            return Err(DataError::DuplicateTableEntry {
                table: "standardFiveStars",
                key: id.to_string(),
            });
        }
    }
    Ok(())
}

fn validate_curve_levels(
    table: &'static str,
    levels: impl IntoIterator<Item = u16>,
    expected_len: usize,
) -> Result<(), DataError> {
    let mut expected = 1_u16;
    let mut count = 0_usize;
    for level in levels {
        if level != expected {
            return Err(invalid_table(
                table,
                &format!("等级序列应从 1 连续递增，期望 {expected}，实际 {level}"),
            ));
        }
        expected = expected
            .checked_add(1)
            .ok_or_else(|| invalid_table(table, "等级序列溢出"))?;
        count += 1;
    }
    if count != expected_len {
        return Err(invalid_table(
            table,
            &format!("期望 {expected_len} 个等级，实际 {count}"),
        ));
    }
    Ok(())
}

fn validate_cumulative(table: &'static str, values: &[u32]) -> Result<(), DataError> {
    if values.first() != Some(&0) {
        return Err(invalid_table(table, "一级累计经验必须为零"));
    }
    let mut previous = 0;
    for value in values {
        if *value < previous {
            return Err(invalid_table(table, "累计经验必须单调递增"));
        }
        previous = *value;
    }
    Ok(())
}

fn validate_positive(table: &'static str, value: f64) -> Result<(), DataError> {
    if !value.is_finite() || value < 0.0 {
        return Err(invalid_table(table, "数值必须是非负有限数"));
    }
    Ok(())
}

fn validate_character_level(table: &'static str, level: u8) -> Result<(), DataError> {
    if !(1..=CHARACTER_MAX_LEVEL).contains(&level) {
        return Err(level_error(table, level, 1, CHARACTER_MAX_LEVEL));
    }
    Ok(())
}

fn unsupported_rarity(table: &'static str, rarity: Rarity) -> DataError {
    DataError::UnsupportedRarity {
        table,
        rarity: rarity.value(),
    }
}

fn level_error(table: &'static str, level: u8, min: u8, max: u8) -> DataError {
    DataError::LevelOutOfRange {
        table,
        level: u16::from(level),
        min: u16::from(min),
        max: u16::from(max),
    }
}

fn level_error_u16(table: &'static str, level: u16, min: u16, max: u16) -> DataError {
    DataError::LevelOutOfRange {
        table,
        level,
        min,
        max,
    }
}

fn invalid_table(table: &'static str, reason: &str) -> DataError {
    DataError::InvalidTable {
        table,
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "growth fixtures and assertions fail fast with their context"
)]
mod tests;
