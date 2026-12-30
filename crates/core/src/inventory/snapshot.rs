//! Single persisted artifact snapshot model and read seam.
//!
//! Every consumer of `inventory_snapshots.artifacts_json` decodes and projects
//! through this module so rarity, level, set, main stat, substat rolls and
//! initial values keep one wire interpretation and one stable identity rule.

use super::archive::Artifact;
use crate::local_db::{DbError, ReadTx};
use artifact_engine::{UpgradeState, upgrade_state_for};
use rusqlite::params;
use std::{collections::HashMap, fmt::Write as _, ops::Deref};

/// One artifact decoded from a persisted snapshot, with its stable local identity.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactSnapshotEntry {
    /// Stable identity derived from the artifact content because GOOD v3 has no instance GUID.
    pub instance_guid: String,
    /// Authoritative GOOD artifact payload.
    pub artifact: Artifact,
}

impl ArtifactSnapshotEntry {
    /// Wraps one decoded artifact with its stable snapshot identity.
    pub fn new(instance_guid: impl Into<String>, artifact: Artifact) -> Self {
        Self {
            instance_guid: instance_guid.into(),
            artifact,
        }
    }

    /// Consumes the entry and returns the underlying GOOD artifact payload.
    pub fn into_artifact(self) -> Artifact {
        self.artifact
    }

    /// Derives authoritative upgrade and initial-substat metadata.
    #[must_use]
    pub fn upgrade_state(&self) -> UpgradeState {
        artifact_upgrade_state(&self.artifact)
    }
}

impl Deref for ArtifactSnapshotEntry {
    type Target = Artifact;

    fn deref(&self) -> &Self::Target {
        &self.artifact
    }
}

impl AsRef<Artifact> for ArtifactSnapshotEntry {
    fn as_ref(&self) -> &Artifact {
        &self.artifact
    }
}

/// One complete decoded artifact snapshot read in a single transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactSnapshot {
    /// Snapshot row identity.
    pub snapshot_id: i64,
    /// Original capture timestamp.
    pub captured_at: String,
    /// Decoded artifacts with stable identities.
    pub artifacts: Vec<ArtifactSnapshotEntry>,
}

/// Decodes one persisted `artifacts_json` payload.
///
/// This is the only `serde_json` parse entry for saved artifact snapshots.
pub fn decode_artifacts_json(json: &str) -> Result<Vec<ArtifactSnapshotEntry>, String> {
    crate::test_metrics::record_json_decode();
    let raw: Vec<Artifact> = serde_json::from_str(json).map_err(|error| {
        format!(
            "无法读取已保存的圣遗物快照：{}",
            crate::player_error::json(&error)
        )
    })?;
    Ok(entries_from_artifacts(raw))
}

/// Projects decoded GOOD artifacts into canonical snapshot entries.
pub fn entries_from_artifacts(artifacts: Vec<Artifact>) -> Vec<ArtifactSnapshotEntry> {
    let identities = artifact_identities(&artifacts);
    artifacts
        .into_iter()
        .zip(identities)
        .map(|(artifact, instance_guid)| ArtifactSnapshotEntry::new(instance_guid, artifact))
        .collect()
}

/// Returns one stable content identity per artifact, suffixing exact duplicates
/// by occurrence so every row keeps a unique local identifier.
pub(crate) fn artifact_identities(artifacts: &[Artifact]) -> Vec<String> {
    let mut occurrences: HashMap<String, usize> = HashMap::new();
    artifacts
        .iter()
        .map(|artifact| {
            let base = artifact_identity(artifact);
            let occurrence = occurrences.entry(base.clone()).or_insert(0);
            let instance_guid = if *occurrence == 0 {
                base
            } else {
                format!("{base}-{occurrence}")
            };
            *occurrence += 1;
            instance_guid
        })
        .collect()
}

/// Hashes the artifact content into a stable identity because GOOD v3 has no instance GUID.
fn artifact_identity(artifact: &Artifact) -> String {
    let mut canonical = format!(
        "{}|{}|{}|{}|{}",
        artifact.set_key,
        artifact.slot_key,
        artifact.rarity,
        artifact.level,
        artifact.main_stat_key
    );
    for stat in artifact
        .substats
        .iter()
        .chain(&artifact.unactivated_substats)
    {
        let _ = write!(canonical, "|{}={}", stat.key, stat.value.to_bits());
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in canonical.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("artifact-{hash:016x}")
}

/// Returns the authoritative upgrade state for one GOOD snapshot artifact.
#[must_use]
pub fn artifact_upgrade_state(artifact: &Artifact) -> UpgradeState {
    let roll_counts = if !artifact.substats.is_empty()
        && artifact.substats.iter().all(|stat| !stat.rolls.is_empty())
    {
        Some(
            artifact
                .substats
                .iter()
                .map(|stat| u32::try_from(stat.rolls.len()).unwrap_or(u32::MAX))
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    upgrade_state_for(
        artifact.rarity,
        artifact.level,
        artifact.substats.len(),
        roll_counts.as_deref(),
    )
}

/// Returns the exact initial substat count when every active substat has rolls.
#[must_use]
pub fn exact_initial_substat_count(artifact: &Artifact) -> Option<u8> {
    let state = artifact_upgrade_state(artifact);
    state.exact_rolls.then_some(state.initial_substat_count)
}

/// Reads one saved artifact snapshot by row identity within the caller transaction.
pub fn snapshot_by_id(
    tx: &ReadTx<'_>,
    uid: &str,
    snapshot_id: i64,
) -> Result<Option<ArtifactSnapshot>, DbError> {
    let Some((captured_at, json)) = tx.query_optional(
        "SELECT captured_at, artifacts_json FROM inventory_snapshots
         WHERE id = ?1 AND uid = ?2",
        params![snapshot_id, uid],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?
    else {
        return Ok(None);
    };
    let artifacts = decode_artifacts_json(&json).map_err(DbError::from)?;
    Ok(Some(ArtifactSnapshot {
        snapshot_id,
        captured_at,
        artifacts,
    }))
}

/// Reads one required saved artifact snapshot by row identity.
pub fn require_snapshot(
    tx: &ReadTx<'_>,
    uid: &str,
    snapshot_id: i64,
) -> Result<ArtifactSnapshot, DbError> {
    snapshot_by_id(tx, uid, snapshot_id)?.ok_or_else(|| DbError::from("未找到指定背包快照"))
}

/// Reads the latest artifact-covering snapshot for `uid` within the caller transaction.
pub fn latest(tx: &ReadTx<'_>, uid: &str) -> Result<Option<ArtifactSnapshot>, DbError> {
    let Some((snapshot_id, captured_at, json)) = tx.query_optional(
        "SELECT id, captured_at, artifacts_json FROM inventory_snapshots
         WHERE uid = ?1 AND (coverage & ?2) <> 0
         ORDER BY captured_nanos DESC LIMIT 1",
        params![uid, super::ARTIFACTS],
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
    let artifacts = decode_artifacts_json(&json).map_err(DbError::from)?;
    Ok(Some(ArtifactSnapshot {
        snapshot_id,
        captured_at,
        artifacts,
    }))
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    reason = "snapshot seam tests fail fast with explicit fixtures"
)]
mod tests {
    use super::*;
    use crate::inventory::archive::Substat;
    use std::collections::BTreeMap;

    fn artifact(substats: Vec<Substat>) -> Artifact {
        Artifact {
            set_key: "GladiatorsFinale".into(),
            slot_key: "flower".into(),
            rarity: 5,
            main_stat_key: "hp".into(),
            level: 20,
            substats,
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(true),
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn decoder_keeps_rarity_level_rolls_initial_values_and_stable_duplicate_identity() {
        let substat = |key: &str, value: f64, rolls: Vec<f64>| Substat {
            key: key.into(),
            value,
            initial_value: rolls.first().copied(),
            rolls,
            extra: BTreeMap::new(),
        };
        let json = serde_json::to_string(&vec![
            artifact(vec![
                substat("critRate_", 15.6, vec![3.9, 3.9, 3.9, 3.9]),
                substat("critDMG_", 14.0, vec![7.0, 7.0]),
                substat("atk_", 9.0, vec![4.5, 4.5]),
                substat("hp_", 5.0, vec![5.0]),
            ]),
            artifact(Vec::new()),
            artifact(Vec::new()),
        ])
        .expect("encode snapshot");
        let entries = decode_artifacts_json(&json).expect("decode snapshot");
        assert_eq!(entries.len(), 3);
        assert_eq!((entries[0].rarity, entries[0].level), (5, 20));
        assert_eq!(entries[0].set_key, "GladiatorsFinale");
        assert_eq!(entries[0].main_stat_key, "hp");
        assert_eq!(entries[0].substats[0].value, 15.6);
        assert_eq!(entries[0].substats[0].initial_value, Some(3.9));
        assert_eq!(entries[0].substats[0].rolls, [3.9, 3.9, 3.9, 3.9]);
        assert_eq!(exact_initial_substat_count(&entries[0].artifact), Some(4));
        assert_eq!(
            entries[1].instance_guid,
            entries[2]
                .instance_guid
                .strip_suffix("-1")
                .expect("duplicate identity suffix")
        );
        assert_ne!(entries[1].instance_guid, entries[2].instance_guid);
        assert!(
            decode_artifacts_json("{")
                .expect_err("invalid JSON")
                .contains("无法读取已保存的圣遗物快照")
        );
    }

    #[test]
    fn upgrade_state_matches_engine_authority_for_missing_rolls() {
        let entry = ArtifactSnapshotEntry::new("artifact-x", artifact(Vec::new()));
        let state = entry.upgrade_state();
        assert_eq!(state.initial_substat_count, 3);
        assert!(!state.exact_rolls);
        assert_eq!(state.initial_substat_range.min, 3);
        assert_eq!(state.initial_substat_range.max, 4);
        assert_eq!(exact_initial_substat_count(&entry.artifact), None);
    }
}
