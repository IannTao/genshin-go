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
}

/// The complete exception table. Keep this list deliberately tiny.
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
];

/// Derives one GOOD v3 `PascalCase` key from an English name.
///
/// Every non-ASCII-alphanumeric character is removed and starts a new word, so
/// `"Crimson Witch of Flames"` becomes `"CrimsonWitchOfFlames"`. The function
/// returns an empty string when the input has no ASCII letter or digit; callers
/// must treat that as a missing upstream name instead of inventing a key.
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
        });
    }
    keys.insert(key, (id, source.to_owned()));
    Ok(())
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
        assert_eq!(derive_key("  "), "");
    }

    #[test]
    fn traveler_names_share_the_official_key() {
        assert_eq!(character_key("Aether"), "Traveler");
        assert_eq!(character_key("Lumine"), "Traveler");
        assert_eq!(character_key("Hu Tao"), "HuTao");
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
        assert!(message.contains('1'), "{message}");
        assert!(message.contains('2'), "{message}");
    }
}
