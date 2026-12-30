//! GOOD v3 keys, closed enums, and internal integer IDs.
//!
//! GOOD keys are the portable aliases used by exports and capture mapping
//! tables; the in-game integer ID is the stable primary key of each entity.
//! [`InternalId`] therefore travels through the index and the strong entity
//! models, while the key types below only validate and carry the alias.
//!
//! [`CharacterKey`], [`WeaponKey`], [`ArtifactSetKey`], and [`MaterialKey`] are
//! intentionally open unions: GOOD adds members with new game versions, so they
//! validate the key shape and never fall back to an empty string. Resolving an
//! alias against the loaded catalog is a separate, fallible step exposed by
//! [`crate::index::GameDataIndex`], which reports unknown aliases with
//! [`DataError::UnknownEnumValue`]. [`SlotKey`] and [`StatKey`] are closed
//! enums and reject unknown members at parse time.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::DataError;

/// Stable in-game integer ID used as the primary key of one entity.
///
/// IDs are only unique inside their category (character, weapon, artifact set,
/// or material), so callers pair them with the owning category when an entity
/// reference leaves a typed index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InternalId(u32);

impl InternalId {
    /// Wraps one in-game integer ID.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the underlying integer ID.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl From<u32> for InternalId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<InternalId> for u32 {
    fn from(value: InternalId) -> Self {
        value.0
    }
}

impl fmt::Display for InternalId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Returns whether `raw` has the `PascalCase` ASCII shape of a GOOD key.
fn is_good_key(raw: &str) -> bool {
    let mut characters = raw.chars();
    match characters.next() {
        Some(first) if first.is_ascii_uppercase() => {}
        _ => return false,
    }
    characters.all(|character| character.is_ascii_alphanumeric())
}

/// Declares one open GOOD key newtype.
macro_rules! open_good_key {
    (
        $(#[$type_doc:meta])*
        $name:ident, $kind:literal
    ) => {
        $(#[$type_doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Parses one GOOD key, rejecting empty or malformed values.
            pub fn from_key(raw: &str) -> Result<Self, DataError> {
                if is_good_key(raw) {
                    Ok(Self(raw.to_owned()))
                } else {
                    Err(DataError::UnknownEnumValue {
                        kind: $kind,
                        value: raw.to_owned(),
                    })
                }
            }

            /// Returns the GOOD key text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consumes the key and returns its text.
            #[must_use]
            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = DataError;

            fn from_str(raw: &str) -> Result<Self, Self::Err> {
                Self::from_key(raw)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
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

open_good_key!(
    /// GOOD v3 character key such as `HuTao` or `TravelerAnemo`.
    CharacterKey,
    "CharacterKey"
);

open_good_key!(
    /// GOOD v3 weapon key such as `StaffOfHoma`.
    WeaponKey,
    "WeaponKey"
);

open_good_key!(
    /// GOOD v3 artifact set key such as `CrimsonWitchOfFlames`.
    ArtifactSetKey,
    "ArtifactSetKey"
);

open_good_key!(
    /// GOOD v3 material key such as `SilkFlower`.
    MaterialKey,
    "MaterialKey"
);

/// Declares one closed GOOD enum keyed by its wire text.
macro_rules! closed_good_enum {
    (
        $(#[$type_doc:meta])*
        $name:ident, $kind:literal, {
            $(
                $(#[$variant_doc:meta])*
                $variant:ident => $key:literal
            ),+ $(,)?
        }
    ) => {
        $(#[$type_doc])*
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

            /// Returns the GOOD key text of this variant.
            #[must_use]
            pub const fn as_key(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)+
                }
            }

            /// Parses one GOOD key and rejects unknown values.
            pub fn from_key(raw: &str) -> Result<Self, DataError> {
                match raw {
                    $($key => Ok(Self::$variant),)+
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

closed_good_enum!(
    /// GOOD v3 artifact equipment slot.
    SlotKey,
    "SlotKey",
    {
        /// Flower of Life.
        Flower => "flower",
        /// Plume of Death.
        Plume => "plume",
        /// Sands of Eon.
        Sands => "sands",
        /// Goblet of Eonothem.
        Goblet => "goblet",
        /// Circlet of Logos.
        Circlet => "circlet",
    }
);

impl SlotKey {
    /// Returns the official Simplified Chinese artifact slot label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Flower => "生之花",
            Self::Plume => "死之羽",
            Self::Sands => "时之沙",
            Self::Goblet => "空之杯",
            Self::Circlet => "理之冠",
        }
    }
}

closed_good_enum!(
    /// GOOD v3 character and artifact stat key.
    StatKey,
    "StatKey",
    {
        /// Flat HP.
        Hp => "hp",
        /// HP percentage.
        HpPercent => "hp_",
        /// Flat ATK.
        Atk => "atk",
        /// ATK percentage.
        AtkPercent => "atk_",
        /// Flat DEF.
        Def => "def",
        /// DEF percentage.
        DefPercent => "def_",
        /// Elemental mastery.
        ElementalMastery => "eleMas",
        /// Energy recharge.
        EnergyRecharge => "enerRech_",
        /// Critical hit rate.
        CritRate => "critRate_",
        /// Critical hit damage.
        CritDamage => "critDMG_",
        /// Healing bonus.
        HealingBonus => "heal_",
        /// Physical damage bonus.
        PhysicalDamageBonus => "physical_dmg_",
        /// Anemo damage bonus.
        AnemoDamageBonus => "anemo_dmg_",
        /// Geo damage bonus.
        GeoDamageBonus => "geo_dmg_",
        /// Electro damage bonus.
        ElectroDamageBonus => "electro_dmg_",
        /// Hydro damage bonus.
        HydroDamageBonus => "hydro_dmg_",
        /// Pyro damage bonus.
        PyroDamageBonus => "pyro_dmg_",
        /// Cryo damage bonus.
        CryoDamageBonus => "cryo_dmg_",
        /// Dendro damage bonus.
        DendroDamageBonus => "dendro_dmg_",
    }
);

impl StatKey {
    /// Returns the authoritative Simplified Chinese artifact stat label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hp => "生命值",
            Self::HpPercent => "生命值百分比",
            Self::Atk => "攻击力",
            Self::AtkPercent => "攻击力百分比",
            Self::Def => "防御力",
            Self::DefPercent => "防御力百分比",
            Self::ElementalMastery => "元素精通",
            Self::EnergyRecharge => "元素充能效率",
            Self::CritRate => "暴击率",
            Self::CritDamage => "暴击伤害",
            Self::HealingBonus => "治疗加成",
            Self::PhysicalDamageBonus => "物理伤害加成",
            Self::AnemoDamageBonus => "风元素伤害加成",
            Self::GeoDamageBonus => "岩元素伤害加成",
            Self::ElectroDamageBonus => "雷元素伤害加成",
            Self::HydroDamageBonus => "水元素伤害加成",
            Self::PyroDamageBonus => "火元素伤害加成",
            Self::CryoDamageBonus => "冰元素伤害加成",
            Self::DendroDamageBonus => "草元素伤害加成",
        }
    }

    /// Returns the compact stat label used by character overview rows.
    #[must_use]
    pub const fn summary_label(self) -> &'static str {
        match self {
            Self::HpPercent => Self::Hp.label(),
            Self::AtkPercent => Self::Atk.label(),
            Self::DefPercent => Self::Def.label(),
            _ => self.label(),
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "key fixtures and assertions fail fast with their context"
)]
mod tests {
    use super::*;

    #[test]
    fn open_key_types_round_trip_through_serde() {
        let character = CharacterKey::from_key("TravelerAnemo").expect("valid character key");
        let weapon = WeaponKey::from_key("StaffOfHoma").expect("valid weapon key");
        let artifact = ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("valid set key");
        let material = MaterialKey::from_key("SilkFlower").expect("valid material key");

        assert_eq!(character.as_str(), "TravelerAnemo");
        assert_eq!(weapon.as_str(), "StaffOfHoma");
        assert_eq!(artifact.as_str(), "CrimsonWitchOfFlames");
        assert_eq!(material.as_str(), "SilkFlower");

        assert_eq!(
            serde_json::to_string(&character).expect("serializes"),
            "\"TravelerAnemo\""
        );
        assert_eq!(
            serde_json::from_str::<WeaponKey>("\"StaffOfHoma\"").expect("deserializes"),
            weapon
        );
    }

    #[test]
    fn malformed_open_keys_report_the_original_value() {
        for raw in ["", "hutao", "Hu Tao", "Hu-Tao", "胡桃"] {
            match CharacterKey::from_key(raw) {
                Ok(key) => panic!("expected `{raw}` to be rejected, parsed {}", key.as_str()),
                Err(DataError::UnknownEnumValue { kind, value }) => {
                    assert_eq!(kind, "CharacterKey");
                    assert_eq!(value, raw);
                }
                Err(other) => panic!("expected UnknownEnumValue for `{raw}`, got {other}"),
            }
        }
    }

    #[test]
    fn unknown_closed_enum_members_report_kind_and_value() {
        match SlotKey::from_key("toe") {
            Ok(slot) => panic!("expected an unknown slot, parsed {slot}"),
            Err(DataError::UnknownEnumValue { kind, value }) => {
                assert_eq!(kind, "SlotKey");
                assert_eq!(value, "toe");
            }
            Err(other) => panic!("expected UnknownEnumValue, got {other}"),
        }

        match StatKey::from_key("critRate") {
            Ok(stat) => panic!("expected an unknown stat, parsed {stat}"),
            Err(DataError::UnknownEnumValue { kind, value }) => {
                assert_eq!(kind, "StatKey");
                assert_eq!(value, "critRate");
            }
            Err(other) => panic!("expected UnknownEnumValue, got {other}"),
        }
    }

    #[test]
    fn closed_enums_round_trip_every_variant() {
        for slot in SlotKey::ALL {
            let text = serde_json::to_string(slot).expect("serializes");
            let parsed: SlotKey = serde_json::from_str(&text).expect("deserializes");
            assert_eq!(&parsed, slot);
            assert_eq!(SlotKey::from_key(slot.as_key()).expect("parses"), *slot);
        }
        for stat in StatKey::ALL {
            let text = serde_json::to_string(stat).expect("serializes");
            let parsed: StatKey = serde_json::from_str(&text).expect("deserializes");
            assert_eq!(&parsed, stat);
            assert_eq!(StatKey::from_key(stat.as_key()).expect("parses"), *stat);
        }
    }

    #[test]
    fn labels_have_one_authoritative_mapping() {
        assert_eq!(SlotKey::Flower.label(), "生之花");
        assert_eq!(SlotKey::Plume.label(), "死之羽");
        assert_eq!(SlotKey::Sands.label(), "时之沙");
        assert_eq!(SlotKey::Goblet.label(), "空之杯");
        assert_eq!(SlotKey::Circlet.label(), "理之冠");
        for slot in SlotKey::ALL {
            assert_ne!(slot.label(), "");
        }
        for stat in StatKey::ALL {
            assert_ne!(stat.label(), "");
        }
        assert_eq!(StatKey::CritRate.label(), "暴击率");
        assert_eq!(StatKey::CritDamage.label(), "暴击伤害");
        assert_eq!(StatKey::HpPercent.label(), "生命值百分比");
        assert_eq!(StatKey::HpPercent.summary_label(), "生命值");
        assert_eq!(StatKey::AtkPercent.summary_label(), "攻击力");
        assert_eq!(StatKey::DefPercent.summary_label(), "防御力");
        assert_eq!(StatKey::CritRate.summary_label(), "暴击率");
    }

    #[test]
    fn internal_id_preserves_its_integer_value() {
        let id = InternalId::new(10_000_046);
        assert_eq!(id.get(), 10_000_046);
        assert_eq!(id.to_string(), "10000046");
        assert_eq!(u32::from(id), 10_000_046);
        assert_eq!(
            serde_json::from_str::<InternalId>("10000046").expect("deserializes"),
            id
        );
    }
}
