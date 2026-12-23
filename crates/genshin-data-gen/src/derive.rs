//! GOOD v3 key derivation and the fail-closed collision gate.
//!
//! The default rule mirrors GOOD v3: keep ASCII letters and digits, drop every
//! other character, and upper-case the first letter of the key and of every
//! word. Only the two Traveler names deviate, because both share the official
//! `Traveler` key while their internal IDs stay distinct.

use std::collections::BTreeMap;

use crate::error::GenError;

/// One explicit deviation from the pure GOOD v3 derivation rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyException {
    /// A character English name that maps to a fixed official key.
    Character {
        /// Upstream English name.
        name: &'static str,
        /// Official GOOD key.
        key: &'static str,
    },
    /// A material internal ID that maps to a fixed official key.
    Material {
        /// Upstream item ID.
        id: u32,
        /// Official GOOD key.
        key: &'static str,
    },
    /// A weapon internal ID that maps to a fixed official key.
    Weapon {
        /// Upstream weapon ID.
        id: u32,
        /// Official GOOD key.
        key: &'static str,
    },
}

/// The complete exception table: official shared keys plus reviewed same-name
/// variant families that `genshin-db` distinguishes through `dupealias`.
///
/// The material block covers upstream families whose entries share one display
/// name but are distinct items. `genshin-db` publishes a `dupealias` such as
/// `"Key Sigil 3"` for most of these rows; the keys below are that alias run
/// through [`derive_key`]. A newly introduced duplicate that has no `dupealias`
/// (such as the 7.3 `Festive Cheer` row) keeps the already shipped key on the
/// older ID and registers an ID-suffixed fixed key for the new ID, matching
/// [`material_variant_key`]. Without these entries the fail-closed gate would
/// reject the family, and inventing a suffix from rarity or region would
/// silently change whenever upstream reorders the variants.
const EXCEPTIONS: &[KeyException] = &[
    KeyException::Character {
        name: "Aether",
        key: "Traveler",
    },
    KeyException::Character {
        name: "Lumine",
        key: "Traveler",
    },
    KeyException::Material {
        id: 202,
        key: "Mora",
    },
    // 7.3 adds second/third same-name variants after older IDs already shipped
    // with the unsuffixed key. Keep every existing key stable and give only
    // the newly added IDs traceable ID-suffixed fixed keys instead of re-keying
    // the existing entries through the duplicate-base allowlist.
    // "Festive Cheer": ID 402 already keys as `FestiveCheer`; ID 408 is new.
    KeyException::Material {
        id: 408,
        key: "FestiveCheer408",
    },
    // "Happy Days": ID 318203 already keys as `HappyDays`; ID 318221 is new.
    KeyException::Material {
        id: 318_221,
        key: "HappyDays318221",
    },
    // "Linnea": ID 4130 already keys as `Linnea`; the three TCG card faces
    // (platinum, normal, golden) are new.
    KeyException::Material {
        id: 326_148,
        key: "Linnea326148",
    },
    KeyException::Material {
        id: 330_148,
        key: "Linnea330148",
    },
    KeyException::Material {
        id: 334_148,
        key: "Linnea334148",
    },
    // "Ready and Relaxed": ID 318205 already keys as `ReadyAndRelaxed`;
    // ID 318224 is new.
    KeyException::Material {
        id: 318_224,
        key: "ReadyAndRelaxed318224",
    },
    // Enkanomiya Key Sigils: five consumables all named "Key Sigil".
    KeyException::Material {
        id: 100_934,
        key: "KeySigil0",
    },
    KeyException::Material {
        id: 100_935,
        key: "KeySigil1",
    },
    KeyException::Material {
        id: 100_936,
        key: "KeySigil2",
    },
    KeyException::Material {
        id: 100_937,
        key: "KeySigil3",
    },
    KeyException::Material {
        id: 100_938,
        key: "KeySigil4",
    },
    // Birthday "Cake for Traveler" variants 0-6.
    KeyException::Material {
        id: 118_002,
        key: "CakeForTraveler0",
    },
    KeyException::Material {
        id: 118_004,
        key: "CakeForTraveler1",
    },
    KeyException::Material {
        id: 118_006,
        key: "CakeForTraveler2",
    },
    KeyException::Material {
        id: 118_008,
        key: "CakeForTraveler3",
    },
    KeyException::Material {
        id: 118_010,
        key: "CakeForTraveler4",
    },
    KeyException::Material {
        id: 118_012,
        key: "CakeForTraveler5",
    },
    KeyException::Material {
        id: 118_014,
        key: "CakeForTraveler6",
    },
    // Moon-seal variants that share one display name per moon.
    KeyException::Material {
        id: 121_283,
        key: "EvermoonSeal0",
    },
    KeyException::Material {
        id: 121_284,
        key: "EvermoonSeal1",
    },
    KeyException::Material {
        id: 121_285,
        key: "EvermoonSeal2",
    },
    KeyException::Material {
        id: 121_450,
        key: "IrismoonSeal0",
    },
    KeyException::Material {
        id: 121_451,
        key: "IrismoonSeal1",
    },
    KeyException::Material {
        id: 121_452,
        key: "IrismoonSeal2",
    },
    KeyException::Material {
        id: 121_603,
        key: "FrostMoonSeal0",
    },
    KeyException::Material {
        id: 121_604,
        key: "FrostMoonSeal1",
    },
    // Story weapons that share one English name; genshin-db publishes distinct
    // `dupealias` values (`Prized Isshin Blade 0/1/2`).
    KeyException::Weapon {
        id: 11_419,
        key: "PrizedIsshinBlade0",
    },
    KeyException::Weapon {
        id: 11_420,
        key: "PrizedIsshinBlade1",
    },
    KeyException::Weapon {
        id: 11_421,
        key: "PrizedIsshinBlade2",
    },
];

/// Derives one GOOD v3 `PascalCase` key from an English name.
///
/// Every non-ASCII-alphanumeric character is removed and starts a new word, so
/// `"Crimson Witch of Flames"` becomes `"CrimsonWitchOfFlames"`. The function
/// returns an empty string when the input has no ASCII letter or digit; callers
/// must treat that as a missing upstream name instead of inventing a key.
///
/// GOOD keys must start with an ASCII uppercase letter, so names that start
/// with a digit (`1000 Years of Loneliness`) receive the fixed `Item` prefix
/// and become `Item1000YearsOfLoneliness`.
#[must_use]
pub(crate) fn derive_key(name: &str) -> String {
    let mut key = String::with_capacity(name.len());
    let mut capitalize = true;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            if capitalize {
                key.push(character.to_ascii_uppercase());
                capitalize = false;
            } else {
                key.push(character);
            }
        } else if character.is_whitespace() {
            // Punctuation is removed without starting a new word: GOOD maps
            // `Hero's Wit` to `HerosWit`, not `HeroSWit`.
            capitalize = true;
        }
    }
    if key
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_digit())
    {
        key.insert_str(0, "Item");
    }
    key
}

/// Derives a character GOOD key, applying the Traveler exception.
#[must_use]
pub(crate) fn character_key(english_name: &str) -> String {
    for exception in EXCEPTIONS {
        if let KeyException::Character { name, key } = exception
            && *name == english_name
        {
            return (*key).to_owned();
        }
    }
    derive_key(english_name)
}

/// Derives a material GOOD key, applying the small ID exception table.
#[must_use]
pub(crate) fn material_key(id: u32, english_name: &str) -> String {
    for exception in EXCEPTIONS {
        if let KeyException::Material { id: expected, key } = exception
            && *expected == id
        {
            return (*key).to_owned();
        }
    }
    derive_key(english_name)
}

/// Derives a weapon GOOD key, applying the story-variant exception table.
#[must_use]
pub(crate) fn weapon_key(id: u32, english_name: &str) -> String {
    for exception in EXCEPTIONS {
        if let KeyException::Weapon { id: expected, key } = exception
            && *expected == id
        {
            return (*key).to_owned();
        }
    }
    derive_key(english_name)
}

/// Appends one internal ID to a material base key that several records share.
///
/// This is the registered disambiguation rule for materials whose upstream
/// names are identical and which `genshin-db` does not distinguish through a
/// `dupealias` (for example dozens of TCG cards share the name of the character
/// they depict). The ID keeps the key stable across translated-name changes
/// and stays traceable to `materials.json`. Character, weapon, and artifact-set
/// keys never take this suffix, so their collision gate remains fail-closed.
#[must_use]
pub(crate) fn material_variant_key(base: &str, id: u32) -> String {
    format!("{base}{id}")
}

/// Inserts one key into a domain map and fails closed on a duplicate.
pub(crate) fn register_key(
    domain: &'static str,
    keys: &mut BTreeMap<String, (u32, String)>,
    key: String,
    id: u32,
    source: &str,
) -> Result<(), GenError> {
    if let Some((first_id, first_source)) = keys.get(&key) {
        return Err(GenError::GoodKeyCollision {
            domain,
            key,
            first_source: first_source.clone(),
            first_id: *first_id,
            second_source: source.to_owned(),
            second_id: id,
            suggestion: collision_suggestion(domain),
        });
    }
    keys.insert(key, (id, source.to_owned()));
    Ok(())
}

pub(crate) fn collision_suggestion(domain: &str) -> String {
    if domain == "materials" {
        "确认两个条目是否真的同名：给新版变体在 `derive.rs` 例外表登记固定键，或修复上游英文名；不得覆盖已有条目".to_owned()
    } else {
        "修正上游英文名，或在 `derive.rs` 例外表登记固定键；不得覆盖已有条目".to_owned()
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture assertions fail fast with their context"
)]
mod tests {
    use super::*;

    #[test]
    fn derives_pascal_case_from_english_names() {
        assert_eq!(derive_key("Hu Tao"), "HuTao");
        assert_eq!(derive_key("Staff of Homa"), "StaffOfHoma");
        assert_eq!(
            derive_key("Crimson Witch of Flames"),
            "CrimsonWitchOfFlames"
        );
        assert_eq!(derive_key("Kamisato Ayaka"), "KamisatoAyaka");
        assert_eq!(derive_key("Hero's Wit"), "HerosWit");
        assert_eq!(
            derive_key("1000 Years of Loneliness"),
            "Item1000YearsOfLoneliness"
        );
        assert_eq!(derive_key("  "), "");
    }

    #[test]
    fn traveler_names_share_the_official_key() {
        assert_eq!(character_key("Aether"), "Traveler");
        assert_eq!(character_key("Lumine"), "Traveler");
        assert_eq!(character_key("Hu Tao"), "HuTao");
    }

    #[test]
    fn festive_cheer_keeps_the_existing_key_and_fixes_the_new_variant() {
        assert_eq!(material_key(402, "Festive Cheer"), "FestiveCheer");
        assert_eq!(material_key(408, "Festive Cheer"), "FestiveCheer408");
    }

    #[test]
    fn late_same_name_variants_keep_existing_keys_and_fix_only_new_ids() {
        assert_eq!(material_key(318_203, "Happy Days"), "HappyDays");
        assert_eq!(material_key(318_221, "Happy Days"), "HappyDays318221");
        assert_eq!(material_key(4130, "Linnea"), "Linnea");
        assert_eq!(material_key(326_148, "Linnea"), "Linnea326148");
        assert_eq!(material_key(330_148, "Linnea"), "Linnea330148");
        assert_eq!(material_key(334_148, "Linnea"), "Linnea334148");
        assert_eq!(
            material_key(318_205, "Ready and Relaxed"),
            "ReadyAndRelaxed"
        );
        assert_eq!(
            material_key(318_224, "Ready and Relaxed"),
            "ReadyAndRelaxed318224"
        );
    }

    #[test]
    fn key_sigil_variants_use_the_official_dupealiases() {
        let keys: Vec<String> = (100_934..=100_938)
            .map(|id| material_key(id, "Key Sigil"))
            .collect();
        assert_eq!(
            keys,
            [
                "KeySigil0",
                "KeySigil1",
                "KeySigil2",
                "KeySigil3",
                "KeySigil4"
            ]
        );
    }

    #[test]
    fn shared_material_names_get_a_traceable_id_suffix() {
        assert_eq!(material_variant_key("KeySigil", 1), "KeySigil1");
        assert_eq!(material_variant_key("HuTao", 326_037), "HuTao326037");
    }

    #[test]
    fn duplicate_keys_name_both_records() {
        let mut keys = BTreeMap::new();
        register_key("characters", &mut keys, "HuTao".to_owned(), 1, "genshin-db")
            .expect("first key registers");
        let error = register_key(
            "characters",
            &mut keys,
            "HuTao".to_owned(),
            2,
            "snap-metadata",
        )
        .expect_err("second key must fail");
        let message = error.to_string();
        assert!(message.contains("HuTao"), "{message}");
        assert!(message.contains("genshin-db"), "{message}");
        assert!(message.contains("snap-metadata"), "{message}");
        assert!(message.contains("建议"), "{message}");
        assert!(message.contains('1'), "{message}");
        assert!(message.contains('2'), "{message}");
    }
}
