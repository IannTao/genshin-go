//! Per-UID artifact configuration persistence, snapshot adaptation, and
//! material quantity helpers.
//!
//! All queries are scoped by `uid` and every table cascades from
//! `uid_history(uid)`. Typed configuration stores validate the
//! `artifact-engine` payloads and fall back to documented defaults for singleton
//! settings when a UID has no saved row yet.

use std::collections::BTreeMap;

use artifact_engine::{
    Artifact, ArtifactId, ArtifactScenario, ArtifactSubstat, BuildTarget, EngineError,
    ResourceState, ScenarioPolicy, TriageSettings,
};
use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use rusqlite::params;

use crate::{
    inventory::archive::Artifact as CapturedArtifact,
    local_db::{DbError, LocalDb, ReadTx, WriteTx},
    model::validate_uid,
};

/// Actual capture/encyclopedia GOOD key for Sanctifying Elixir (祝圣之霜).
pub const SANCTIFYING_ELIXIR_KEY: &str = "SanctifyingElixir";
/// Actual capture/encyclopedia GOOD key for Dust of Enlightenment (启圣之尘).
pub const DUST_OF_ENLIGHTENMENT_KEY: &str = "DustOfEnlightenment";
/// Actual capture/encyclopedia GOOD key for Sanctifying Essence (祝圣精华).
///
/// The base name collides with the deprecated `105004` item, so the generator
/// and both bundled tables use the id-suffixed key `SanctifyingEssence105003`.
pub const SANCTIFYING_ESSENCE_KEY: &str = "SanctifyingEssence105003";
/// Legacy unsuffixed alias accepted from external GOOD imports for Sanctifying Essence.
pub const LEGACY_SANCTIFYING_ESSENCE_KEY: &str = "SanctifyingEssence";
/// Actual capture/encyclopedia GOOD key for Sanctifying Unction (祝圣油膏).
pub const SANCTIFYING_UNCTION_KEY: &str = "SanctifyingUnction";

/// Artifact-related inventory material keys verified against bundled tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtifactMaterial {
    /// Sanctifying Elixir (祝圣之霜), used for artifact customization.
    SanctifyingElixir,
    /// Dust of Enlightenment (启圣之尘), used for artifact reconfiguration.
    DustOfEnlightenment,
    /// Sanctifying Essence (祝圣精华), the 10,000-EXP enhancement material.
    SanctifyingEssence,
    /// Sanctifying Unction (祝圣油膏), the 2,500-EXP enhancement material.
    SanctifyingUnction,
}

impl ArtifactMaterial {
    /// Every material in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::SanctifyingElixir,
        Self::DustOfEnlightenment,
        Self::SanctifyingEssence,
        Self::SanctifyingUnction,
    ];

    /// Returns the primary GOOD key stored by built-in capture.
    pub const fn canonical_key(self) -> &'static str {
        match self {
            Self::SanctifyingElixir => SANCTIFYING_ELIXIR_KEY,
            Self::DustOfEnlightenment => DUST_OF_ENLIGHTENMENT_KEY,
            Self::SanctifyingEssence => SANCTIFYING_ESSENCE_KEY,
            Self::SanctifyingUnction => SANCTIFYING_UNCTION_KEY,
        }
    }

    /// Returns the accepted key lookup order, newest canonical key first.
    pub const fn lookup_keys(self) -> &'static [&'static str] {
        match self {
            Self::SanctifyingElixir => &[SANCTIFYING_ELIXIR_KEY],
            Self::DustOfEnlightenment => &[DUST_OF_ENLIGHTENMENT_KEY],
            Self::SanctifyingEssence => &[SANCTIFYING_ESSENCE_KEY, LEGACY_SANCTIFYING_ESSENCE_KEY],
            Self::SanctifyingUnction => &[SANCTIFYING_UNCTION_KEY],
        }
    }

    /// Returns the official Simplified Chinese display name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::SanctifyingElixir => "祝圣之霜",
            Self::DustOfEnlightenment => "启圣之尘",
            Self::SanctifyingEssence => "祝圣精华",
            Self::SanctifyingUnction => "祝圣油膏",
        }
    }

    /// Reads this material's quantity from one material snapshot map.
    pub fn quantity(self, materials: &BTreeMap<String, u32>) -> Option<u32> {
        self.lookup_keys()
            .iter()
            .find_map(|key| materials.get(*key).copied())
    }
}

/// Strong-typed quantities read from the latest material snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArtifactMaterialQuantities {
    /// Sanctifying Elixir quantity when present in the snapshot.
    pub sanctifying_elixir: Option<u32>,
    /// Dust of Enlightenment quantity when present in the snapshot.
    pub dust_of_enlightenment: Option<u32>,
    /// Sanctifying Essence quantity when present in the snapshot.
    pub sanctifying_essence: Option<u32>,
    /// Sanctifying Unction quantity when present in the snapshot.
    pub sanctifying_unction: Option<u32>,
}

impl ArtifactMaterialQuantities {
    /// Returns the quantity for one material, or `None` when the snapshot lacks it.
    pub const fn get(self, material: ArtifactMaterial) -> Option<u32> {
        match material {
            ArtifactMaterial::SanctifyingElixir => self.sanctifying_elixir,
            ArtifactMaterial::DustOfEnlightenment => self.dust_of_enlightenment,
            ArtifactMaterial::SanctifyingEssence => self.sanctifying_essence,
            ArtifactMaterial::SanctifyingUnction => self.sanctifying_unction,
        }
    }
}

/// Extracts artifact material quantities from one raw material quantity map.
pub fn artifact_material_quantities(
    materials: &BTreeMap<String, u32>,
) -> ArtifactMaterialQuantities {
    ArtifactMaterialQuantities {
        sanctifying_elixir: ArtifactMaterial::SanctifyingElixir.quantity(materials),
        dust_of_enlightenment: ArtifactMaterial::DustOfEnlightenment.quantity(materials),
        sanctifying_essence: ArtifactMaterial::SanctifyingEssence.quantity(materials),
        sanctifying_unction: ArtifactMaterial::SanctifyingUnction.quantity(materials),
    }
}

/// Reads artifact material quantities from the UID's latest material snapshot.
///
/// Returns all-`None` fields when the UID has no material snapshot or when a
/// key is absent, so callers can fall back to manual budgets.
pub fn latest_artifact_materials(
    db: &LocalDb,
    uid: &str,
) -> Result<ArtifactMaterialQuantities, String> {
    validate_uid(uid)?;
    let keys: Vec<&str> = ArtifactMaterial::ALL
        .iter()
        .flat_map(|material| material.lookup_keys().iter().copied())
        .collect();
    let Some(found) = crate::inventory::store::latest_materials_for_keys(db, uid, &keys)? else {
        return Ok(ArtifactMaterialQuantities::default());
    };
    Ok(artifact_material_quantities(&found))
}

/// Reads one artifact material quantity from the latest material snapshot.
pub fn latest_artifact_material(
    db: &LocalDb,
    uid: &str,
    material: ArtifactMaterial,
) -> Result<Option<u32>, String> {
    Ok(latest_artifact_materials(db, uid)?.get(material))
}

/// Loads every saved build target for `uid` ordered by priority then identity.
pub fn list_build_targets(db: &LocalDb, uid: &str) -> Result<Vec<BuildTarget>, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        tx.query_vec(
            "SELECT config_json FROM artifact_build_targets
             WHERE uid = ?1 ORDER BY priority ASC, target_id ASC",
            [uid],
            |row| row.get::<_, String>(0),
        )?
        .iter()
        .map(|json| decode_build_target(json).map_err(DbError::from))
        .collect()
    })
}

/// Loads one build target by UID and target identity.
pub fn load_build_target(
    db: &LocalDb,
    uid: &str,
    target_id: &str,
) -> Result<Option<BuildTarget>, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let Some(json) = tx.query_optional(
            "SELECT config_json FROM artifact_build_targets
             WHERE uid = ?1 AND target_id = ?2",
            params![uid, target_id],
            |row| row.get::<_, String>(0),
        )?
        else {
            return Ok(None);
        };
        decode_build_target(&json).map(Some).map_err(DbError::from)
    })
}

/// Validates and upserts one build target for `uid`.
pub fn save_build_target(db: &LocalDb, uid: &str, target: &BuildTarget) -> Result<(), String> {
    validate_uid(uid)?;
    target
        .validate()
        .map_err(|error| format!("圣遗物配装目标无效：{error}"))?;
    let payload = serde_json::to_string(target).map_err(|error| encode_error(&error))?;
    let priority = i64::from(target.priority);
    let updated_at = now_unix();
    db.write(|tx| {
        require_uid(tx, uid)?;
        tx.execute(
            "INSERT INTO artifact_build_targets
                 (uid, target_id, character_key, priority, config_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(uid, target_id) DO UPDATE SET
                 character_key = excluded.character_key,
                 priority = excluded.priority,
                 config_json = excluded.config_json,
                 updated_at = excluded.updated_at",
            params![
                uid,
                target.target_id.as_str(),
                target.character_key.as_str(),
                priority,
                payload.as_str(),
                updated_at,
            ],
        )?;
        Ok(())
    })
}

/// Deletes one build target, returning whether a row was removed.
pub fn delete_build_target(db: &LocalDb, uid: &str, target_id: &str) -> Result<bool, String> {
    validate_uid(uid)?;
    db.write(|tx| {
        let removed = tx.execute(
            "DELETE FROM artifact_build_targets WHERE uid = ?1 AND target_id = ?2",
            params![uid, target_id],
        )?;
        Ok(removed > 0)
    })
}

/// Loads every saved scenario for `uid` ordered by scenario identity.
pub fn list_scenarios(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactScenario>, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let rows = tx.query_vec(
            "SELECT scenario_id, name, policy_json FROM artifact_scenarios
             WHERE uid = ?1 ORDER BY scenario_id ASC",
            [uid],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?;
        rows.into_iter()
            .map(|(id, name, policy)| decode_scenario(id, name, &policy).map_err(DbError::from))
            .collect()
    })
}

/// Loads one scenario by UID and scenario identity.
pub fn load_scenario(
    db: &LocalDb,
    uid: &str,
    scenario_id: &str,
) -> Result<Option<ArtifactScenario>, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let Some((name, policy_json)) = tx.query_optional(
            "SELECT name, policy_json FROM artifact_scenarios
             WHERE uid = ?1 AND scenario_id = ?2",
            params![uid, scenario_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?
        else {
            return Ok(None);
        };
        decode_scenario(scenario_id.to_owned(), name, &policy_json)
            .map(Some)
            .map_err(DbError::from)
    })
}

/// Validates and upserts one scenario for `uid`.
pub fn save_scenario(db: &LocalDb, uid: &str, scenario: &ArtifactScenario) -> Result<(), String> {
    validate_uid(uid)?;
    scenario
        .validate()
        .map_err(|error| format!("圣遗物场景无效：{error}"))?;
    let policy_json =
        serde_json::to_string(&scenario.policy).map_err(|error| encode_error(&error))?;
    let updated_at = now_unix();
    db.write(|tx| {
        require_uid(tx, uid)?;
        tx.execute(
            "INSERT INTO artifact_scenarios
                 (uid, scenario_id, name, policy_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(uid, scenario_id) DO UPDATE SET
                 name = excluded.name,
                 policy_json = excluded.policy_json,
                 updated_at = excluded.updated_at",
            params![
                uid,
                scenario.scenario_id.as_str(),
                scenario.name.as_str(),
                policy_json.as_str(),
                updated_at,
            ],
        )?;
        Ok(())
    })
}

/// Deletes one scenario, returning whether a row was removed.
pub fn delete_scenario(db: &LocalDb, uid: &str, scenario_id: &str) -> Result<bool, String> {
    validate_uid(uid)?;
    db.write(|tx| {
        let removed = tx.execute(
            "DELETE FROM artifact_scenarios WHERE uid = ?1 AND scenario_id = ?2",
            params![uid, scenario_id],
        )?;
        Ok(removed > 0)
    })
}

/// Loads triage protection settings, returning defaults when none are saved.
pub fn load_triage_settings(db: &LocalDb, uid: &str) -> Result<TriageSettings, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let Some(json) = tx.query_optional(
            "SELECT settings_json FROM artifact_triage_settings WHERE uid = ?1",
            [uid],
            |row| row.get::<_, String>(0),
        )?
        else {
            return Ok(TriageSettings::default());
        };
        decode_triage_settings(&json).map_err(DbError::from)
    })
}

/// Validates and upserts triage protection settings for `uid`.
pub fn save_triage_settings(
    db: &LocalDb,
    uid: &str,
    settings: &TriageSettings,
) -> Result<(), String> {
    validate_uid(uid)?;
    settings
        .validate()
        .map_err(|error| format!("整理设置无效：{error}"))?;
    let payload = serde_json::to_string(settings).map_err(|error| encode_error(&error))?;
    let updated_at = now_unix();
    db.write(|tx| {
        require_uid(tx, uid)?;
        tx.execute(
            "INSERT INTO artifact_triage_settings (uid, settings_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(uid) DO UPDATE SET
                 settings_json = excluded.settings_json,
                 updated_at = excluded.updated_at",
            params![uid, payload.as_str(), updated_at],
        )?;
        Ok(())
    })
}

/// Deletes saved triage settings, returning whether a row was removed.
///
/// Subsequent loads fall back to [`TriageSettings::default`].
pub fn delete_triage_settings(db: &LocalDb, uid: &str) -> Result<bool, String> {
    validate_uid(uid)?;
    db.write(|tx| {
        let removed = tx.execute("DELETE FROM artifact_triage_settings WHERE uid = ?1", [uid])?;
        Ok(removed > 0)
    })
}

/// Loads resource-planning state, returning defaults when none are saved.
pub fn load_resource_state(db: &LocalDb, uid: &str) -> Result<ResourceState, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let Some(json) = tx.query_optional(
            "SELECT state_json FROM artifact_resource_state WHERE uid = ?1",
            [uid],
            |row| row.get::<_, String>(0),
        )?
        else {
            return Ok(ResourceState::default());
        };
        decode_resource_state(&json).map_err(DbError::from)
    })
}

/// Validates and upserts resource-planning state for `uid`.
pub fn save_resource_state(db: &LocalDb, uid: &str, state: &ResourceState) -> Result<(), String> {
    validate_uid(uid)?;
    state
        .validate()
        .map_err(|error| format!("霜尘规划状态无效：{error}"))?;
    let payload = serde_json::to_string(state).map_err(|error| encode_error(&error))?;
    let updated_at = now_unix();
    db.write(|tx| {
        require_uid(tx, uid)?;
        tx.execute(
            "INSERT INTO artifact_resource_state (uid, state_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(uid) DO UPDATE SET
                 state_json = excluded.state_json,
                 updated_at = excluded.updated_at",
            params![uid, payload.as_str(), updated_at],
        )?;
        Ok(())
    })
}

/// Deletes saved resource-planning state, returning whether a row was removed.
///
/// Subsequent loads fall back to [`ResourceState::default`].
pub fn delete_resource_state(db: &LocalDb, uid: &str) -> Result<bool, String> {
    validate_uid(uid)?;
    db.write(|tx| {
        let removed = tx.execute("DELETE FROM artifact_resource_state WHERE uid = ?1", [uid])?;
        Ok(removed > 0)
    })
}

/// Artifacts converted from one saved inventory snapshot for one UID.
pub struct CapturedArtifacts {
    /// Snapshot row identity.
    pub snapshot_id: i64,
    /// Original capture timestamp.
    pub captured_at: String,
    /// Immutable `artifact-engine` artifacts.
    pub artifacts: Vec<Artifact>,
}

/// Converts one saved inventory snapshot's artifacts into engine models.
pub fn artifacts_from_snapshot(
    db: &LocalDb,
    uid: &str,
    snapshot_id: i64,
) -> Result<Vec<Artifact>, String> {
    validate_uid(uid)?;
    db.read(|tx| snapshot_artifacts(tx, uid, snapshot_id))
}

/// Converts the latest artifact-covering snapshot for `uid`, if any.
pub fn latest_artifacts(db: &LocalDb, uid: &str) -> Result<Option<CapturedArtifacts>, String> {
    validate_uid(uid)?;
    db.read(|tx| {
        let Some((snapshot_id, captured_at, json)) = tx.query_optional(
            "SELECT id, captured_at, artifacts_json FROM inventory_snapshots
             WHERE uid = ?1 AND (coverage & ?2) <> 0
             ORDER BY captured_nanos DESC LIMIT 1",
            params![uid, crate::inventory::ARTIFACTS],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?
        else {
            return Ok(None);
        };
        let artifacts = decode_snapshot_artifacts(&json).map_err(DbError::from)?;
        Ok(Some(CapturedArtifacts {
            snapshot_id,
            captured_at,
            artifacts,
        }))
    })
}

fn snapshot_artifacts(
    tx: &ReadTx<'_>,
    uid: &str,
    snapshot_id: i64,
) -> Result<Vec<Artifact>, DbError> {
    let Some(json) = tx.query_optional(
        "SELECT artifacts_json FROM inventory_snapshots
         WHERE id = ?1 AND uid = ?2",
        params![snapshot_id, uid],
        |row| row.get::<_, String>(0),
    )?
    else {
        return Err(DbError::from("未找到指定背包快照"));
    };
    decode_snapshot_artifacts(&json).map_err(DbError::from)
}

fn decode_snapshot_artifacts(json: &str) -> Result<Vec<Artifact>, String> {
    crate::test_metrics::record_json_decode();
    let raw: Vec<CapturedArtifact> = serde_json::from_str(json).map_err(|error| {
        format!(
            "无法读取已保存的圣遗物快照：{}",
            crate::player_error::json(&error)
        )
    })?;
    convert_artifacts(&raw).map_err(|error| format!("圣遗物快照转换失败：{error}"))
}

fn convert_artifacts(raw: &[CapturedArtifact]) -> Result<Vec<Artifact>, EngineError> {
    let identities = crate::inventory::store::artifact_identities(raw);
    raw.iter()
        .zip(identities)
        .map(|(artifact, identity)| convert_artifact(artifact, identity))
        .collect()
}

fn convert_artifact(raw: &CapturedArtifact, identity: String) -> Result<Artifact, EngineError> {
    let set_key = ArtifactSetKey::from_key(&raw.set_key).map_err(|error| {
        EngineError::InvalidArtifact(format!("invalid set key `{}`: {error}", raw.set_key))
    })?;
    let slot = SlotKey::from_key(&raw.slot_key).map_err(|error| {
        EngineError::InvalidArtifact(format!("invalid slot key `{}`: {error}", raw.slot_key))
    })?;
    let main_stat = StatKey::from_key(&raw.main_stat_key).map_err(|error| {
        EngineError::InvalidArtifact(format!(
            "invalid main stat key `{}`: {error}",
            raw.main_stat_key
        ))
    })?;
    let location = raw
        .location
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(CharacterKey::from_key)
        .transpose()
        .map_err(|error| EngineError::InvalidArtifact(format!("invalid location key: {error}")))?;
    let artifact = Artifact {
        id: ArtifactId::new(identity)?,
        set_key,
        slot,
        rarity: raw.rarity,
        level: raw.level,
        main_stat,
        substats: convert_substats(&raw.substats)?,
        unactivated_substats: convert_substats(&raw.unactivated_substats)?,
        location,
        locked: raw.lock.unwrap_or(false),
    };
    artifact.validate()?;
    Ok(artifact)
}

fn convert_substats(
    raw: &[crate::inventory::archive::Substat],
) -> Result<Vec<ArtifactSubstat>, EngineError> {
    raw.iter()
        .map(|stat| {
            let key = StatKey::from_key(&stat.key).map_err(|error| {
                EngineError::InvalidArtifact(format!("invalid substat key `{}`: {error}", stat.key))
            })?;
            Ok(ArtifactSubstat {
                key,
                value: stat.value,
                initial_value: stat.initial_value,
                rolls: stat.rolls.clone(),
            })
        })
        .collect()
}

fn decode_build_target(json: &str) -> Result<BuildTarget, String> {
    let target: BuildTarget =
        serde_json::from_str(json).map_err(|error| decode_error("圣遗物配装目标", &error))?;
    target
        .validate()
        .map_err(|error| format!("圣遗物配装目标无效：{error}"))?;
    Ok(target)
}

fn decode_scenario(
    scenario_id: String,
    name: String,
    policy_json: &str,
) -> Result<ArtifactScenario, String> {
    let policy: ScenarioPolicy =
        serde_json::from_str(policy_json).map_err(|error| decode_error("圣遗物场景", &error))?;
    let scenario = ArtifactScenario {
        scenario_id,
        name,
        policy,
    };
    scenario
        .validate()
        .map_err(|error| format!("圣遗物场景无效：{error}"))?;
    Ok(scenario)
}

fn decode_triage_settings(json: &str) -> Result<TriageSettings, String> {
    let settings: TriageSettings =
        serde_json::from_str(json).map_err(|error| decode_error("整理设置", &error))?;
    settings
        .validate()
        .map_err(|error| format!("整理设置无效：{error}"))?;
    Ok(settings)
}

fn decode_resource_state(json: &str) -> Result<ResourceState, String> {
    let state: ResourceState =
        serde_json::from_str(json).map_err(|error| decode_error("霜尘规划状态", &error))?;
    state
        .validate()
        .map_err(|error| format!("霜尘规划状态无效：{error}"))?;
    Ok(state)
}

fn require_uid(tx: &WriteTx<'_>, uid: &str) -> Result<(), DbError> {
    if tx.uid_exists(uid)? {
        Ok(())
    } else {
        Err(DbError::from("该 UID 数据空间不存在"))
    }
}

fn encode_error(error: &serde_json::Error) -> String {
    format!("无法保存圣遗物配置：{}", crate::player_error::json(error))
}

fn decode_error(label: &str, error: &serde_json::Error) -> String {
    format!(
        "已保存的{label}无法读取：{}",
        crate::player_error::json(error)
    )
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "fixture setup and multi-table persistence assertions keep each scenario readable"
)]
mod tests {
    use super::*;
    use crate::inventory::archive::{Artifact as GoodArtifact, Inventory, Substat as GoodSubstat};
    use crate::inventory::save_captured_inventory;
    use crate::local_db::TempDb;
    use artifact_engine::{
        AllocationPolicy, BuildRole, EquipmentPolicy, MainStatWeight, SetConstraint,
    };
    use std::collections::BTreeSet;

    const UID_A: &str = "123456789";
    const UID_B: &str = "987654321";

    fn sample_target(target_id: &str, priority: u32, character: &str) -> BuildTarget {
        BuildTarget {
            target_id: target_id.into(),
            character_key: CharacterKey::from_key(character).expect("character key"),
            purpose: BuildRole::MainDps.as_key().into(),
            set_constraint: SetConstraint::Any,
            main_stat_weights: vec![
                MainStatWeight {
                    slot: SlotKey::Flower,
                    stat: StatKey::Hp,
                    weight: 100,
                },
                MainStatWeight {
                    slot: SlotKey::Plume,
                    stat: StatKey::Atk,
                    weight: 100,
                },
                MainStatWeight {
                    slot: SlotKey::Sands,
                    stat: StatKey::AtkPercent,
                    weight: 100,
                },
                MainStatWeight {
                    slot: SlotKey::Goblet,
                    stat: StatKey::PyroDamageBonus,
                    weight: 100,
                },
                MainStatWeight {
                    slot: SlotKey::Circlet,
                    stat: StatKey::CritRate,
                    weight: 100,
                },
            ],
            substat_weights: BTreeMap::from([(StatKey::CritRate, 100), (StatKey::CritDamage, 80)]),
            crit_rate_cap: Some(100.0),
            energy_recharge_min: None,
            priority,
            enabled: true,
        }
    }

    fn sample_scenario(id: &str, name: &str) -> ArtifactScenario {
        ArtifactScenario {
            scenario_id: id.into(),
            name: name.into(),
            policy: ScenarioPolicy {
                equipment: EquipmentPolicy::Borrow,
                allocation: AllocationPolicy::Independent,
            },
        }
    }

    fn good_artifact(slot: &str, level: u8, substats: Vec<GoodSubstat>) -> GoodArtifact {
        GoodArtifact {
            set_key: "GladiatorsFinale".into(),
            slot_key: slot.into(),
            rarity: 5,
            main_stat_key: if slot == "plume" { "atk" } else { "hp" }.into(),
            level,
            substats,
            unactivated_substats: Vec::new(),
            location: Some("HuTao".into()),
            lock: Some(true),
            extra: BTreeMap::new(),
        }
    }

    fn good_substat(key: &str, value: f64, rolls: Vec<f64>) -> GoodSubstat {
        GoodSubstat {
            key: key.into(),
            value,
            initial_value: rolls.first().copied(),
            rolls,
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn build_target_store_orders_updates_deletes_and_isolates_uids()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-targets", &[UID_A, UID_B])?;
        assert_eq!(list_build_targets(&temp, UID_A)?.len(), 0);
        assert_eq!(load_build_target(&temp, UID_A, "missing")?, None);

        let mut alpha = sample_target("target-a", 20, "HuTao");
        let beta = sample_target("target-b", 10, "Yelan");
        save_build_target(&temp, UID_A, &alpha)?;
        save_build_target(&temp, UID_A, &beta)?;
        save_build_target(&temp, UID_B, &sample_target("target-a", 5, "Kazuha"))?;
        let ordered: Vec<String> = list_build_targets(&temp, UID_A)?
            .into_iter()
            .map(|target| target.target_id)
            .collect();
        assert_eq!(ordered, ["target-b", "target-a"]);
        assert_eq!(
            load_build_target(&temp, UID_A, "target-a")?,
            Some(alpha.clone())
        );
        assert_eq!(
            load_build_target(&temp, UID_B, "target-a")?
                .map(|target| target.character_key.to_string()),
            Some("Kazuha".into())
        );

        alpha.priority = 1;
        alpha.substat_weights.insert(StatKey::CritDamage, 95);
        save_build_target(&temp, UID_A, &alpha)?;
        let updated =
            load_build_target(&temp, UID_A, "target-a")?.ok_or("missing updated target")?;
        assert_eq!(updated.priority, 1);
        assert_eq!(updated.substat_weight(StatKey::CritDamage), 95);
        let first = list_build_targets(&temp, UID_A)?
            .into_iter()
            .next()
            .ok_or("missing ordered target")?;
        assert_eq!(first.target_id, "target-a");

        let mut invalid = sample_target("bad", 1, "HuTao");
        invalid.substat_weights.insert(StatKey::CritRate, 101);
        assert!(save_build_target(&temp, UID_A, &invalid).is_err());
        assert_eq!(load_build_target(&temp, UID_A, "bad")?, None);
        assert!(save_build_target(&temp, "555555555", &sample_target("x", 1, "HuTao")).is_err());
        assert!(list_build_targets(&temp, "invalid").is_err());

        assert!(delete_build_target(&temp, UID_A, "target-a")?);
        assert!(!delete_build_target(&temp, UID_A, "target-a")?);
        assert_eq!(load_build_target(&temp, UID_A, "target-a")?, None);
        assert!(load_build_target(&temp, UID_B, "target-a")?.is_some());

        temp.write(|tx| {
            tx.execute(
                "UPDATE artifact_build_targets SET config_json = '{'
                 WHERE uid = ?1 AND target_id = 'target-b'",
                [UID_A],
            )?;
            Ok(())
        })?;
        assert!(load_build_target(&temp, UID_A, "target-b").is_err());
        assert!(list_build_targets(&temp, UID_A).is_err());
        Ok(())
    }

    #[test]
    fn scenario_store_round_trips_and_validates_policy() -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-scenarios", &[UID_A, UID_B])?;
        assert_eq!(list_scenarios(&temp, UID_A)?.len(), 0);
        let mut first = sample_scenario("scenario-b", "双队同场");
        let second = sample_scenario("scenario-a", "单队演示");
        save_scenario(&temp, UID_A, &first)?;
        save_scenario(&temp, UID_A, &second)?;
        save_scenario(&temp, UID_B, &sample_scenario("scenario-b", "其他账号"))?;
        let ids: Vec<String> = list_scenarios(&temp, UID_A)?
            .into_iter()
            .map(|scenario| scenario.scenario_id)
            .collect();
        assert_eq!(ids, ["scenario-a", "scenario-b"]);
        assert_eq!(
            load_scenario(&temp, UID_A, "scenario-b")?,
            Some(first.clone())
        );

        first.name = "双队改名".into();
        first.policy.allocation = AllocationPolicy::Priority;
        save_scenario(&temp, UID_A, &first)?;
        let updated =
            load_scenario(&temp, UID_A, "scenario-b")?.ok_or("missing updated scenario")?;
        assert_eq!(updated.name, "双队改名");
        assert_eq!(updated.policy.allocation, AllocationPolicy::Priority);
        assert_eq!(
            load_scenario(&temp, UID_B, "scenario-b")?.map(|scenario| scenario.name),
            Some("其他账号".into())
        );

        let mut invalid = sample_scenario("bad", "  ");
        invalid.policy = ScenarioPolicy::default();
        assert!(save_scenario(&temp, UID_A, &invalid).is_err());
        assert!(load_scenario(&temp, UID_A, "bad")?.is_none());
        assert!(save_scenario(&temp, "555555555", &first).is_err());

        assert!(delete_scenario(&temp, UID_A, "scenario-b")?);
        assert!(!delete_scenario(&temp, UID_A, "scenario-b")?);
        assert!(load_scenario(&temp, UID_A, "scenario-b")?.is_none());
        assert!(load_scenario(&temp, UID_B, "scenario-b")?.is_some());

        temp.write(|tx| {
            tx.execute(
                "UPDATE artifact_scenarios SET policy_json = 'not-json'
                 WHERE uid = ?1 AND scenario_id = 'scenario-a'",
                [UID_A],
            )?;
            Ok(())
        })?;
        assert!(load_scenario(&temp, UID_A, "scenario-a").is_err());
        assert!(list_scenarios(&temp, UID_A).is_err());
        Ok(())
    }

    #[test]
    fn singleton_settings_default_save_delete_and_isolate_uids()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-settings", &[UID_A, UID_B])?;
        assert_eq!(
            load_triage_settings(&temp, UID_A)?,
            TriageSettings::default()
        );
        assert_eq!(load_resource_state(&temp, UID_A)?, ResourceState::default());

        let triage = TriageSettings {
            protect_four_star: false,
            protect_high_level: true,
            high_level_min: 12,
            protect_equipped: false,
        };
        let resource = ResourceState {
            elixir_budget: Some(4),
            dust_budget: None,
            enlightenment_progress: 3,
            enlightenment_stage: 2,
            daily_resin: 200,
            planning_days: 14,
            resin_per_run: 20,
        };
        save_triage_settings(&temp, UID_A, &triage)?;
        save_resource_state(&temp, UID_A, &resource)?;
        assert_eq!(load_triage_settings(&temp, UID_A)?, triage);
        assert_eq!(load_resource_state(&temp, UID_A)?, resource);
        assert_eq!(
            load_triage_settings(&temp, UID_B)?,
            TriageSettings::default()
        );
        assert_eq!(load_resource_state(&temp, UID_B)?, ResourceState::default());

        let invalid_triage = TriageSettings {
            high_level_min: 21,
            ..TriageSettings::default()
        };
        assert!(save_triage_settings(&temp, UID_A, &invalid_triage).is_err());
        let invalid_resource = ResourceState {
            enlightenment_progress: 6,
            ..ResourceState::default()
        };
        assert!(save_resource_state(&temp, UID_A, &invalid_resource).is_err());
        assert!(save_resource_state(&temp, "555555555", &resource).is_err());
        assert!(load_resource_state(&temp, "invalid").is_err());

        assert!(delete_triage_settings(&temp, UID_A)?);
        assert!(!delete_triage_settings(&temp, UID_A)?);
        assert_eq!(
            load_triage_settings(&temp, UID_A)?,
            TriageSettings::default()
        );
        assert!(delete_resource_state(&temp, UID_A)?);
        assert_eq!(load_resource_state(&temp, UID_A)?, ResourceState::default());

        temp.write(|tx| {
            tx.execute(
                "INSERT INTO artifact_resource_state (uid, state_json, updated_at)
                 VALUES (?1, '{', 1)",
                [UID_A],
            )?;
            Ok(())
        })?;
        assert!(load_resource_state(&temp, UID_A).is_err());
        Ok(())
    }

    #[test]
    fn deleting_uid_history_or_space_cascades_artifact_tables()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-cascade", &[UID_A, UID_B])?;
        for uid in [UID_A, UID_B] {
            save_build_target(&temp, uid, &sample_target("target", 10, "HuTao"))?;
            save_scenario(&temp, uid, &sample_scenario("scenario", "同场"))?;
            save_triage_settings(&temp, uid, &TriageSettings::default())?;
            save_resource_state(&temp, uid, &ResourceState::default())?;
        }
        let artifact_rows = |uid: &str| -> Result<i64, String> {
            temp.read(|tx| {
                tx.query_row(
                    "SELECT
                        (SELECT COUNT(*) FROM artifact_build_targets WHERE uid = ?1) +
                        (SELECT COUNT(*) FROM artifact_scenarios WHERE uid = ?1) +
                        (SELECT COUNT(*) FROM artifact_triage_settings WHERE uid = ?1) +
                        (SELECT COUNT(*) FROM artifact_resource_state WHERE uid = ?1)",
                    [uid],
                    |row| row.get(0),
                )
            })
        };
        assert_eq!(artifact_rows(UID_A)?, 4);
        assert_eq!(artifact_rows(UID_B)?, 4);

        temp.delete_uid_history(UID_A)?;
        assert_eq!(artifact_rows(UID_A)?, 0);
        assert_eq!(artifact_rows(UID_B)?, 4);
        assert_eq!(load_resource_state(&temp, UID_A)?, ResourceState::default());
        assert!(load_scenario(&temp, UID_B, "scenario")?.is_some());

        temp.delete_uid_space(UID_B)?;
        assert_eq!(artifact_rows(UID_B)?, 0);
        assert!(load_build_target(&temp, UID_B, "target")?.is_none());
        assert_eq!(
            load_triage_settings(&temp, UID_B)?,
            TriageSettings::default()
        );
        Ok(())
    }

    #[test]
    fn snapshot_adapter_converts_rolls_locations_and_no_roll_fallbacks()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-adapter", &[UID_A, UID_B])?;
        let rolled = good_artifact(
            "flower",
            20,
            vec![
                good_substat("critRate_", 15.0, vec![3.1, 3.5, 3.1, 3.5]),
                good_substat("critDMG_", 12.0, vec![7.0, 5.0]),
                good_substat("atk_", 9.0, vec![5.0, 4.0]),
                good_substat("hp_", 5.0, vec![5.0]),
            ],
        );
        let mut imported = good_artifact(
            "plume",
            0,
            vec![
                good_substat("critRate_", 3.1, Vec::new()),
                good_substat("critDMG_", 6.2, Vec::new()),
                good_substat("atk_", 4.7, Vec::new()),
            ],
        );
        imported.location = Some(String::new());
        imported.lock = None;
        let mut pending = good_artifact(
            "flower",
            0,
            vec![
                good_substat("critRate_", 3.1, Vec::new()),
                good_substat("critDMG_", 6.2, Vec::new()),
                good_substat("atk_", 4.7, Vec::new()),
            ],
        );
        pending.unactivated_substats = vec![good_substat("eleMas", 16.32, Vec::new())];
        pending.location = None;
        pending.lock = Some(false);
        let duplicate = rolled.clone();

        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: vec![rolled, imported, pending, duplicate],
            materials: BTreeMap::new(),
        };
        save_captured_inventory(&temp, UID_A, &inventory, 1_760_000_000_000)?;
        let captured = latest_artifacts(&temp, UID_A)?.ok_or("missing latest artifacts")?;
        assert!(captured.snapshot_id > 0);
        assert_ne!(captured.captured_at, "");
        assert_eq!(captured.artifacts.len(), 4);
        let ids: BTreeSet<String> = captured
            .artifacts
            .iter()
            .map(|artifact| artifact.id.as_str().to_owned())
            .collect();
        assert_eq!(ids.len(), 4);
        assert!(ids.iter().all(|id| id.starts_with("artifact-")));
        assert!(ids.iter().any(|id| id.ends_with("-1")));

        let first = captured.artifacts.first().ok_or("missing first artifact")?;
        assert_eq!(first.set_key.as_str(), "GladiatorsFinale");
        assert_eq!(first.slot, SlotKey::Flower);
        assert_eq!((first.rarity, first.level), (5, 20));
        assert_eq!(first.main_stat, StatKey::Hp);
        assert_eq!(first.substats.len(), 4);
        assert_eq!(first.substats[0].key, StatKey::CritRate);
        assert_eq!(first.substats[0].value, 15.0);
        assert_eq!(first.substats[0].initial_value, Some(3.1));
        assert_eq!(first.substats[0].rolls, [3.1, 3.5, 3.1, 3.5]);
        assert_eq!(
            first.location.as_ref().map(CharacterKey::as_str),
            Some("HuTao")
        );
        assert!(first.locked);
        let state = first.upgrade_state();
        assert_eq!(state.initial_substat_count, 4);
        assert_eq!(state.upgrade_rolls_used, 5);
        assert_eq!(state.remaining_upgrade_rolls, 0);
        assert!(state.exact_rolls);

        let second = captured
            .artifacts
            .get(1)
            .ok_or("missing imported artifact")?;
        assert_eq!(second.slot, SlotKey::Plume);
        assert_eq!(second.main_stat, StatKey::Atk);
        assert_eq!(second.location, None);
        assert!(!second.locked);
        assert_eq!(second.substats[0].rolls.len(), 0);
        assert_eq!(second.substats[0].initial_value, None);
        let state = second.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert_eq!(
            (
                state.initial_substat_range.min,
                state.initial_substat_range.max
            ),
            (3, 3)
        );
        assert!(!state.exact_rolls);

        let third = captured
            .artifacts
            .get(2)
            .ok_or("missing pending artifact")?;
        assert_eq!(third.unactivated_substats.len(), 1);
        assert_eq!(third.unactivated_substats[0].key, StatKey::ElementalMastery);
        assert!(third.validate().is_ok());

        let by_id = artifacts_from_snapshot(&temp, UID_A, captured.snapshot_id)?;
        assert_eq!(by_id.len(), 4);
        assert!(latest_artifacts(&temp, UID_B)?.is_none());
        assert!(artifacts_from_snapshot(&temp, UID_B, captured.snapshot_id).is_err());
        assert!(artifacts_from_snapshot(&temp, UID_A, 999_999).is_err());

        temp.write(|tx| {
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version,
                      weapons_json, artifacts_json, coverage)
                 VALUES (?1, '2026-12-26T00:00:00+08:00', 9000000000000000000,
                         'Genshin-Go', 3, '[]',
                         '[{\"setKey\":\"GladiatorsFinale\",\"slotKey\":\"toe\",\"rarity\":5,
                            \"mainStatKey\":\"hp\",\"level\":0,\"substats\":[]}]', 2)",
                [UID_A],
            )?;
            Ok(())
        })?;
        assert!(latest_artifacts(&temp, UID_A).is_err());
        Ok(())
    }

    #[test]
    fn material_helpers_read_verified_keys_and_return_none_when_missing()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-artifact-materials", &[UID_A, UID_B])?;
        assert_eq!(
            latest_artifact_materials(&temp, UID_A)?,
            ArtifactMaterialQuantities::default()
        );

        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: BTreeMap::from([
                (SANCTIFYING_ELIXIR_KEY.into(), 4),
                (DUST_OF_ENLIGHTENMENT_KEY.into(), 2),
                (SANCTIFYING_ESSENCE_KEY.into(), 7),
                (SANCTIFYING_UNCTION_KEY.into(), 13),
                ("Mora".into(), 500),
            ]),
        };
        save_captured_inventory(&temp, UID_A, &inventory, 1_760_000_000_000)?;
        let quantities = latest_artifact_materials(&temp, UID_A)?;
        assert_eq!(quantities.sanctifying_elixir, Some(4));
        assert_eq!(quantities.dust_of_enlightenment, Some(2));
        assert_eq!(quantities.sanctifying_essence, Some(7));
        assert_eq!(quantities.sanctifying_unction, Some(13));
        for material in ArtifactMaterial::ALL {
            assert!(quantities.get(*material).is_some());
            assert_eq!(
                latest_artifact_material(&temp, UID_A, *material)?,
                quantities.get(*material)
            );
        }
        assert_eq!(
            latest_artifact_materials(&temp, UID_B)?,
            ArtifactMaterialQuantities::default()
        );

        let partial = artifact_material_quantities(&BTreeMap::from([("Mora".into(), 1)]));
        assert_eq!(partial, ArtifactMaterialQuantities::default());
        let deprecated =
            artifact_material_quantities(&BTreeMap::from([("SanctifyingEssence105004".into(), 9)]));
        assert_eq!(deprecated.sanctifying_essence, None);
        let legacy = artifact_material_quantities(&BTreeMap::from([(
            LEGACY_SANCTIFYING_ESSENCE_KEY.into(),
            5,
        )]));
        assert_eq!(legacy.sanctifying_essence, Some(5));
        let both = artifact_material_quantities(&BTreeMap::from([
            (SANCTIFYING_ESSENCE_KEY.into(), 3),
            (LEGACY_SANCTIFYING_ESSENCE_KEY.into(), 5),
        ]));
        assert_eq!(both.sanctifying_essence, Some(3));
        assert_eq!(
            ArtifactMaterial::SanctifyingElixir.display_name(),
            "祝圣之霜"
        );
        assert_eq!(
            ArtifactMaterial::DustOfEnlightenment.display_name(),
            "启圣之尘"
        );
        assert_eq!(
            ArtifactMaterial::SanctifyingEssence.display_name(),
            "祝圣精华"
        );
        assert_eq!(
            ArtifactMaterial::SanctifyingUnction.display_name(),
            "祝圣油膏"
        );
        Ok(())
    }

    #[test]
    fn bundled_catalog_validates_templates_and_material_key_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let encyclopedia = crate::encyclopedia::Data::parse(include_bytes!(
            "../../../assets/encyclopedia-v3.json"
        ))?;
        let targets = artifact_engine::templates::builtin_templates(encyclopedia.catalog())
            .map_err(|error| error.to_string())?;
        assert!(targets.len() >= 10);
        let material_keys: BTreeSet<&str> = encyclopedia
            .catalog()
            .materials
            .iter()
            .map(|material| material.key.as_str())
            .collect();
        for key in [
            SANCTIFYING_ELIXIR_KEY,
            DUST_OF_ENLIGHTENMENT_KEY,
            SANCTIFYING_ESSENCE_KEY,
            SANCTIFYING_UNCTION_KEY,
        ] {
            assert!(material_keys.contains(key), "encyclopedia lacks {key}");
        }
        assert!(!material_keys.contains(LEGACY_SANCTIFYING_ESSENCE_KEY));

        let game_data = crate::capture::game_data::GameData::parse(include_bytes!(
            "../../../assets/game-data-v2.json"
        ))?;
        let materials = &game_data.tables().materials;
        let key_of = |id: u32| {
            materials
                .get(&genshin_data::container::TableId::new(id))
                .map(String::as_str)
        };
        assert_eq!(key_of(105_005), Some(SANCTIFYING_ELIXIR_KEY));
        assert_eq!(key_of(105_006), Some(DUST_OF_ENLIGHTENMENT_KEY));
        assert_eq!(key_of(105_002), Some(SANCTIFYING_UNCTION_KEY));
        assert_eq!(key_of(105_003), Some(SANCTIFYING_ESSENCE_KEY));
        assert_eq!(key_of(105_004), Some("SanctifyingEssence105004"));
        Ok(())
    }
}
