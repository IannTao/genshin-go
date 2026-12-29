//! Strong typed domain entities carried by the game resource pack.
//!
//! The model covers characters with cohesive skill depots, weapons, artifact
//! sets, materials, domains, enemies, achievements, achievement groups, foods,
//! and crafting recipes. Every entity keeps its stable internal ID, its GOOD
//! alias where one exists, and its typed icon fields (`iconName` / `iconUrl`,
//! plus the character side portrait, weapon ascension icon, and the five
//! artifact slot icons).
//!
//! A normal character holds one [`SkillDepot`]. The Traveler (空 / 荧) holds
//! one depot per element while the entity keeps the unified equipment key
//! (`Traveler`), the per-element GOOD keys (`TravelerAnemo`, ...), and the
//! existing local growth compatibility keys (`traveler-702` .. `traveler-708`).
//!
//! [`EntityCatalog`] is the pack body and can be projected into the plain
//! [`IndexSource`] consumed by [`crate::index::GameDataIndex::build`].

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::DataError;
use crate::index::{
    AchievementRecord, CharacterRecord, EntityKind, EntityRef, IndexSource, KeyedRecord,
    MaterialConsumer, MaterialUsage, MaterialUsageRecord, SearchTermRecord,
};
use crate::keys::{
    ArtifactSetKey, CharacterKey, InternalId, MaterialKey, SlotKey, StatKey, WeaponKey,
};

/// Internal ID of the male Traveler, 空.
pub const TRAVELER_AETHER_ID: InternalId = InternalId::new(10_000_005);

/// Internal ID of the female Traveler, 荧.
pub const TRAVELER_LUMINE_ID: InternalId = InternalId::new(10_000_007);

/// Unified equipment position key shared by both Travelers.
pub const TRAVELER_LOADOUT_KEY: &str = "Traveler";

/// Declares one closed enum serialized as its stable wire text.
macro_rules! wire_enum {
    (
        $(#[$enum_doc:meta])*
        $name:ident, $kind:literal, {
            $(
                $(#[$variant_doc:meta])*
                $variant:ident => $wire:literal
            ),+ $(,)?
        }
    ) => {
        $(#[$enum_doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $(
                $(#[$variant_doc])*
                $variant,
            )+
        }

        impl $name {
            /// Every variant in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Returns the stable wire text of this variant.
            #[must_use]
            pub const fn as_key(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire,)+
                }
            }

            /// Parses one wire value and rejects unknown members.
            pub fn from_key(raw: &str) -> Result<Self, DataError> {
                match raw {
                    $($wire => Ok(Self::$variant),)+
                    other => Err(DataError::UnknownEnumValue {
                        kind: $kind,
                        value: other.to_owned(),
                    }),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_key())
            }
        }

        impl FromStr for $name {
            type Err = DataError;

            fn from_str(raw: &str) -> Result<Self, Self::Err> {
                Self::from_key(raw)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.as_key().to_owned()
            }
        }

        impl TryFrom<String> for $name {
            type Error = DataError;

            fn try_from(raw: String) -> Result<Self, Self::Error> {
                Self::from_key(&raw)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_key())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::from_key(&raw).map_err(serde::de::Error::custom)
            }
        }
    };
}

wire_enum!(
    /// One of the seven playable elements.
    Element, "Element", {
        /// Anemo.
        Anemo => "Anemo",
        /// Geo.
        Geo => "Geo",
        /// Electro.
        Electro => "Electro",
        /// Hydro.
        Hydro => "Hydro",
        /// Pyro.
        Pyro => "Pyro",
        /// Cryo.
        Cryo => "Cryo",
        /// Dendro.
        Dendro => "Dendro",
    }
);

wire_enum!(
    /// Weapon class of a character or weapon.
    WeaponType, "WeaponType", {
        /// One-handed sword.
        Sword => "Sword",
        /// Claymore.
        Claymore => "Claymore",
        /// Polearm.
        Polearm => "Polearm",
        /// Bow.
        Bow => "Bow",
        /// Catalyst.
        Catalyst => "Catalyst",
    }
);

wire_enum!(
    /// Upstream material category.
    MaterialCategory, "MaterialCategory", {
        /// Adsorbate used by the alchemy bench.
        Adsorbate => "ADSORBATE",
        /// Character and weapon ascension material.
        AvatarMaterial => "AVATAR_MATERIAL",
        /// Consumable.
        Consumable => "CONSUME",
        /// Elemental crystal.
        ElementalCrystal => "ELEM_CRYSTAL",
        /// Exchange item.
        Exchange => "EXCHANGE",
        /// Experience fruit.
        ExperienceFruit => "EXP_FRUIT",
        /// Fishing bait.
        FishBait => "FISH_BAIT",
        /// Fishing rod.
        FishingRod => "FISH_ROD",
        /// Virtual item.
        VirtualItem => "ITEM_VIRTUAL",
        /// Item that only restores HP.
        HealingNotice => "NOTICE_ADD_HP",
        /// Weapon enhancement material.
        WeaponEnhancement => "WEAPON_EXP_STONE",
        /// Wood.
        Wood => "WOOD",
    }
);

wire_enum!(
    /// Reward family of one domain.
    DomainType, "DomainType", {
        /// Artifact domain.
        Artifact => "Artifact",
        /// Character talent domain.
        CharacterTalent => "CharacterTalent",
        /// Weapon ascension domain.
        WeaponAscension => "WeaponAscension",
    }
);

wire_enum!(
    /// Combat class of one enemy.
    EnemyType, "EnemyType", {
        /// Common enemy.
        Common => "Common",
        /// Elite enemy.
        Elite => "Elite",
        /// Boss enemy.
        Boss => "Boss",
    }
);

wire_enum!(
    /// Upstream monster family of one enemy.
    MonsterType, "MonsterType", {
        /// Ordinary monster.
        Ordinary => "Ordinary",
        /// Boss monster.
        Boss => "Boss",
    }
);

wire_enum!(
    /// Food category.
    FoodType, "FoodType", {
        /// Standard dish.
        Normal => "Normal",
        /// Character specialty dish.
        Specialty => "Specialty",
    }
);

wire_enum!(
    /// Player-facing food effect family.
    FoodFilter, "FoodFilter", {
        /// Attack-boosting dish.
        Attack => "Attack",
        /// Defense-boosting dish.
        Defense => "Defense",
        /// Utility dish.
        Functional => "Functional",
        /// Healing dish.
        Healing => "Healing",
    }
);

wire_enum!(
    /// Existing local growth compatibility key of one Traveler element.
    TravelerGrowthKey, "TravelerGrowthKey", {
        /// `traveler-702`, Pyro.
        Pyro => "traveler-702",
        /// `traveler-703`, Hydro.
        Hydro => "traveler-703",
        /// `traveler-704`, Anemo.
        Anemo => "traveler-704",
        /// `traveler-705`, Cryo.
        Cryo => "traveler-705",
        /// `traveler-706`, Geo.
        Geo => "traveler-706",
        /// `traveler-707`, Electro.
        Electro => "traveler-707",
        /// `traveler-708`, Dendro.
        Dendro => "traveler-708",
    }
);

impl TravelerGrowthKey {
    /// Returns the element this compatibility key belongs to.
    #[must_use]
    pub const fn element(self) -> Element {
        match self {
            Self::Pyro => Element::Pyro,
            Self::Hydro => Element::Hydro,
            Self::Anemo => Element::Anemo,
            Self::Cryo => Element::Cryo,
            Self::Geo => Element::Geo,
            Self::Electro => Element::Electro,
            Self::Dendro => Element::Dendro,
        }
    }

    /// Returns the compatibility key of one element.
    #[must_use]
    pub const fn for_element(element: Element) -> Self {
        match element {
            Element::Pyro => Self::Pyro,
            Element::Hydro => Self::Hydro,
            Element::Anemo => Self::Anemo,
            Element::Cryo => Self::Cryo,
            Element::Geo => Self::Geo,
            Element::Electro => Self::Electro,
            Element::Dendro => Self::Dendro,
        }
    }
}

impl Element {
    /// Returns the GOOD Traveler key for this element, such as `TravelerAnemo`.
    #[must_use]
    pub const fn traveler_good_key(self) -> &'static str {
        match self {
            Self::Anemo => "TravelerAnemo",
            Self::Geo => "TravelerGeo",
            Self::Electro => "TravelerElectro",
            Self::Hydro => "TravelerHydro",
            Self::Pyro => "TravelerPyro",
            Self::Cryo => "TravelerCryo",
            Self::Dendro => "TravelerDendro",
        }
    }
}

/// Rarity from one to five stars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
#[repr(u8)]
pub enum Rarity {
    /// One star.
    One = 1,
    /// Two stars.
    Two = 2,
    /// Three stars.
    Three = 3,
    /// Four stars.
    Four = 4,
    /// Five stars.
    Five = 5,
}

impl Rarity {
    /// Every rarity in ascending order.
    pub const ALL: &'static [Self] = &[Self::One, Self::Two, Self::Three, Self::Four, Self::Five];

    /// Returns the integer star count.
    #[must_use]
    pub const fn value(self) -> u8 {
        self as u8
    }

    /// Parses one star count and rejects values outside one to five.
    pub fn from_value(raw: u8) -> Result<Self, DataError> {
        match raw {
            1 => Ok(Self::One),
            2 => Ok(Self::Two),
            3 => Ok(Self::Three),
            4 => Ok(Self::Four),
            5 => Ok(Self::Five),
            other => Err(DataError::UnknownEnumValue {
                kind: "Rarity",
                value: other.to_string(),
            }),
        }
    }
}

impl TryFrom<u8> for Rarity {
    type Error = DataError;

    fn try_from(raw: u8) -> Result<Self, Self::Error> {
        Self::from_value(raw)
    }
}

impl From<Rarity> for u8 {
    fn from(value: Rarity) -> Self {
        value.value()
    }
}

/// Base icon shared by every entity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Icon {
    /// Stable icon asset name.
    pub icon_name: String,
    /// Optional official icon URL.
    pub icon_url: Option<String>,
}

impl Icon {
    /// Creates one icon from its asset name and optional URL.
    #[must_use]
    pub fn new(name: impl Into<String>, url: Option<String>) -> Self {
        Self {
            icon_name: name.into(),
            icon_url: url,
        }
    }
}

/// Character side portrait icon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideIcon {
    /// Stable side portrait asset name.
    pub side_icon_name: String,
    /// Optional official side portrait URL.
    pub side_icon_url: Option<String>,
}

/// Weapon ascension icon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AscensionIcon {
    /// Stable ascension asset name.
    pub ascension_icon_name: String,
    /// Optional official ascension URL.
    pub ascension_icon_url: Option<String>,
}

/// The five artifact slot icons.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSlotIcons {
    /// Flower icon name.
    pub flower_icon_name: String,
    /// Flower icon URL.
    pub flower_icon_url: Option<String>,
    /// Plume icon name.
    pub plume_icon_name: String,
    /// Plume icon URL.
    pub plume_icon_url: Option<String>,
    /// Sands icon name.
    pub sands_icon_name: String,
    /// Sands icon URL.
    pub sands_icon_url: Option<String>,
    /// Goblet icon name.
    pub goblet_icon_name: String,
    /// Goblet icon URL.
    pub goblet_icon_url: Option<String>,
    /// Circlet icon name.
    pub circlet_icon_name: String,
    /// Circlet icon URL.
    pub circlet_icon_url: Option<String>,
}

/// One material and the amount consumed by a growth step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialCost {
    /// GOOD material key.
    pub material: MaterialKey,
    /// Consumed quantity.
    pub quantity: u32,
}

impl MaterialCost {
    /// Creates one material cost line.
    #[must_use]
    pub fn new(material: MaterialKey, quantity: u32) -> Self {
        Self { material, quantity }
    }
}

/// One character or weapon ascension step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AscensionCost {
    /// Ascension phase from one to six.
    pub phase: u8,
    /// Materials consumed by this phase.
    pub materials: Vec<MaterialCost>,
}

impl AscensionCost {
    /// Creates one ascension step.
    #[must_use]
    pub fn new(phase: u8, materials: Vec<MaterialCost>) -> Self {
        Self { phase, materials }
    }
}

/// One talent upgrade step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TalentCost {
    /// Talent level reached by this step, from two to ten.
    pub level: u8,
    /// Materials consumed by this step.
    pub materials: Vec<MaterialCost>,
}

impl TalentCost {
    /// Creates one talent upgrade step.
    #[must_use]
    pub fn new(level: u8, materials: Vec<MaterialCost>) -> Self {
        Self { level, materials }
    }
}

/// Parameter values of one talent level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScalingLevel {
    /// Talent level from one to fifteen.
    pub level: u8,
    /// Parameter values substituted into the label templates.
    pub values: Vec<f64>,
}

impl ScalingLevel {
    /// Creates one talent level with its parameter values.
    #[must_use]
    pub fn new(level: u8, values: Vec<f64>) -> Self {
        Self { level, values }
    }
}

/// One combat talent with its labels and 1–15 level parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatSkill {
    /// Simplified Chinese skill name.
    pub name: String,
    /// Official skill icon asset name.
    #[serde(default)]
    pub icon_name: String,
    /// Simplified Chinese description.
    pub description: String,
    /// Label templates such as `一段伤害|{param1:F1P}`.
    pub labels: Vec<String>,
    /// Parameter values for every talent level from one to fifteen.
    pub scaling: Vec<ScalingLevel>,
}

impl CombatSkill {
    /// Creates one combat talent.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        labels: Vec<String>,
        scaling: Vec<ScalingLevel>,
    ) -> Self {
        Self {
            name: name.into(),
            icon_name: String::new(),
            description: description.into(),
            labels,
            scaling,
        }
    }

    /// Sets the official skill icon asset name.
    #[must_use]
    pub fn with_icon_name(mut self, icon_name: impl Into<String>) -> Self {
        self.icon_name = icon_name.into();
        self
    }

    /// Rejects missing or out-of-range talent levels.
    fn validate(&self) -> Result<(), DataError> {
        let mut levels = [false; 15];
        for scaling in &self.scaling {
            let index = usize::from(scaling.level).checked_sub(1);
            match index {
                Some(index) if index < levels.len() => levels[index] = true,
                _ => {
                    return Err(DataError::UnknownEnumValue {
                        kind: "TalentLevel",
                        value: scaling.level.to_string(),
                    });
                }
            }
        }
        if levels.iter().all(|present| *present) {
            Ok(())
        } else {
            Err(DataError::MissingField {
                field: "combatSkill.scaling".to_owned(),
            })
        }
    }
}

/// One innate (passive) talent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveTalent {
    /// Simplified Chinese talent name.
    pub name: String,
    /// Official innate talent icon asset name.
    #[serde(default)]
    pub icon_name: String,
    /// Simplified Chinese description.
    pub description: String,
}

impl PassiveTalent {
    /// Creates one innate talent.
    #[must_use]
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            icon_name: String::new(),
            description: description.into(),
        }
    }

    /// Sets the official innate talent icon asset name.
    #[must_use]
    pub fn with_icon_name(mut self, icon_name: impl Into<String>) -> Self {
        self.icon_name = icon_name.into();
        self
    }
}

/// One constellation level from one to six.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Constellation {
    /// Constellation level from one to six.
    pub level: u8,
    /// Simplified Chinese constellation name.
    pub name: String,
    /// Official constellation icon asset name.
    #[serde(default)]
    pub icon_name: String,
    /// Simplified Chinese description.
    pub description: String,
}

impl Constellation {
    /// Creates one constellation level.
    #[must_use]
    pub fn new(level: u8, name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            level,
            name: name.into(),
            icon_name: String::new(),
            description: description.into(),
        }
    }

    /// Sets the official constellation icon asset name.
    #[must_use]
    pub fn with_icon_name(mut self, icon_name: impl Into<String>) -> Self {
        self.icon_name = icon_name.into();
        self
    }
}

/// Cohesive skill set of one character or one Traveler element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDepot {
    /// Normal attack.
    pub normal_attack: CombatSkill,
    /// Elemental skill.
    pub elemental_skill: CombatSkill,
    /// Elemental burst.
    pub elemental_burst: CombatSkill,
    /// Innate talents.
    pub passives: Vec<PassiveTalent>,
    /// Constellation levels one to six.
    pub constellations: Vec<Constellation>,
    /// Talent upgrade material costs.
    pub talent_costs: Vec<TalentCost>,
}

impl SkillDepot {
    /// Returns every combat talent name.
    #[must_use]
    pub fn combat_names(&self) -> [&str; 3] {
        [
            &self.normal_attack.name,
            &self.elemental_skill.name,
            &self.elemental_burst.name,
        ]
    }

    /// Rejects incomplete combat scaling or constellations outside one to six.
    pub fn validate(&self) -> Result<(), DataError> {
        self.normal_attack.validate()?;
        self.elemental_skill.validate()?;
        self.elemental_burst.validate()?;
        if self.constellations.len() != 6 {
            return Err(DataError::MissingField {
                field: "skillDepot.constellations".to_owned(),
            });
        }
        let mut levels = [false; 6];
        for constellation in &self.constellations {
            let index = usize::from(constellation.level).checked_sub(1);
            match index {
                Some(index) if index < levels.len() => levels[index] = true,
                _ => {
                    return Err(DataError::UnknownEnumValue {
                        kind: "ConstellationLevel",
                        value: constellation.level.to_string(),
                    });
                }
            }
        }
        if levels.iter().all(|present| *present) {
            Ok(())
        } else {
            Err(DataError::MissingField {
                field: "skillDepot.constellations".to_owned(),
            })
        }
    }
}

/// One Traveler element with its skill depot and compatibility keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelerDepot {
    /// Element of this depot.
    pub element: Element,
    /// GOOD key of this element, such as `TravelerAnemo`.
    pub good_key: CharacterKey,
    /// Existing local growth compatibility key, such as `traveler-704`.
    pub growth_key: TravelerGrowthKey,
    /// Cohesive skills of this element.
    pub skills: SkillDepot,
}

impl TravelerDepot {
    /// Creates one Traveler element depot.
    #[must_use]
    pub fn new(
        element: Element,
        good_key: CharacterKey,
        growth_key: TravelerGrowthKey,
        skills: SkillDepot,
    ) -> Self {
        Self {
            element,
            good_key,
            growth_key,
            skills,
        }
    }
}

/// Seven element depots of the Traveler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelerDepots {
    /// Unified equipment position key, always `Traveler`.
    pub loadout_key: CharacterKey,
    /// One depot per element.
    pub skill_depots: [TravelerDepot; 7],
}

impl TravelerDepots {
    /// Creates a validated seven-element depot set.
    pub fn new(
        loadout_key: CharacterKey,
        skill_depots: [TravelerDepot; 7],
    ) -> Result<Self, DataError> {
        let depots = Self {
            loadout_key,
            skill_depots,
        };
        depots.validate()?;
        Ok(depots)
    }

    /// Returns every element in the set.
    #[must_use]
    pub fn elements(&self) -> Vec<Element> {
        self.skill_depots
            .iter()
            .map(|depot| depot.element)
            .collect()
    }

    /// Rejects a missing element, a mismatched growth key, or a foreign loadout key.
    pub fn validate(&self) -> Result<(), DataError> {
        if self.loadout_key.as_str() != TRAVELER_LOADOUT_KEY {
            return Err(DataError::UnknownEnumValue {
                kind: "TravelerLoadoutKey",
                value: self.loadout_key.as_str().to_owned(),
            });
        }
        let mut seen = [false; 7];
        for depot in &self.skill_depots {
            let index = Element::ALL
                .iter()
                .position(|element| *element == depot.element)
                .ok_or_else(|| DataError::UnknownEnumValue {
                    kind: "TravelerElement",
                    value: depot.element.to_string(),
                })?;
            if seen[index] {
                return Err(DataError::UnknownEnumValue {
                    kind: "TravelerElement",
                    value: depot.element.to_string(),
                });
            }
            seen[index] = true;
            if depot.growth_key.element() != depot.element {
                return Err(DataError::UnknownEnumValue {
                    kind: "TravelerGrowthKey",
                    value: depot.growth_key.as_key().to_owned(),
                });
            }
            depot.skills.validate()?;
        }
        if seen.iter().all(|present| *present) {
            Ok(())
        } else {
            Err(DataError::MissingField {
                field: "traveler.skillDepots".to_owned(),
            })
        }
    }
}

/// Level-one combat stats of one character before ascension bonuses.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterBaseStats {
    /// Level-one HP.
    pub hp: f64,
    /// Level-one attack.
    pub attack: f64,
    /// Level-one defense.
    pub defense: f64,
    /// Base critical-hit rate, usually `0.05`.
    pub crit_rate: f64,
    /// Base critical-hit damage, usually `0.5`.
    pub crit_damage: f64,
}

impl CharacterBaseStats {
    /// Creates one level-one stat block.
    #[must_use]
    pub const fn new(hp: f64, attack: f64, defense: f64, crit_rate: f64, crit_damage: f64) -> Self {
        Self {
            hp,
            attack,
            defense,
            crit_rate,
            crit_damage,
        }
    }
}

/// Stat bonus granted by one character ascension phase.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterAscension {
    /// Ascension phase from one to six.
    pub phase: u8,
    /// Highest level reachable in this phase.
    pub max_level: u8,
    /// HP added after ascension.
    pub hp: f64,
    /// Attack added after ascension.
    pub attack: f64,
    /// Defense added after ascension.
    pub defense: f64,
    /// Ascension stat added by this phase.
    pub specialized: f64,
}

impl CharacterAscension {
    /// Creates one character ascension bonus.
    #[must_use]
    pub const fn new(
        phase: u8,
        max_level: u8,
        hp: f64,
        attack: f64,
        defense: f64,
        specialized: f64,
    ) -> Self {
        Self {
            phase,
            max_level,
            hp,
            attack,
            defense,
            specialized,
        }
    }
}

/// Attack and secondary-stat bonus granted by one weapon ascension phase.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponAscension {
    /// Ascension phase from one to six.
    pub phase: u8,
    /// Highest level reachable in this phase.
    pub max_level: u8,
    /// Base attack added after ascension.
    pub attack: f64,
    /// Secondary stat added after ascension.
    pub specialized: f64,
}

impl WeaponAscension {
    /// Creates one weapon ascension bonus.
    #[must_use]
    pub const fn new(phase: u8, max_level: u8, attack: f64, specialized: f64) -> Self {
        Self {
            phase,
            max_level,
            attack,
            specialized,
        }
    }
}

/// Character skill repertoire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "depot", rename_all = "camelCase")]
pub enum CharacterDepots {
    /// Normal character with exactly one skill depot.
    Single(Box<SkillDepot>),
    /// Traveler with one skill depot per element.
    Traveler(Box<TravelerDepots>),
}

/// One playable character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    /// Stable in-game character ID.
    pub id: InternalId,
    /// Canonical GOOD character key (`Traveler` for both Travelers).
    pub key: CharacterKey,
    /// Simplified Chinese name.
    pub name: String,
    /// Simplified Chinese title or epithet.
    pub title: String,
    /// Simplified Chinese profile description.
    pub description: String,
    /// Character rarity.
    pub rarity: Rarity,
    /// Character element; absent for the Traveler's base form.
    pub element: Option<Element>,
    /// Weapon class.
    pub weapon_type: WeaponType,
    /// Simplified Chinese region name.
    pub region: String,
    /// Simplified Chinese affiliation.
    pub affiliation: String,
    /// Simplified Chinese constellation name.
    pub constellation: String,
    /// Birthday such as `9/21`, when recorded.
    pub birthday: Option<String>,
    /// Ascension material costs.
    pub ascension_costs: Vec<AscensionCost>,
    /// Level-one combat stats; absent when the source does not record them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_stats: Option<CharacterBaseStats>,
    /// Ascension stat bonuses in ascending phase order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ascension_stats: Vec<CharacterAscension>,
    /// Ascension stat raised by [`CharacterAscension::specialized`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specialized_stat: Option<StatKey>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
    /// Side portrait icon.
    #[serde(flatten)]
    pub side_icon: SideIcon,
    /// Official gacha splash-art asset name.
    #[serde(default)]
    pub gacha_icon_name: String,
    /// Skill repertoire.
    pub skill_depots: CharacterDepots,
}

impl Character {
    /// Returns whether this character is the Traveler.
    #[must_use]
    pub const fn is_traveler(&self) -> bool {
        matches!(&self.skill_depots, CharacterDepots::Traveler(_))
    }

    /// Returns the unified equipment position key.
    #[must_use]
    pub fn loadout_key(&self) -> &CharacterKey {
        match &self.skill_depots {
            CharacterDepots::Single(_) => &self.key,
            CharacterDepots::Traveler(traveler) => &traveler.loadout_key,
        }
    }

    /// Returns every skill depot owned by this character.
    #[must_use]
    pub fn skill_depots(&self) -> Vec<&SkillDepot> {
        match &self.skill_depots {
            CharacterDepots::Single(depot) => vec![depot.as_ref()],
            CharacterDepots::Traveler(traveler) => traveler
                .skill_depots
                .iter()
                .map(|depot| &depot.skills)
                .collect(),
        }
    }

    /// Returns every additional GOOD alias beyond the canonical key.
    #[must_use]
    pub fn good_key_aliases(&self) -> Vec<CharacterKey> {
        match &self.skill_depots {
            CharacterDepots::Single(_) => Vec::new(),
            CharacterDepots::Traveler(traveler) => traveler
                .skill_depots
                .iter()
                .map(|depot| depot.good_key.clone())
                .collect(),
        }
    }

    /// Returns every talent and skill name in Simplified Chinese.
    #[must_use]
    pub fn skill_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for depot in self.skill_depots() {
            for name in depot.combat_names() {
                names.push(name.to_owned());
            }
            for passive in &depot.passives {
                names.push(passive.name.clone());
            }
        }
        names
    }

    /// Returns every constellation name in Simplified Chinese.
    #[must_use]
    pub fn constellation_names(&self) -> Vec<String> {
        self.skill_depots()
            .into_iter()
            .flat_map(|depot| depot.constellations.iter().map(|item| item.name.clone()))
            .collect()
    }

    /// Rejects an inconsistent Traveler, incomplete skill depot, or bad stats.
    pub fn validate(&self) -> Result<(), DataError> {
        match &self.skill_depots {
            CharacterDepots::Single(depot) => depot.validate()?,
            CharacterDepots::Traveler(traveler) => {
                if self.id != TRAVELER_AETHER_ID && self.id != TRAVELER_LUMINE_ID {
                    return Err(DataError::UnknownEnumValue {
                        kind: "TravelerId",
                        value: self.id.to_string(),
                    });
                }
                traveler.validate()?;
            }
        }
        self.validate_stats()
    }

    fn validate_stats(&self) -> Result<(), DataError> {
        if let Some(base) = self.base_stats {
            for value in [
                base.hp,
                base.attack,
                base.defense,
                base.crit_rate,
                base.crit_damage,
            ] {
                validate_stat_value("character.baseStats", value)?;
            }
        }
        let mut previous_phase = 0;
        for ascension in &self.ascension_stats {
            if !(1..=6).contains(&ascension.phase) || ascension.phase <= previous_phase {
                return Err(DataError::InvalidTable {
                    table: "character.ascensionStats",
                    reason: "突破阶段必须从 1 开始严格递增且不超过 6".to_owned(),
                });
            }
            if !(1..=90).contains(&ascension.max_level) {
                return Err(DataError::InvalidTable {
                    table: "character.ascensionStats",
                    reason: "突破阶段最高等级必须位于 1..=90".to_owned(),
                });
            }
            for value in [
                ascension.hp,
                ascension.attack,
                ascension.defense,
                ascension.specialized,
            ] {
                validate_stat_value("character.ascensionStats", value)?;
            }
            previous_phase = ascension.phase;
        }
        Ok(())
    }
}

impl Weapon {
    /// Rejects negative stats, incomplete refinements, or bad ascension rows.
    pub fn validate(&self) -> Result<(), DataError> {
        validate_stat_value("weapon.baseAttack", self.base_attack)?;
        if let Some(value) = self.base_secondary_stat {
            validate_stat_value("weapon.baseSecondaryStat", value)?;
        }
        let mut ranks = [false; 5];
        for refinement in &self.refinements {
            let index = usize::from(refinement.rank).checked_sub(1);
            match index {
                Some(index) if index < ranks.len() && !ranks[index] => ranks[index] = true,
                _ => {
                    return Err(DataError::UnknownEnumValue {
                        kind: "RefinementRank",
                        value: refinement.rank.to_string(),
                    });
                }
            }
        }
        let mut previous_phase = 0;
        for ascension in &self.ascension_stats {
            if !(1..=6).contains(&ascension.phase) || ascension.phase <= previous_phase {
                return Err(DataError::InvalidTable {
                    table: "weapon.ascensionStats",
                    reason: "突破阶段必须从 1 开始严格递增且不超过 6".to_owned(),
                });
            }
            if !(1..=90).contains(&ascension.max_level) {
                return Err(DataError::InvalidTable {
                    table: "weapon.ascensionStats",
                    reason: "突破阶段最高等级必须位于 1..=90".to_owned(),
                });
            }
            for value in [ascension.attack, ascension.specialized] {
                validate_stat_value("weapon.ascensionStats", value)?;
            }
            previous_phase = ascension.phase;
        }
        Ok(())
    }
}

fn validate_stat_value(table: &'static str, value: f64) -> Result<(), DataError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(DataError::InvalidTable {
            table,
            reason: "数值必须是非负有限数".to_owned(),
        })
    }
}

/// One weapon refinement passive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementPassive {
    /// Refinement rank from one to five.
    pub rank: u8,
    /// Simplified Chinese effect description.
    pub description: String,
    /// Formatted parameter values of this rank.
    pub values: Vec<String>,
}

impl RefinementPassive {
    /// Creates one refinement passive.
    #[must_use]
    pub fn new(rank: u8, description: impl Into<String>, values: Vec<String>) -> Self {
        Self {
            rank,
            description: description.into(),
            values,
        }
    }
}

/// One weapon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    /// Stable in-game weapon ID.
    pub id: InternalId,
    /// GOOD weapon key.
    pub key: WeaponKey,
    /// Simplified Chinese name.
    pub name: String,
    /// Simplified Chinese profile description.
    pub description: String,
    /// Weapon class.
    pub weapon_type: WeaponType,
    /// Weapon rarity.
    pub rarity: Rarity,
    /// Level-one base attack.
    pub base_attack: f64,
    /// Secondary stat; absent when the weapon has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_stat: Option<StatKey>,
    /// Numeric level-one secondary-stat value; absent when unrecorded or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_secondary_stat: Option<f64>,
    /// Formatted secondary stat value such as `9.6%`; absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_stat_text: Option<String>,
    /// Named attack growth curve such as `GROW_CURVE_ATTACK_301`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_curve: Option<String>,
    /// Named secondary-stat growth curve such as `GROW_CURVE_CRITICAL_301`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_curve: Option<String>,
    /// Simplified Chinese passive name.
    pub passive_name: String,
    /// Refinement passives from one to five.
    pub refinements: Vec<RefinementPassive>,
    /// Ascension material costs.
    pub ascension_costs: Vec<AscensionCost>,
    /// Ascension attack and secondary-stat bonuses in phase order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ascension_stats: Vec<WeaponAscension>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
    /// Ascension icon.
    #[serde(flatten)]
    pub ascension_icon: AscensionIcon,
}

/// One artifact piece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPiece {
    /// Simplified Chinese piece name.
    pub name: String,
    /// Simplified Chinese piece description.
    pub description: String,
}

impl ArtifactPiece {
    /// Creates one artifact piece.
    #[must_use]
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
        }
    }
}

/// The five obtainable artifact pieces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPieces {
    /// Flower of Life.
    pub flower: ArtifactPiece,
    /// Plume of Death.
    pub plume: ArtifactPiece,
    /// Sands of Eon.
    pub sands: ArtifactPiece,
    /// Goblet of Eonothem.
    pub goblet: ArtifactPiece,
    /// Circlet of Logos.
    pub circlet: ArtifactPiece,
}

impl ArtifactPieces {
    /// Every artifact slot in GOOD order.
    pub const SLOTS: [SlotKey; 5] = [
        SlotKey::Flower,
        SlotKey::Plume,
        SlotKey::Sands,
        SlotKey::Goblet,
        SlotKey::Circlet,
    ];
}

/// One artifact set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSet {
    /// Stable in-game set ID.
    pub id: InternalId,
    /// GOOD set key.
    pub key: ArtifactSetKey,
    /// Simplified Chinese name.
    pub name: String,
    /// Rarities the set can drop at.
    pub rarities: Vec<Rarity>,
    /// One-piece effect, when the set has one.
    pub one_piece_effect: Option<String>,
    /// Two-piece effect.
    pub two_piece_effect: Option<String>,
    /// Four-piece effect.
    pub four_piece_effect: Option<String>,
    /// Slots the set can drop in.
    pub slots: Vec<SlotKey>,
    /// Obtainable pieces.
    pub pieces: ArtifactPieces,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
    /// One icon per artifact slot.
    #[serde(flatten)]
    pub slot_icons: ArtifactSlotIcons,
}

/// One material.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    /// Stable in-game material ID.
    pub id: InternalId,
    /// GOOD material key.
    pub key: MaterialKey,
    /// Simplified Chinese name.
    pub name: String,
    /// Material rarity.
    pub rarity: Rarity,
    /// Material category.
    pub category: MaterialCategory,
    /// Simplified Chinese category label.
    pub category_text: String,
    /// Simplified Chinese description.
    pub description: String,
    /// Player-facing sources.
    pub sources: Vec<String>,
    /// Domain that drops the material, when one does.
    pub drop_domain: Option<ItemRef>,
    /// Weekdays the material can be farmed.
    pub days_of_week: Vec<String>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// Lightweight reference to one non-character item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    /// Stable in-game item ID.
    pub id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
}

impl ItemRef {
    /// Creates one item reference.
    #[must_use]
    pub fn new(id: InternalId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

/// One item stack with a whole-number quantity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    /// Referenced item.
    pub item: ItemRef,
    /// Stack quantity.
    pub quantity: u32,
}

impl ItemStack {
    /// Creates one item stack.
    #[must_use]
    pub fn new(item: ItemRef, quantity: u32) -> Self {
        Self { item, quantity }
    }
}

/// One reward preview entry, including optional fractional drop weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RewardPreview {
    /// Referenced item.
    pub item: ItemRef,
    /// Reward rarity, when the upstream entry records one.
    pub rarity: Option<Rarity>,
    /// Amount or drop weight, when the upstream entry records one.
    pub amount: Option<f64>,
}

impl RewardPreview {
    /// Creates one reward preview entry.
    #[must_use]
    pub fn new(item: ItemRef, rarity: Option<Rarity>, amount: Option<f64>) -> Self {
        Self {
            item,
            rarity,
            amount,
        }
    }
}

/// One enemy spawn inside a domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonsterSpawn {
    /// Monster internal ID.
    pub id: InternalId,
    /// Simplified Chinese monster name.
    pub name: String,
}

impl MonsterSpawn {
    /// Creates one monster spawn.
    #[must_use]
    pub fn new(id: InternalId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

/// One domain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    /// Stable in-game domain ID.
    pub id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
    /// Reward family.
    pub domain_type: DomainType,
    /// Simplified Chinese region name.
    pub region: String,
    /// Simplified Chinese entrance name.
    pub entrance: String,
    /// Simplified Chinese description.
    pub description: String,
    /// Recommended party level.
    pub recommended_level: u32,
    /// Recommended elements.
    pub recommended_elements: Vec<Element>,
    /// Adventure rank required to unlock the domain.
    pub unlock_rank: u32,
    /// Weekdays the reward rotates through.
    pub days_of_week: Vec<String>,
    /// Special ley line disorder descriptions.
    pub disorder: Vec<String>,
    /// Reward preview entries.
    pub rewards: Vec<RewardPreview>,
    /// Enemy spawns.
    pub monsters: Vec<MonsterSpawn>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// One enemy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Enemy {
    /// Stable in-game enemy ID.
    pub id: InternalId,
    /// Upstream monster ID, often equal to [`Self::id`].
    pub monster_id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
    /// Alternate in-game names.
    pub special_names: Vec<String>,
    /// Combat class.
    pub enemy_type: EnemyType,
    /// Upstream monster family.
    pub monster_type: MonsterType,
    /// Simplified Chinese category label.
    pub category: String,
    /// Simplified Chinese description.
    pub description: String,
    /// Simplified Chinese investigation notes.
    pub investigation: String,
    /// Reward preview entries.
    pub rewards: Vec<RewardPreview>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// Stage definition of one achievement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementStage {
    /// First stage ID.
    pub first_id: u32,
    /// Stage number.
    pub number: u32,
    /// Target progress of the stage.
    pub target: u32,
}

impl AchievementStage {
    /// Creates one achievement stage.
    #[must_use]
    pub const fn new(first_id: u32, number: u32, target: u32) -> Self {
        Self {
            first_id,
            number,
            target,
        }
    }
}

/// One achievement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// Stable in-game achievement ID.
    pub id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
    /// Simplified Chinese title.
    pub title: String,
    /// Simplified Chinese description.
    pub description: String,
    /// Owning achievement group internal ID.
    pub group: InternalId,
    /// Game version the achievement was added in.
    pub version: String,
    /// Primogem reward.
    pub reward: u32,
    /// Whether the achievement is hidden until unlocked.
    pub hidden: bool,
    /// Whether the achievement is a daily commission achievement.
    pub commission: bool,
    /// Stage definition.
    pub stage: AchievementStage,
    /// Every stage ID owned by this achievement.
    pub stage_ids: Vec<u32>,
    /// Deterministic sort order.
    pub sort_order: u32,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// One achievement group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementGroup {
    /// Stable in-game group ID.
    pub id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
    /// Deterministic sort order.
    pub sort_order: u32,
    /// Group completion reward.
    pub reward: Option<ItemRef>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// One food quality variant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoodVariant {
    /// Simplified Chinese effect text.
    pub effect: String,
    /// Simplified Chinese description.
    pub description: String,
}

impl FoodVariant {
    /// Creates one food quality variant.
    #[must_use]
    pub fn new(effect: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            effect: effect.into(),
            description: description.into(),
        }
    }
}

/// The three quality variants of a standard dish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoodVariants {
    /// Suspicious variant.
    pub suspicious: FoodVariant,
    /// Standard variant.
    pub normal: FoodVariant,
    /// Delicious variant.
    pub delicious: FoodVariant,
}

impl FoodVariants {
    /// Creates the three quality variants.
    #[must_use]
    pub const fn new(suspicious: FoodVariant, normal: FoodVariant, delicious: FoodVariant) -> Self {
        Self {
            suspicious,
            normal,
            delicious,
        }
    }
}

/// One food or specialty dish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Food {
    /// Stable in-game food ID.
    pub id: InternalId,
    /// Simplified Chinese name.
    pub name: String,
    /// Food rarity.
    pub rarity: Rarity,
    /// Food category.
    pub food_type: FoodType,
    /// Player-facing effect family.
    pub filter: FoodFilter,
    /// Simplified Chinese effect family label.
    pub filter_text: String,
    /// Simplified Chinese effect text.
    pub effect: String,
    /// Simplified Chinese description.
    pub description: String,
    /// The three quality variants of a standard dish.
    pub variants: Option<FoodVariants>,
    /// Base dish of a specialty dish.
    pub base_dish: Option<ItemRef>,
    /// Character who owns a specialty dish.
    pub character: Option<ItemRef>,
    /// Ingredients.
    pub ingredients: Vec<ItemStack>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// One crafting recipe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Craft {
    /// Stable in-game recipe ID.
    pub id: InternalId,
    /// Simplified Chinese result name.
    pub name: String,
    /// Simplified Chinese category label.
    pub filter: String,
    /// Deterministic sort order.
    pub sort_order: u32,
    /// Adventure rank required to unlock the recipe.
    pub unlock_rank: u32,
    /// Produced quantity.
    pub result_count: u32,
    /// Mora cost.
    pub mora_cost: u32,
    /// Primary recipe.
    pub recipe: Vec<ItemStack>,
    /// Alternative ingredient sets.
    pub alternative_recipes: Vec<Vec<ItemStack>>,
    /// Base icon.
    #[serde(flatten)]
    pub icon: Icon,
}

/// Strong typed body of the game resource pack.
///
/// The container envelope ([`crate::container::GamePack`]) supplies `format`,
/// `version`, and provenance metadata; this catalog is the typed payload.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityCatalog {
    /// Playable characters.
    pub characters: Vec<Character>,
    /// Weapons.
    pub weapons: Vec<Weapon>,
    /// Artifact sets.
    pub artifact_sets: Vec<ArtifactSet>,
    /// Materials.
    pub materials: Vec<Material>,
    /// Domains.
    pub domains: Vec<Domain>,
    /// Enemies.
    pub enemies: Vec<Enemy>,
    /// Achievements.
    pub achievements: Vec<Achievement>,
    /// Achievement groups.
    pub achievement_groups: Vec<AchievementGroup>,
    /// Foods.
    pub foods: Vec<Food>,
    /// Crafting recipes.
    pub crafts: Vec<Craft>,
    /// Optional growth curves, experience tables, artifact tiers, and wishes.
    ///
    /// The field is named `growthTable` on the wire so it does not collide with
    /// the older, narrower `growth` member of existing encyclopedia packs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growth_table: Option<crate::growth::GrowthTable>,
}

impl EntityCatalog {
    /// Validates every entity that has structural invariants.
    pub fn validate(&self) -> Result<(), DataError> {
        for character in &self.characters {
            character.validate()?;
        }
        for weapon in &self.weapons {
            weapon.validate()?;
        }
        if let Some(growth) = &self.growth_table {
            growth.validate()?;
        }
        Ok(())
    }

    /// Requires the ability and gacha icon names consumed by client icon
    /// resolution to be present on every character.
    pub fn validate_ability_icons(&self) -> Result<(), DataError> {
        for character in &self.characters {
            let key = character.key.as_str();
            if character.gacha_icon_name.trim().is_empty() {
                return Err(DataError::MissingField {
                    field: format!("character.{key}.gachaIconName"),
                });
            }
            for depot in character.skill_depots() {
                for (slot, skill) in [
                    ("normalAttack", &depot.normal_attack),
                    ("elementalSkill", &depot.elemental_skill),
                    ("elementalBurst", &depot.elemental_burst),
                ] {
                    if skill.icon_name.trim().is_empty() {
                        return Err(DataError::MissingField {
                            field: format!("character.{key}.skillDepots.{slot}.iconName"),
                        });
                    }
                }
                for (index, passive) in depot.passives.iter().enumerate() {
                    if passive.icon_name.trim().is_empty() {
                        return Err(DataError::MissingField {
                            field: format!(
                                "character.{key}.skillDepots.passives[{index}].iconName"
                            ),
                        });
                    }
                }
                for constellation in &depot.constellations {
                    if constellation.icon_name.trim().is_empty() {
                        return Err(DataError::MissingField {
                            field: format!(
                                "character.{key}.skillDepots.constellations[{}].iconName",
                                constellation.level
                            ),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Requires the commission metadata consumed by the achievements filter to
    /// be authored instead of silently defaulting every achievement to `false`.
    pub fn validate_achievement_commissions(&self) -> Result<(), DataError> {
        if !self.achievements.is_empty() && !self.achievements.iter().any(|item| item.commission) {
            return Err(DataError::MissingField {
                field: "achievements[].commission".to_owned(),
            });
        }
        Ok(())
    }

    /// Projects this catalog into the plain records consumed by the index builder.
    pub fn to_index_source(&self) -> Result<IndexSource, DataError> {
        self.validate()?;
        let mut source = IndexSource::default();

        for character in &self.characters {
            let mut record =
                CharacterRecord::new(character.key.clone(), character.id, character.name.clone())
                    .with_aliases(character.good_key_aliases());
            record.skill_names = character.skill_names();
            record.constellation_names = character.constellation_names();
            source.characters.push(record);

            push_character_costs(
                &mut source,
                character.id,
                MaterialUsage::CharacterAscension,
                &character.ascension_costs,
            );
            for depot in character.skill_depots() {
                push_talent_costs(&mut source, character.id, &depot.talent_costs);
            }
        }

        for weapon in &self.weapons {
            source.weapons.push(KeyedRecord::new(
                weapon.key.clone(),
                weapon.id,
                weapon.name.clone(),
            ));
            for cost in &weapon.ascension_costs {
                for material in &cost.materials {
                    source.material_usages.push(MaterialUsageRecord::new(
                        material.material.clone(),
                        MaterialConsumer::new(
                            EntityRef::new(EntityKind::Weapon, weapon.id),
                            MaterialUsage::WeaponAscension,
                        ),
                    ));
                }
            }
        }

        for artifact_set in &self.artifact_sets {
            source.artifact_sets.push(KeyedRecord::new(
                artifact_set.key.clone(),
                artifact_set.id,
                artifact_set.name.clone(),
            ));
        }

        for material in &self.materials {
            source.materials.push(KeyedRecord::new(
                material.key.clone(),
                material.id,
                material.name.clone(),
            ));
        }

        for achievement in &self.achievements {
            source.achievements.push(AchievementRecord::new(
                achievement.id,
                achievement.name.clone(),
                achievement.stage_ids.clone(),
            ));
        }

        for domain in &self.domains {
            push_search_term(&mut source, EntityKind::Domain, domain.id, &domain.name);
        }
        for enemy in &self.enemies {
            push_search_term(&mut source, EntityKind::Enemy, enemy.id, &enemy.name);
        }
        for group in &self.achievement_groups {
            push_search_term(
                &mut source,
                EntityKind::AchievementGroup,
                group.id,
                &group.name,
            );
        }
        for food in &self.foods {
            push_search_term(&mut source, EntityKind::Food, food.id, &food.name);
        }
        for craft in &self.crafts {
            push_search_term(&mut source, EntityKind::Craft, craft.id, &craft.name);
        }

        Ok(source)
    }

    /// Builds the runtime index over this catalog.
    pub fn build_index(&self) -> Result<crate::index::GameDataIndex, DataError> {
        crate::index::GameDataIndex::build(&self.to_index_source()?)
    }
}

impl TryFrom<&EntityCatalog> for IndexSource {
    type Error = DataError;

    fn try_from(catalog: &EntityCatalog) -> Result<Self, Self::Error> {
        catalog.to_index_source()
    }
}

fn push_character_costs(
    source: &mut IndexSource,
    id: InternalId,
    usage: MaterialUsage,
    steps: &[AscensionCost],
) {
    for step in steps {
        for material in &step.materials {
            source.material_usages.push(MaterialUsageRecord::new(
                material.material.clone(),
                MaterialConsumer::new(EntityRef::new(EntityKind::Character, id), usage),
            ));
        }
    }
}

fn push_talent_costs(source: &mut IndexSource, id: InternalId, steps: &[TalentCost]) {
    for step in steps {
        for material in &step.materials {
            source.material_usages.push(MaterialUsageRecord::new(
                material.material.clone(),
                MaterialConsumer::new(
                    EntityRef::new(EntityKind::Character, id),
                    MaterialUsage::CharacterTalent,
                ),
            ));
        }
    }
}

fn push_search_term(source: &mut IndexSource, kind: EntityKind, id: InternalId, text: &str) {
    source
        .search_terms
        .push(SearchTermRecord::new(EntityRef::new(kind, id), text));
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "entity fixtures and assertions fail fast with their context"
)]
mod tests;
