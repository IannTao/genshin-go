//! Keeps captured categories in the existing per-UID stores.
//!
//! Every category is written through the same tables the external scanner and
//! manual imports use, so browsing sees one dataset with no schema change.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::super::pipeline::{AchievementCapture, Export, Received};
use crate::{
    achievements, inventory, local_db::LocalDb, profile::Profile, role_data::RoleDataChanges,
    scanner,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Category {
    Characters,
    Weapons,
    Artifacts,
    Achievements,
}

impl Category {
    pub(super) const ALL: [Self; 4] = [
        Self::Characters,
        Self::Weapons,
        Self::Artifacts,
        Self::Achievements,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Characters => "角色",
            Self::Weapons => "武器",
            Self::Artifacts => "圣遗物",
            Self::Achievements => "成就",
        }
    }
}

/// One snapshot of the per-category counts kept by the current sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub(super) characters: usize,
    pub(super) weapons: usize,
    pub(super) artifacts: usize,
    pub(super) achievements: usize,
}

/// What one save pass changed.
#[derive(Default)]
pub(super) struct Saved {
    pub(super) profile: Option<Profile>,
    pub(super) changes: RoleDataChanges,
}

/// Writes captured categories while skipping repeated identical content.
pub(super) struct Saver {
    db: LocalDb,
    started: i64,
    uid: Option<String>,
    signatures: BTreeMap<Category, String>,
    inventory_signature: Option<String>,
    updated: BTreeMap<Category, i64>,
    achievement_scan: u64,
    captured: BTreeSet<u32>,
    last_inventory_ms: i64,
    counts: Counts,
}

impl Saver {
    pub(super) fn new(db: LocalDb, started: i64) -> Self {
        Self {
            db,
            started,
            uid: None,
            signatures: BTreeMap::new(),
            inventory_signature: None,
            updated: BTreeMap::new(),
            achievement_scan: 0,
            captured: BTreeSet::new(),
            last_inventory_ms: 0,
            counts: Counts::default(),
        }
    }

    pub(super) const fn counts(&self) -> Counts {
        self.counts
    }

    /// Returns the last save time for each category saved in this sync.
    pub(super) fn updated(&self) -> impl Iterator<Item = (Category, i64)> + '_ {
        Category::ALL
            .into_iter()
            .filter_map(|category| self.updated.get(&category).map(|time| (category, *time)))
    }

    /// Saves every received category whose content changed since the last pass.
    ///
    /// A different login UID starts from a clean signature set so identical
    /// content is still written to that UID's own records.
    pub(super) fn save(
        &mut self,
        export: &Export,
        received: Received,
        uid: &str,
    ) -> Result<Saved, String> {
        if self.uid.as_deref() != Some(uid) {
            self.uid = Some(uid.to_owned());
            self.signatures.clear();
            self.inventory_signature = None;
            self.updated.clear();
            self.achievement_scan = 0;
            self.captured.clear();
            self.counts = Counts::default();
        }
        let document = serde_json::to_value(export)
            .map_err(|error| format!("无法编码内置抓包结果：{error}"))?;
        let mut saved = Saved::default();
        self.save_characters(&document, received, uid, &mut saved)?;
        self.save_inventory(&document, received, uid, &mut saved)?;
        self.save_achievements(
            &document,
            received,
            export.achievement_capture,
            uid,
            &mut saved,
        )?;
        Ok(saved)
    }

    fn save_characters(
        &mut self,
        document: &Value,
        received: Received,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.characters {
            return Ok(());
        }
        let characters = &document["characters"];
        if !self.changed(Category::Characters, characters) {
            return Ok(());
        }
        let received_ms = crate::scanner::now_ms()?;
        if let Some(profile) =
            scanner::save_captured_roster(&self.db, uid, characters, self.started, received_ms)?
        {
            saved.profile = Some(profile);
        }
        saved.changes.roster = true;
        self.counts.characters = characters.as_array().map_or(0, Vec::len);
        self.remember(Category::Characters, characters, received_ms);
        Ok(())
    }

    fn save_inventory(
        &mut self,
        document: &Value,
        received: Received,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.items {
            return Ok(());
        }
        let weapons = &document["weapons"];
        let artifacts = &document["artifacts"];
        let materials = &document["materials"];
        let signature = format!("{weapons}|{artifacts}|{materials}");
        if self.inventory_signature.as_ref() == Some(&signature) {
            return Ok(());
        }
        if is_empty(weapons) && is_empty(artifacts) && is_empty_materials(materials) {
            return Ok(());
        }
        // Two batches can be recognized within the same millisecond; a strictly
        // increasing capture time keeps the inventory write from colliding with
        // the previous snapshot.
        let received_ms = crate::scanner::now_ms()?.max(self.last_inventory_ms + 1);
        self.last_inventory_ms = received_ms;
        let (profile, weapons_count, artifacts_count) = inventory::save_captured_inventory(
            &self.db,
            uid,
            weapons,
            artifacts,
            materials,
            received_ms,
        )?;
        if !is_empty(weapons) {
            self.counts.weapons = weapons_count;
            self.updated.insert(Category::Weapons, received_ms);
        }
        if !is_empty(artifacts) {
            self.counts.artifacts = artifacts_count;
            self.updated.insert(Category::Artifacts, received_ms);
        }
        saved.changes.inventory = true;
        saved.profile = Some(profile);
        // The three arrays share one snapshot signature; a later batch that adds
        // a missing category produces a different signature and is saved again.
        self.inventory_signature = Some(signature);
        Ok(())
    }

    fn save_achievements(
        &mut self,
        document: &Value,
        received: Received,
        capture: AchievementCapture,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.achievements {
            return Ok(());
        }
        let achievements = &document["achievements"];
        // A new complete scan must be applied even when its content matches the
        // previous scan, so manual edits between the two scans are corrected.
        // Repeated saves of the same scan are skipped to keep edits made after
        // that scan intact.
        let new_scan = capture.complete && capture.scan > self.achievement_scan;
        if !self.changed(Category::Achievements, achievements) && !new_scan {
            return Ok(());
        }
        let ids: Vec<u32> = serde_json::from_value(achievements.clone())
            .map_err(|error| format!("内置抓包成就记录无效：{error}"))?;
        let received_ms = crate::scanner::now_ms()?;
        let (profile, _) = if new_scan {
            self.achievement_scan = capture.scan;
            self.captured = ids.iter().copied().collect();
            achievements::store::save_captured_snapshot(&self.db, uid, &ids)?
        } else {
            let fresh: Vec<u32> = ids
                .iter()
                .copied()
                .filter(|id| !self.captured.contains(id))
                .collect();
            self.captured.extend(fresh.iter().copied());
            achievements::store::save_captured_completions(&self.db, uid, &fresh)?
        };
        saved.profile = Some(profile);
        saved.changes.achievements = true;
        self.counts.achievements = ids.len();
        self.remember(Category::Achievements, achievements, received_ms);
        Ok(())
    }

    fn changed(&self, category: Category, value: &Value) -> bool {
        self.signatures
            .get(&category)
            .is_none_or(|signature| signature != &value.to_string())
    }

    fn remember(&mut self, category: Category, value: &Value, at: i64) {
        self.signatures.insert(category, value.to_string());
        self.updated.insert(category, at);
    }
}

fn is_empty(value: &Value) -> bool {
    value.as_array().is_none_or(Vec::is_empty)
}

fn is_empty_materials(value: &Value) -> bool {
    value.as_object().is_none_or(serde_json::Map::is_empty)
}
