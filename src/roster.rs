//! Permanent per-UID owned character roster synchronized from built-in packet capture.

mod detail;
pub(crate) mod ui;

use crate::{
    encyclopedia::Encyclopedia, encyclopedia::EntryRef, game_proxy::GameProxyAccess,
    local_db::LocalDb, presets::auto_wear::AutoWearSession, profile::Profile,
};
use nsh_core::prelude::*;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, rc::Rc};

/// Versioned SQLite schema creating the `owned_characters` table.
pub(crate) const SCHEMA: &str = "
    CREATE TABLE owned_characters (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        session TEXT NOT NULL, revision INTEGER NOT NULL,
        source_ms INTEGER NOT NULL, received_ms INTEGER NOT NULL, characters TEXT NOT NULL
    );";

/// Adds the persisted write-source marker column on `owned_characters` and backfills history.
pub(crate) const SOURCE_SCHEMA: &str = "
    ALTER TABLE owned_characters ADD COLUMN source TEXT NOT NULL DEFAULT 'builtin-capture'
        CHECK(source IN ('builtin-capture', 'external-scanner'));
    UPDATE owned_characters SET source = 'external-scanner' WHERE session <> 'builtin-capture';";

/// One owned playable character stored for a game UID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Character {
    /// The character instance GUID reported by the game-side agent, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) guid: Option<String>,
    /// The character config ID reported by the game-side agent, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) config_id: Option<String>,
    pub(crate) key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) element: Option<String>,
    pub(crate) level: u8,
    pub(crate) ascension: u8,
    pub(crate) constellation: u8,
    pub(crate) talent: Talent,
}

/// Talent levels in GOOD order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Talent {
    pub(crate) auto: u8,
    pub(crate) skill: u8,
    pub(crate) burst: u8,
}

/// Saved owned-character snapshot for one game UID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Roster {
    pub(crate) source_ms: i64,
    pub(crate) received_ms: i64,
    pub(crate) characters: Vec<Character>,
}

/// Runtime inputs needed to render the per-UID owned-character panel.
#[derive(Clone)]
pub(crate) struct RosterContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<Encyclopedia>,
    pub(crate) open_home: Option<Rc<dyn Fn()>>,
    pub(crate) open_library: Rc<dyn Fn(EntryRef)>,
    pub(crate) game_proxy: GameProxyAccess,
    pub(crate) auto_wear: AutoWearSession,
}

/// Renders the per-UID owned-character roster panel.
pub(crate) fn section(context: RosterContext) -> View {
    ui::section(context)
}

/// Validates and saves a complete owned-character roster captured for `uid`.
///
/// Uses a monotonic write guard so replayed or older captures never overwrite
/// newer roster snapshots.
pub(crate) fn save_captured(
    db: &LocalDb,
    uid: &str,
    characters: &[Character],
    source_ms: i64,
    received_ms: i64,
) -> Result<Option<Profile>, String> {
    crate::profile::validate_uid(uid)?;
    validate_characters(characters)?;
    let json = serde_json::to_string(characters).map_err(|error| error.to_string())?;
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let changed = tx.execute(
            "INSERT INTO owned_characters
                 (uid, session, revision, source_ms, received_ms, characters, source)
             VALUES (?1, 'builtin-capture', ?2, ?3, ?4, ?5, 'builtin-capture')
             ON CONFLICT(uid) DO UPDATE SET
                 session = excluded.session,
                 revision = excluded.revision,
                 source_ms = excluded.source_ms,
                 received_ms = excluded.received_ms,
                 characters = excluded.characters,
                 source = excluded.source
             WHERE (session = excluded.session AND revision < excluded.revision AND source_ms <= excluded.source_ms)
                OR (session <> excluded.session AND source_ms < excluded.source_ms)",
            params![uid, received_ms, source_ms, received_ms, json],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        tx.ensure_active_uid(uid)?;
        tx.snapshot().map(Some)
    })
}

/// Loads the persisted owned-character roster for `uid`, if present.
pub(crate) fn load(db: &LocalDb, uid: &str) -> Result<Option<Roster>, String> {
    let row = db.read(|tx| {
        tx.query_optional(
            "SELECT source_ms, received_ms, characters FROM owned_characters WHERE uid = ?1",
            [uid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?)),
        )
    })?;
    row.map(|(source_ms, received_ms, json)| {
        let characters = serde_json::from_str(&json).map_err(|_| "本机角色记录无效".to_owned())?;
        Ok(Roster {
            source_ms,
            received_ms,
            characters,
        })
    })
    .transpose()
}

fn validate_characters(characters: &[Character]) -> Result<(), String> {
    let invalid = "内置抓包角色记录无效";
    let mut identities = HashSet::with_capacity(characters.len());
    for character in characters {
        if character.key.trim().is_empty()
            || character
                .element
                .as_ref()
                .is_some_and(|element| element.trim().is_empty())
            || !(1..=100).contains(&character.level)
            || character.ascension > 6
            || character.constellation > 6
            || [
                character.talent.auto,
                character.talent.skill,
                character.talent.burst,
            ]
            .iter()
            .any(|level| !(1..=15).contains(level))
            || !identities.insert((character.key.as_str(), character.element.as_deref()))
        {
            return Err(invalid.into());
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::local_db::TempDb;

    const UID: &str = "123450073";

    fn sample_character(key: &str, element: Option<&str>) -> Character {
        Character {
            guid: None,
            config_id: None,
            key: key.to_owned(),
            element: element.map(str::to_owned),
            level: 90,
            ascension: 6,
            constellation: 2,
            talent: Talent {
                auto: 9,
                skill: 10,
                burst: 10,
            },
        }
    }

    #[test]
    fn saves_and_loads_captured_roster_with_monotonic_replay_guard()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-roster-save-load")?;
        let characters = vec![sample_character("Jean", None)];

        let profile = save_captured(&db, UID, &characters, 1_000, 2_000)?;
        assert_eq!(
            profile.as_ref().and_then(|p| p.active_uid.as_deref()),
            Some(UID)
        );
        let loaded = load(&db, UID)?.ok_or("missing saved roster")?;
        assert_eq!(loaded.source_ms, 1_000);
        assert_eq!(loaded.received_ms, 2_000);
        assert_eq!(loaded.characters, characters);

        // Older or equal revision does not overwrite newer roster.
        let stale = save_captured(&db, UID, &[sample_character("Amber", None)], 1_000, 2_000)?;
        assert!(stale.is_none());
        let regressed = save_captured(&db, UID, &[sample_character("Amber", None)], 900, 3_000)?;
        assert!(regressed.is_none());
        assert_eq!(
            load(&db, UID)?.ok_or("missing kept roster")?.characters,
            characters
        );

        // Strictly newer receive time advances the roster.
        let updated = vec![sample_character("Amber", None)];
        let next = save_captured(&db, UID, &updated, 1_500, 3_000)?;
        assert!(next.is_some());
        assert_eq!(
            load(&db, UID)?.ok_or("missing updated roster")?.characters,
            updated
        );
        Ok(())
    }

    #[test]
    fn rejects_invalid_or_duplicate_character_entries() -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-roster-invalid")?;

        let mut bad_level = sample_character("Jean", None);
        bad_level.level = 101;
        assert!(save_captured(&db, UID, &[bad_level], 100, 200).is_err());

        let mut empty_element = sample_character("Traveler", Some("   "));
        empty_element.level = 80;
        assert!(save_captured(&db, UID, &[empty_element], 100, 200).is_err());

        let dup = vec![
            sample_character("Jean", None),
            sample_character("Jean", None),
        ];
        assert!(save_captured(&db, UID, &dup, 100, 200).is_err());
        assert!(load(&db, UID)?.is_none());
        Ok(())
    }

    #[test]
    fn reads_legacy_rows_with_optional_element_and_clears_on_history_delete()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-roster-legacy")?;
        db.select_uid(UID, true)?;
        db.write(|tx| {
            tx.execute(
                "INSERT INTO owned_characters
                     (uid, session, revision, source_ms, received_ms, characters, source)
                 VALUES (?1, 'legacy-scanner', 4, 500, 600, ?2, 'external-scanner')",
                params![
                    UID,
                    r#"[{"key":"Traveler","element":"Anemo","level":80,"ascension":5,"constellation":6,"talent":{"auto":6,"skill":9,"burst":9}}]"#
                ],
            )?;
            Ok(())
        })?;

        let loaded = load(&db, UID)?.ok_or("missing legacy roster")?;
        assert_eq!(loaded.characters.len(), 1);
        assert_eq!(loaded.characters[0].element.as_deref(), Some("Anemo"));
        assert_eq!(loaded.characters[0].key, "Traveler");

        db.delete_uid_history(UID)?;
        assert!(load(&db, UID)?.is_none());
        Ok(())
    }
}
