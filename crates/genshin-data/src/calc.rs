//! Pure calculation rules for characters, weapons, and artifact stats.
//!
//! The module turns the strong entity models and the embedded growth tables into
//! deterministic trial values. It never reads a file, opens a socket, renders a
//! view, or mutates an entity.
//!
//! # Rounding
//!
//! Panel HP, attack, defense, critical stats, and artifact stat values stay as
//! `f64`; the engine performs no intermediate rounding, so callers can apply
//! their own display rule. Talent multiplier text follows the label template:
//! a `P` suffix multiplies by one hundred and appends `%`, `F{n}` formats to
//! `n` decimal places, and `I` formats without a fraction. Rust's standard
//! fixed-point formatting supplies the rounding for those text rows.

use std::collections::BTreeMap;

use crate::entities::{
    Character, CharacterAscension, CombatSkill, MaterialCost, Rarity, RefinementPassive,
    SkillDepot, Weapon, WeaponAscension,
};
use crate::error::DataError;
use crate::growth::{ArtifactMainStatTable, ArtifactSubStatTable, GrowthTable};
use crate::keys::{InternalId, MaterialKey, SlotKey, StatKey};

/// Highest base talent level that consumes upgrade materials.
pub const TALENT_MAX_MATERIAL_LEVEL: u8 = 10;

/// Highest talent level represented by the scaling tables.
pub const TALENT_MAX_LEVEL: u8 = 15;

const CHARACTER_PHASE_MIN_LEVEL: [u8; 7] = [1, 20, 40, 50, 60, 70, 80];
const CHARACTER_PHASE_MAX_LEVEL: [u8; 7] = [20, 40, 50, 60, 70, 80, 100];
const WEAPON_PHASE_MIN_LEVEL: [u8; 7] = [1, 20, 40, 50, 60, 70, 80];
const WEAPON_PHASE_MAX_LEVEL: [u8; 7] = [20, 40, 50, 60, 70, 80, 90];

const FLOWER_MAIN_STATS: [StatKey; 1] = [StatKey::Hp];
const PLUME_MAIN_STATS: [StatKey; 1] = [StatKey::Atk];
const SANDS_MAIN_STATS: [StatKey; 5] = [
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::EnergyRecharge,
];
const GOBLET_MAIN_STATS: [StatKey; 12] = [
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::PhysicalDamageBonus,
    StatKey::AnemoDamageBonus,
    StatKey::GeoDamageBonus,
    StatKey::ElectroDamageBonus,
    StatKey::HydroDamageBonus,
    StatKey::PyroDamageBonus,
    StatKey::CryoDamageBonus,
    StatKey::DendroDamageBonus,
];
const CIRCLET_MAIN_STATS: [StatKey; 7] = [
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::CritRate,
    StatKey::CritDamage,
    StatKey::HealingBonus,
];
const ARTIFACT_SUB_STATS: [StatKey; 10] = [
    StatKey::Hp,
    StatKey::HpPercent,
    StatKey::Atk,
    StatKey::AtkPercent,
    StatKey::Def,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::EnergyRecharge,
    StatKey::CritRate,
    StatKey::CritDamage,
];

/// One combat talent that exposes scaling rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CombatTalent {
    /// Normal attack.
    NormalAttack,
    /// Elemental skill.
    ElementalSkill,
    /// Elemental burst.
    ElementalBurst,
}

impl CombatTalent {
    /// Every combat talent in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::NormalAttack,
        Self::ElementalSkill,
        Self::ElementalBurst,
    ];

    /// Returns the combat skill of this talent.
    #[must_use]
    pub const fn skill(self, depot: &SkillDepot) -> &CombatSkill {
        match self {
            Self::NormalAttack => &depot.normal_attack,
            Self::ElementalSkill => &depot.elemental_skill,
            Self::ElementalBurst => &depot.elemental_burst,
        }
    }
}

/// Base talent levels before constellation bonuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TalentLevels {
    /// Normal-attack talent level from one to ten.
    pub normal_attack: u8,
    /// Elemental-skill talent level from one to ten.
    pub elemental_skill: u8,
    /// Elemental-burst talent level from one to ten.
    pub elemental_burst: u8,
}

impl TalentLevels {
    /// Creates one base talent-level set.
    #[must_use]
    pub const fn new(normal_attack: u8, elemental_skill: u8, elemental_burst: u8) -> Self {
        Self {
            normal_attack,
            elemental_skill,
            elemental_burst,
        }
    }

    /// Creates one set with the same level for every combat talent.
    #[must_use]
    pub const fn uniform(level: u8) -> Self {
        Self::new(level, level, level)
    }

    /// Returns the level of one combat talent.
    #[must_use]
    pub const fn get(self, talent: CombatTalent) -> u8 {
        match talent {
            CombatTalent::NormalAttack => self.normal_attack,
            CombatTalent::ElementalSkill => self.elemental_skill,
            CombatTalent::ElementalBurst => self.elemental_burst,
        }
    }

    fn validate(self) -> Result<(), DataError> {
        for (table, level) in [
            ("talent.normalAttack", self.normal_attack),
            ("talent.elementalSkill", self.elemental_skill),
            ("talent.elementalBurst", self.elemental_burst),
        ] {
            if !(1..=TALENT_MAX_MATERIAL_LEVEL).contains(&level) {
                return Err(level_error(
                    table,
                    u16::from(level),
                    1,
                    u16::from(TALENT_MAX_MATERIAL_LEVEL),
                ));
            }
        }
        Ok(())
    }
}

/// One character trial request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterTrial {
    /// Target character level from one to one hundred.
    pub level: u8,
    /// Reached ascension phase from zero to six.
    pub phase: u8,
    /// Reached constellation level from zero to six.
    pub constellation: u8,
    /// Base talent levels before constellation bonuses.
    pub talents: TalentLevels,
}

impl CharacterTrial {
    /// Creates a trial at one level and ascension phase with level-one talents.
    #[must_use]
    pub const fn new(level: u8, phase: u8) -> Self {
        Self {
            level,
            phase,
            constellation: 0,
            talents: TalentLevels::uniform(1),
        }
    }

    /// Returns a copy that uses the supplied base talent levels.
    #[must_use]
    pub const fn with_talents(mut self, talents: TalentLevels) -> Self {
        self.talents = talents;
        self
    }

    /// Returns a copy that uses the supplied constellation level.
    #[must_use]
    pub const fn with_constellation(mut self, constellation: u8) -> Self {
        self.constellation = constellation;
        self
    }

    /// Returns the effective talent levels after the standard C3/C5 bonuses.
    ///
    /// Constellation three raises the elemental skill by three levels and
    /// constellation five raises the elemental burst by three levels. Character
    /// descriptions that replace this rule remain display text and are not
    /// parsed here.
    pub fn effective_talents(self) -> Result<TalentLevels, DataError> {
        constellation_talent_levels(self.talents, self.constellation)
    }
}

/// One character's computed panel values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterStats {
    /// Character level the values belong to.
    pub level: u8,
    /// Ascension phase the values belong to.
    pub phase: u8,
    /// Computed HP.
    pub hp: f64,
    /// Computed attack.
    pub attack: f64,
    /// Computed defense.
    pub defense: f64,
    /// Critical-hit rate.
    pub crit_rate: f64,
    /// Critical-hit damage.
    pub crit_damage: f64,
    /// Ascension stat and its value, when the character records one.
    pub specialized: Option<StatValue>,
}

/// One named stat value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatValue {
    /// Stat key.
    pub stat: StatKey,
    /// Numeric value in game units.
    pub value: f64,
}

/// One aggregated material quantity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialTotal {
    /// GOOD material key.
    pub material: MaterialKey,
    /// Total consumed quantity.
    pub quantity: u32,
}

/// Experience, extra levels, and materials needed by one character trial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterGrowthCost {
    /// Cumulative character experience from level one to the target level.
    pub experience: u32,
    /// Masterless Stella Fortuna (`104300`) items from level one to the target.
    pub stella_fortuna: u32,
    /// Internal ID of the extra-level material, `104300`.
    pub stella_fortuna_material: InternalId,
    /// Ascension and talent materials in ascending GOOD-key order.
    pub materials: Vec<MaterialTotal>,
}

/// Complete character trial result.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterTrialResult {
    /// Computed panel values.
    pub stats: CharacterStats,
    /// Talent levels after constellation bonuses.
    pub effective_talents: TalentLevels,
    /// Experience, extra levels, and aggregated materials.
    pub costs: CharacterGrowthCost,
}

/// One rendered talent multiplier row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TalentMultiplierRow {
    /// Player-facing label before the `|` separator.
    pub label: String,
    /// Text with every placeholder substituted.
    pub value: String,
}

/// One weapon trial request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponTrial {
    /// Target weapon level from one to ninety.
    pub level: u8,
    /// Reached ascension phase from zero to six.
    pub phase: u8,
    /// Refinement rank from one to five.
    pub refinement: u8,
}

impl WeaponTrial {
    /// Creates one weapon trial request.
    #[must_use]
    pub const fn new(level: u8, phase: u8, refinement: u8) -> Self {
        Self {
            level,
            phase,
            refinement,
        }
    }
}

/// One weapon's computed panel values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponStats {
    /// Weapon level the values belong to.
    pub level: u8,
    /// Ascension phase the values belong to.
    pub phase: u8,
    /// Computed base attack.
    pub attack: f64,
    /// Computed secondary stat, when the weapon records one.
    pub secondary: Option<StatValue>,
}

/// Experience and materials needed by one weapon trial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeaponGrowthCost {
    /// Cumulative weapon experience from level one to the target level.
    pub experience: u32,
    /// Ascension materials in ascending GOOD-key order.
    pub materials: Vec<MaterialTotal>,
}

/// Complete weapon trial result.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponTrialResult {
    /// Computed panel values.
    pub stats: WeaponStats,
    /// Refinement passive of the requested rank.
    pub refinement: RefinementPassive,
    /// Experience and aggregated ascension materials.
    pub costs: WeaponGrowthCost,
}

/// One artifact main-stat tier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArtifactStatTier {
    /// Artifact level from zero to twenty.
    pub level: u8,
    /// Main-stat value at this level.
    pub value: f64,
}

/// Main-stat tiers of one stat for a slot and rarity.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactMainStatSeries {
    /// Main stat.
    pub stat: StatKey,
    /// Available tiers in ascending level order.
    pub tiers: Vec<ArtifactStatTier>,
}

/// Sub-stat roll tiers of one stat for a rarity.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactSubStatSeries {
    /// Sub stat.
    pub stat: StatKey,
    /// Distinct roll values from lowest to highest.
    pub tiers: Vec<f64>,
}

/// Computes a character's panel values for one level and ascension phase.
pub fn character_stats(
    character: &Character,
    growth: &GrowthTable,
    trial: CharacterTrial,
) -> Result<CharacterStats, DataError> {
    validate_character_progress(trial.level, trial.phase)?;
    let base = character
        .base_stats
        .ok_or_else(|| DataError::MissingField {
            field: "character.baseStats".to_owned(),
        })?;
    let multipliers = growth
        .character_curve
        .multipliers(trial.level, character.rarity)?;
    let ascension = character_ascension(character, trial.phase)?;
    let hp = validate_stat("character.baseStats", base.hp)? * multipliers.hp
        + ascension.map_or(0.0, |row| row.hp);
    let attack = validate_stat("character.baseStats", base.attack)? * multipliers.attack
        + ascension.map_or(0.0, |row| row.attack);
    let defense = validate_stat("character.baseStats", base.defense)? * multipliers.hp
        + ascension.map_or(0.0, |row| row.defense);
    let specialized = character.specialized_stat.map(|stat| StatValue {
        stat,
        value: ascension.map_or(0.0, |row| row.specialized),
    });
    Ok(CharacterStats {
        level: trial.level,
        phase: trial.phase,
        hp,
        attack,
        defense,
        crit_rate: validate_stat("character.baseStats", base.crit_rate)?,
        crit_damage: validate_stat("character.baseStats", base.crit_damage)?,
        specialized,
    })
}

/// Aggregates ascension, talent, experience, and extra-level costs.
///
/// Talent material costs stop at level ten; constellation levels eleven to
/// thirteen need no additional materials. For the Traveler, pass the chosen
/// element's depot so only that element's talent costs are aggregated. The
/// returned `stella_fortuna` count is cumulative from level one: level 95
/// carries one item and level 100 carries three (one at 95 plus two at 100).
pub fn character_growth_cost(
    character: &Character,
    growth: &GrowthTable,
    depot: &SkillDepot,
    trial: CharacterTrial,
) -> Result<CharacterGrowthCost, DataError> {
    validate_character_progress(trial.level, trial.phase)?;
    trial.talents.validate()?;
    let level_cost = growth.character_level_cost(1, trial.level)?;
    let mut materials = BTreeMap::new();
    for phase in 1..=trial.phase {
        let cost = character
            .ascension_costs
            .iter()
            .find(|cost| cost.phase == phase)
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "characterAscensionCosts",
                key: phase.to_string(),
            })?;
        add_materials(&mut materials, &cost.materials)?;
    }
    for talent in CombatTalent::ALL {
        for level in 2..=trial.talents.get(*talent) {
            let cost = depot
                .talent_costs
                .iter()
                .find(|cost| cost.level == level)
                .ok_or_else(|| DataError::MissingTableEntry {
                    table: "talentCosts",
                    key: level.to_string(),
                })?;
            add_materials(&mut materials, &cost.materials)?;
        }
    }
    Ok(CharacterGrowthCost {
        experience: level_cost.experience,
        stella_fortuna: level_cost.stella_fortuna,
        stella_fortuna_material: crate::growth::MASTERLESS_STELLA_FORTUNA_ID,
        materials: total_materials(materials),
    })
}

/// Returns the effective talent levels after constellation bonuses.
pub fn constellation_talent_levels(
    base: TalentLevels,
    constellation: u8,
) -> Result<TalentLevels, DataError> {
    base.validate()?;
    if constellation > 6 {
        return Err(level_error("constellation", u16::from(constellation), 0, 6));
    }
    let skill_bonus = if constellation >= 3 { 3 } else { 0 };
    let burst_bonus = if constellation >= 5 { 3 } else { 0 };
    Ok(TalentLevels {
        normal_attack: base.normal_attack,
        elemental_skill: base.elemental_skill.saturating_add(skill_bonus).min(13),
        elemental_burst: base.elemental_burst.saturating_add(burst_bonus).min(13),
    })
}

/// Computes one character's stats, effective talents, and growth costs.
///
/// For the Traveler, pass the chosen element's depot as `depot`.
pub fn character_trial(
    character: &Character,
    growth: &GrowthTable,
    depot: &SkillDepot,
    trial: CharacterTrial,
) -> Result<CharacterTrialResult, DataError> {
    let effective_talents = trial.effective_talents()?;
    Ok(CharacterTrialResult {
        stats: character_stats(character, growth, trial)?,
        effective_talents,
        costs: character_growth_cost(character, growth, depot, trial)?,
    })
}

/// Renders one combat talent's multiplier rows at a talent level.
pub fn talent_multipliers(
    depot: &SkillDepot,
    talent: CombatTalent,
    level: u8,
) -> Result<Vec<TalentMultiplierRow>, DataError> {
    if !(1..=TALENT_MAX_LEVEL).contains(&level) {
        return Err(level_error(
            "talent",
            u16::from(level),
            1,
            u16::from(TALENT_MAX_LEVEL),
        ));
    }
    let skill = talent.skill(depot);
    let scaling = skill
        .scaling
        .iter()
        .find(|scaling| scaling.level == level)
        .ok_or_else(|| DataError::MissingTableEntry {
            table: "talentScaling",
            key: level.to_string(),
        })?;
    skill
        .labels
        .iter()
        .map(|label| render_talent_label(label, &scaling.values))
        .collect()
}

/// Computes a weapon's base attack and secondary stat.
pub fn weapon_stats(
    weapon: &Weapon,
    growth: &GrowthTable,
    trial: WeaponTrial,
) -> Result<WeaponStats, DataError> {
    validate_weapon_progress(growth, weapon, trial.level, trial.phase)?;
    let attack_multiplier = match weapon
        .attack_curve
        .as_deref()
        .filter(|curve| !curve.is_empty())
    {
        Some(family) => growth.weapon_curve.family_multiplier(trial.level, family)?,
        None => {
            growth
                .weapon_curve
                .multipliers(trial.level, weapon.rarity)?
                .attack
        }
    };
    let ascension = weapon_ascension(weapon, trial.phase)?;
    let attack = validate_stat("weapon.baseAttack", weapon.base_attack)? * attack_multiplier
        + ascension.map_or(0.0, |row| row.attack);
    let secondary = match (weapon.base_secondary_stat, weapon.secondary_stat) {
        (Some(base), Some(stat)) => {
            let multiplier = match weapon
                .secondary_curve
                .as_deref()
                .filter(|curve| !curve.is_empty())
            {
                Some(family) => growth.weapon_curve.family_multiplier(trial.level, family)?,
                None => growth.weapon_curve.secondary_multiplier(trial.level)?,
            };
            Some(StatValue {
                stat,
                value: validate_stat("weapon.baseSecondaryStat", base)? * multiplier
                    + ascension.map_or(0.0, |row| row.specialized),
            })
        }
        (None, None) => None,
        (Some(_), None) => {
            return Err(DataError::MissingField {
                field: "weapon.secondaryStat".to_owned(),
            });
        }
        (None, Some(_)) => {
            return Err(DataError::MissingField {
                field: "weapon.baseSecondaryStat".to_owned(),
            });
        }
    };
    Ok(WeaponStats {
        level: trial.level,
        phase: trial.phase,
        attack,
        secondary,
    })
}

/// Returns one weapon refinement passive.
pub fn weapon_refinement(weapon: &Weapon, rank: u8) -> Result<RefinementPassive, DataError> {
    if !(1..=5).contains(&rank) {
        return Err(level_error("weaponRefinement", u16::from(rank), 1, 5));
    }
    weapon
        .refinements
        .iter()
        .find(|passive| passive.rank == rank)
        .cloned()
        .ok_or_else(|| DataError::MissingTableEntry {
            table: "weaponRefinement",
            key: rank.to_string(),
        })
}

/// Aggregates weapon experience and ascension materials.
pub fn weapon_growth_cost(
    weapon: &Weapon,
    growth: &GrowthTable,
    trial: WeaponTrial,
) -> Result<WeaponGrowthCost, DataError> {
    validate_weapon_progress(growth, weapon, trial.level, trial.phase)?;
    let experience = growth
        .weapon_experience
        .between(weapon.rarity, 1, trial.level)?;
    let mut materials = BTreeMap::new();
    for phase in 1..=trial.phase {
        let cost = weapon
            .ascension_costs
            .iter()
            .find(|cost| cost.phase == phase)
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "weaponAscensionCosts",
                key: phase.to_string(),
            })?;
        add_materials(&mut materials, &cost.materials)?;
    }
    Ok(WeaponGrowthCost {
        experience,
        materials: total_materials(materials),
    })
}

/// Computes one weapon's stats, refinement, and growth costs.
pub fn weapon_trial(
    weapon: &Weapon,
    growth: &GrowthTable,
    trial: WeaponTrial,
) -> Result<WeaponTrialResult, DataError> {
    Ok(WeaponTrialResult {
        stats: weapon_stats(weapon, growth, trial)?,
        refinement: weapon_refinement(weapon, trial.refinement)?,
        costs: weapon_growth_cost(weapon, growth, trial)?,
    })
}

/// Returns every main-stat tier available to one slot and rarity.
pub fn artifact_main_stat_tiers(
    table: &ArtifactMainStatTable,
    slot: SlotKey,
    rarity: Rarity,
) -> Result<Vec<ArtifactMainStatSeries>, DataError> {
    let rows = table
        .rows()
        .iter()
        .filter(|row| row.rarity == rarity)
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Err(DataError::MissingTableEntry {
            table: "artifactMainStats",
            key: rarity.value().to_string(),
        });
    }
    let mut series = Vec::new();
    for stat in artifact_main_stats(slot) {
        let mut tiers = rows
            .iter()
            .filter_map(|row| {
                row.values.get(stat).copied().map(|value| ArtifactStatTier {
                    level: row.level,
                    value,
                })
            })
            .collect::<Vec<_>>();
        if tiers.is_empty() {
            return Err(DataError::MissingTableEntry {
                table: "artifactMainStats",
                key: format!("{}:{stat}", rarity.value()),
            });
        }
        tiers.sort_by_key(|tier| tier.level);
        series.push(ArtifactMainStatSeries { stat: *stat, tiers });
    }
    Ok(series)
}

/// Returns every sub-stat roll tier available to one rarity.
pub fn artifact_sub_stat_tiers(
    table: &ArtifactSubStatTable,
    rarity: Rarity,
) -> Result<Vec<ArtifactSubStatSeries>, DataError> {
    ARTIFACT_SUB_STATS
        .iter()
        .map(|stat| {
            Ok(ArtifactSubStatSeries {
                stat: *stat,
                tiers: table.tiers(rarity, *stat)?.to_vec(),
            })
        })
        .collect()
}

fn artifact_main_stats(slot: SlotKey) -> &'static [StatKey] {
    match slot {
        SlotKey::Flower => &FLOWER_MAIN_STATS,
        SlotKey::Plume => &PLUME_MAIN_STATS,
        SlotKey::Sands => &SANDS_MAIN_STATS,
        SlotKey::Goblet => &GOBLET_MAIN_STATS,
        SlotKey::Circlet => &CIRCLET_MAIN_STATS,
    }
}

fn validate_character_progress(level: u8, phase: u8) -> Result<(), DataError> {
    if !(1..=100).contains(&level) {
        return Err(level_error("characterLevel", u16::from(level), 1, 100));
    }
    let (Some(min_level), Some(max_level)) = (
        CHARACTER_PHASE_MIN_LEVEL.get(usize::from(phase)),
        CHARACTER_PHASE_MAX_LEVEL.get(usize::from(phase)),
    ) else {
        return Err(level_error("characterPhase", u16::from(phase), 0, 6));
    };
    if level < *min_level || level > *max_level {
        return Err(level_error(
            "characterPhase",
            u16::from(level),
            u16::from(*min_level),
            u16::from(*max_level),
        ));
    }
    Ok(())
}

fn validate_weapon_progress(
    growth: &GrowthTable,
    weapon: &Weapon,
    level: u8,
    phase: u8,
) -> Result<(), DataError> {
    let max_level = growth.weapon_experience.curve(weapon.rarity)?.max_level();
    if !(1..=max_level).contains(&level) {
        return Err(level_error(
            "weaponLevel",
            u16::from(level),
            1,
            u16::from(max_level),
        ));
    }
    let (Some(min_level), Some(max_level)) = (
        WEAPON_PHASE_MIN_LEVEL.get(usize::from(phase)),
        WEAPON_PHASE_MAX_LEVEL.get(usize::from(phase)),
    ) else {
        return Err(level_error("weaponPhase", u16::from(phase), 0, 6));
    };
    if level < *min_level || level > *max_level {
        return Err(level_error(
            "weaponPhase",
            u16::from(level),
            u16::from(*min_level),
            u16::from(*max_level),
        ));
    }
    Ok(())
}

fn character_ascension(
    character: &Character,
    phase: u8,
) -> Result<Option<&CharacterAscension>, DataError> {
    if phase == 0 {
        return Ok(None);
    }
    let row = character
        .ascension_stats
        .iter()
        .find(|row| row.phase == phase)
        .ok_or_else(|| DataError::MissingTableEntry {
            table: "characterAscension",
            key: phase.to_string(),
        })?;
    for value in [row.hp, row.attack, row.defense, row.specialized] {
        validate_stat("character.ascensionStats", value)?;
    }
    Ok(Some(row))
}

fn weapon_ascension(weapon: &Weapon, phase: u8) -> Result<Option<&WeaponAscension>, DataError> {
    if phase == 0 {
        return Ok(None);
    }
    let row = weapon
        .ascension_stats
        .iter()
        .find(|row| row.phase == phase)
        .ok_or_else(|| DataError::MissingTableEntry {
            table: "weaponAscension",
            key: phase.to_string(),
        })?;
    for value in [row.attack, row.specialized] {
        validate_stat("weapon.ascensionStats", value)?;
    }
    Ok(Some(row))
}

fn add_materials(
    totals: &mut BTreeMap<MaterialKey, u32>,
    materials: &[MaterialCost],
) -> Result<(), DataError> {
    for cost in materials {
        let total = totals.entry(cost.material.clone()).or_insert(0);
        *total = total
            .checked_add(cost.quantity)
            .ok_or_else(|| DataError::InvalidTable {
                table: "materialCosts",
                reason: "材料数量累计溢出".to_owned(),
            })?;
    }
    Ok(())
}

fn total_materials(totals: BTreeMap<MaterialKey, u32>) -> Vec<MaterialTotal> {
    totals
        .into_iter()
        .map(|(material, quantity)| MaterialTotal { material, quantity })
        .collect()
}

fn render_talent_label(label: &str, values: &[f64]) -> Result<TalentMultiplierRow, DataError> {
    let (name, template) = label.split_once('|').unwrap_or((label, ""));
    Ok(TalentMultiplierRow {
        label: name.to_owned(),
        value: render_talent_template(template, values)?,
    })
}

fn render_talent_template(template: &str, values: &[f64]) -> Result<String, DataError> {
    let mut output = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        output.push_str(&rest[..start]);
        let end = rest[start..]
            .find('}')
            .map(|offset| start + offset)
            .ok_or_else(|| invalid_table("talentLabels", "天赋倍率标签缺少右花括号"))?;
        let placeholder = &rest[start + 1..end];
        let (name, format) = placeholder.split_once(':').unwrap_or((placeholder, ""));
        let value = name
            .strip_prefix("param")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| values.get(index))
            .copied()
            .ok_or_else(|| DataError::MissingTableEntry {
                table: "talentScaling",
                key: name.to_owned(),
            })?;
        output.push_str(&format_talent_value(value, format)?);
        rest = &rest[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

fn format_talent_value(value: f64, format: &str) -> Result<String, DataError> {
    let (scale, spec) = if let Some(spec) = format.strip_suffix('P') {
        (100.0, spec)
    } else {
        (1.0, format)
    };
    let scaled = value * scale;
    match spec {
        "" | "N" if scale > 1.0 => Ok(format!("{scaled:.1}%")),
        "" | "N" => Ok(trim_float(scaled)),
        "I" => Ok(format!("{scaled:.0}")),
        spec if spec.starts_with('F') => {
            let precision = spec[1..]
                .parse::<usize>()
                .map_err(|_| invalid_table("talentLabels", "天赋倍率格式无效"))?;
            if precision > 10 {
                return Err(invalid_table("talentLabels", "天赋倍率精度超出上限"));
            }
            let mut text = format!("{scaled:.precision$}");
            if scale > 1.0 {
                text.push('%');
            }
            Ok(text)
        }
        _ => Err(invalid_table("talentLabels", "天赋倍率格式无效")),
    }
}

fn trim_float(value: f64) -> String {
    let mut text = format!("{value}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

fn validate_stat(table: &'static str, value: f64) -> Result<f64, DataError> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(invalid_table(table, "数值必须是非负有限数"))
    }
}

fn level_error(table: &'static str, level: u16, min: u16, max: u16) -> DataError {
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
    reason = "calculation fixtures and assertions fail fast with their context"
)]
mod tests;
