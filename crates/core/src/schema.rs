//! Versioned SQLite schemas for every business table.
//!
//! The storage layer registers these in migration order; business modules use
//! the same constants for their focused tests.

/// Wish history records.
pub const WISHES: &str = "
    CREATE TABLE wish_records (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        record_id TEXT NOT NULL,
        drawn_at TEXT NOT NULL,
        record_json TEXT NOT NULL,
        PRIMARY KEY (uid, record_id)
    );
    CREATE INDEX wish_records_by_time
        ON wish_records (uid, drawn_at DESC, length(record_id) DESC, record_id DESC);
";

/// Achievement completion records.
pub const ACHIEVEMENTS: &str = "
    CREATE TABLE achievement_records (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        achievement_id INTEGER NOT NULL,
        record_json TEXT NOT NULL,
        PRIMARY KEY (uid, achievement_id)
    );";

/// Owned character rosters.
pub const ROSTER: &str = "
    CREATE TABLE owned_characters (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        session TEXT NOT NULL, revision INTEGER NOT NULL,
        source_ms INTEGER NOT NULL, received_ms INTEGER NOT NULL, characters TEXT NOT NULL
    );";

/// Adds the persisted write-source marker column on `owned_characters`.
pub const ROSTER_SOURCE: &str = "
    ALTER TABLE owned_characters ADD COLUMN source TEXT NOT NULL DEFAULT 'builtin-capture'
        CHECK(source IN ('builtin-capture', 'external-scanner'));
    UPDATE owned_characters SET source = 'external-scanner' WHERE session <> 'builtin-capture';";

/// Inventory snapshots and material quantities.
pub const INVENTORY: &str = "
    CREATE TABLE inventory_snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        captured_at TEXT NOT NULL,
        captured_nanos INTEGER NOT NULL,
        source TEXT NOT NULL,
        good_version INTEGER NOT NULL,
        weapons_json TEXT NOT NULL,
        artifacts_json TEXT NOT NULL,
        UNIQUE (uid, captured_nanos)
    );
    CREATE TABLE material_catalog (good_key TEXT NOT NULL PRIMARY KEY);
    CREATE TABLE inventory_materials (
        snapshot_id INTEGER NOT NULL REFERENCES inventory_snapshots(id) ON DELETE CASCADE,
        good_key TEXT NOT NULL REFERENCES material_catalog(good_key),
        quantity INTEGER NOT NULL CHECK (quantity >= 0),
        PRIMARY KEY (snapshot_id, good_key)
    );";

/// Adds the captured category coverage bitfield.
pub const INVENTORY_COVERAGE: &str =
    "ALTER TABLE inventory_snapshots ADD COLUMN coverage INTEGER NOT NULL DEFAULT 7
         CHECK (coverage BETWEEN 1 AND 7);";

/// Character growth plans.
pub const GROWTH: &str = "
    CREATE TABLE character_growth_plans (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        character_key TEXT NOT NULL,
        plan_json TEXT NOT NULL,
        PRIMARY KEY (uid, character_key)
    );";

/// Weapon growth plans.
pub const GROWTH_WEAPON: &str = "
    CREATE TABLE weapon_growth_plans (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        weapon_key TEXT NOT NULL,
        plan_json TEXT NOT NULL,
        PRIMARY KEY (uid, weapon_key)
    );";

/// Plugin injection switches.
pub const PLUGINS_STATE: &str = "
    CREATE TABLE plugin_injection (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        injection_enabled INTEGER NOT NULL CHECK (injection_enabled IN (0, 1)),
        legacy_imported INTEGER NOT NULL CHECK (legacy_imported IN (0, 1))
    );
    INSERT INTO plugin_injection (singleton, injection_enabled, legacy_imported)
    VALUES (1, 0, 0);
    CREATE TABLE plugin_toggles (
        dir_name TEXT NOT NULL PRIMARY KEY,
        enabled INTEGER NOT NULL CHECK (enabled IN (0, 1))
    );
";

/// Persisted acquisition source of each installed plugin.
pub const PLUGIN_SOURCES: &str = "
    CREATE TABLE plugin_sources (
        dir_name TEXT NOT NULL PRIMARY KEY,
        source TEXT NOT NULL CHECK (source IN ('catalog', 'url', 'local'))
    );
";

/// Most recent startup plugin load log projection.
pub const PLUGIN_LOAD_LOG: &str = "
    CREATE TABLE plugin_load_log (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        log_json TEXT NOT NULL
    );
";

/// Game sign-in settings and daily records.
pub const GAME_SIGN_IN: &str = "
CREATE TABLE IF NOT EXISTS game_sign_in_settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    auto_enabled INTEGER NOT NULL DEFAULT 1 CHECK (auto_enabled IN (0, 1))
);
INSERT OR IGNORE INTO game_sign_in_settings (singleton, auto_enabled) VALUES (1, 1);
CREATE TABLE IF NOT EXISTS game_sign_in_records (
    account_id TEXT NOT NULL,
    uid TEXT NOT NULL,
    beijing_day INTEGER NOT NULL,
    status TEXT NOT NULL,
    reward_name TEXT,
    reward_count INTEGER,
    month_signed_days INTEGER,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, uid, beijing_day)
);
";

/// Adds the persisted automatic community sign-in switch, defaulting to on.
pub const COMMUNITY_SIGN_IN_SETTINGS: &str = "
ALTER TABLE game_sign_in_settings
    ADD COLUMN community_sign_in_enabled INTEGER NOT NULL DEFAULT 1
        CHECK (community_sign_in_enabled IN (0, 1));
";

/// Machine-wide playtime sessions.
pub const PLAYTIME: &str = "
CREATE TABLE IF NOT EXISTS playtime_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    active_seconds INTEGER NOT NULL DEFAULT 0,
    last_heartbeat_at INTEGER NOT NULL,
    closed INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1))
);
CREATE INDEX IF NOT EXISTS playtime_sessions_started
    ON playtime_sessions(started_at DESC);
";

/// Artifact presets, slot bindings, automation settings, and wear results.
pub const PRESETS: &str = "
    CREATE TABLE artifact_presets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        character_guid TEXT NOT NULL,
        config_id TEXT NOT NULL,
        character_name TEXT NOT NULL,
        name TEXT NOT NULL,
        created_at INTEGER NOT NULL DEFAULT (unixepoch()),
        updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
        UNIQUE (uid, character_guid, name)
    );
    CREATE INDEX artifact_presets_character
        ON artifact_presets (uid, character_guid);
    CREATE TABLE artifact_preset_slots (
        preset_id INTEGER NOT NULL REFERENCES artifact_presets(id) ON DELETE CASCADE,
        slot TEXT NOT NULL CHECK(slot IN ('flower', 'plume', 'sands', 'goblet', 'circlet')),
        instance_guid TEXT NOT NULL,
        set_key TEXT NOT NULL,
        rarity INTEGER NOT NULL CHECK(rarity BETWEEN 1 AND 5),
        level INTEGER NOT NULL CHECK(level BETWEEN 0 AND 20),
        main_stat_key TEXT NOT NULL,
        PRIMARY KEY (preset_id, slot),
        UNIQUE (preset_id, instance_guid)
    );
    CREATE INDEX artifact_preset_slots_instance
        ON artifact_preset_slots (instance_guid);
    CREATE TABLE artifact_preset_automation (
        preset_id INTEGER PRIMARY KEY REFERENCES artifact_presets(id) ON DELETE CASCADE,
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        scene_ids TEXT NOT NULL DEFAULT '[]',
        team_members TEXT NOT NULL DEFAULT '[]'
    );
    CREATE TABLE artifact_preset_results (
        preset_id INTEGER PRIMARY KEY REFERENCES artifact_presets(id) ON DELETE CASCADE,
        outcome TEXT NOT NULL CHECK(outcome IN ('complete', 'partial', 'failed')),
        slots_json TEXT NOT NULL,
        recorded_at INTEGER NOT NULL
    );
    CREATE TABLE artifact_auto_wear (
        uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_history(uid) ON DELETE CASCADE,
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        risk_confirmed INTEGER NOT NULL DEFAULT 0 CHECK(risk_confirmed IN (0, 1))
    );";

/// Global auto-wear switch.
pub const PRESETS_GLOBAL_AUTO_WEAR: &str = "
    CREATE TABLE artifact_auto_wear_global (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        risk_confirmed INTEGER NOT NULL DEFAULT 0 CHECK(risk_confirmed IN (0, 1)),
        last_result_json TEXT NOT NULL DEFAULT ''
    );
    INSERT INTO artifact_auto_wear_global (singleton, enabled, risk_confirmed, last_result_json)
    VALUES (1, 0, 0, '');";

/// Cached `MiYouShe` player profile and battle chronicle overview per UID space.
pub const ACCOUNT_PROFILE_CACHE: &str = "
    CREATE TABLE IF NOT EXISTS account_profile_cache (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_spaces(uid) ON DELETE CASCADE,
        nickname TEXT,
        region_name TEXT,
        avatar_url TEXT,
        adventure_rank INTEGER,
        active_days INTEGER,
        achievement_number INTEGER,
        avatar_number INTEGER,
        full_fetter_avatar_num INTEGER,
        spiral_abyss TEXT,
        role_combat_round INTEGER,
        updated_at INTEGER NOT NULL DEFAULT 0
    );";

/// Cached `MiYouShe` real-time daily note snapshot per UID space.
pub const DAILY_NOTE_CACHE: &str = "
    CREATE TABLE IF NOT EXISTS daily_note_cache (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_spaces(uid) ON DELETE CASCADE,
        snapshot_json TEXT NOT NULL,
        fetched_at INTEGER NOT NULL
    );";

/// Artifact build targets, simultaneous-use scenarios, triage settings, and
/// resource-planning state scoped per UID.
pub const ARTIFACT_ENGINE_CONFIG: &str = "
    CREATE TABLE artifact_build_targets (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        target_id TEXT NOT NULL,
        character_key TEXT NOT NULL,
        priority INTEGER NOT NULL,
        config_json TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (uid, target_id)
    );
    CREATE INDEX artifact_build_targets_by_priority
        ON artifact_build_targets (uid, priority, target_id);
    CREATE TABLE artifact_scenarios (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        scenario_id TEXT NOT NULL,
        name TEXT NOT NULL,
        policy_json TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (uid, scenario_id)
    );
    CREATE TABLE artifact_triage_settings (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        settings_json TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE artifact_resource_state (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        state_json TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );";
