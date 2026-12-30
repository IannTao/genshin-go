//! Keeps captured categories in the existing per-UID stores.
//!
//! Every category is written directly via typed domain storage interfaces.

use std::collections::{BTreeMap, BTreeSet};

use super::super::pipeline::{AchievementCapture, Export, Received, export};
use crate::{
    achievements,
    inventory::{
        self,
        archive::{Artifact, Inventory, Substat, Weapon},
    },
    profile::Profile,
    role_data::RoleDataChanges,
};
use genshin_go_core::{local_db::LocalDb, roster};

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

struct InventorySnapshot {
    weapons: Vec<export::Weapon>,
    artifacts: Vec<export::Artifact>,
    materials: BTreeMap<String, u32>,
}

impl InventorySnapshot {
    fn matches(&self, export: &Export) -> bool {
        self.weapons == export.weapons
            && self.artifacts == export.artifacts
            && self.materials == export.materials
    }
}

/// Writes captured categories while skipping repeated identical content.
pub(super) struct Saver {
    db: LocalDb,
    started: i64,
    uid: Option<String>,
    last_characters: Option<Vec<export::Character>>,
    last_inventory: Option<InventorySnapshot>,
    last_achievements: Option<Vec<u32>>,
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
            last_characters: None,
            last_inventory: None,
            last_achievements: None,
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
    /// A different login UID starts from a clean snapshot cache so identical
    /// content is still written to that UID's own records.
    pub(super) fn save(
        &mut self,
        export: &Export,
        received: Received,
        uid: &str,
    ) -> Result<Saved, String> {
        if self.uid.as_deref() != Some(uid) {
            self.uid = Some(uid.to_owned());
            self.last_characters = None;
            self.last_inventory = None;
            self.last_achievements = None;
            self.updated.clear();
            self.achievement_scan = 0;
            self.captured.clear();
            self.counts = Counts::default();
        }
        let mut saved = Saved::default();
        self.save_characters(&export.characters, received, uid, &mut saved)?;
        self.save_inventory(export, received, uid, &mut saved)?;
        self.save_achievements(
            &export.achievements,
            received,
            export.achievement_capture,
            uid,
            &mut saved,
        )?;
        Ok(saved)
    }

    fn save_characters(
        &mut self,
        characters: &[export::Character],
        received: Received,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.characters || self.last_characters.as_deref() == Some(characters) {
            return Ok(());
        }
        let mapped: Vec<roster::Character> = characters
            .iter()
            .map(|character| roster::Character {
                guid: None,
                config_id: None,
                key: character.key.clone(),
                element: None,
                level: character.level,
                ascension: character.ascension,
                constellation: character.constellation,
                talent: roster::Talent {
                    auto: character.talent.auto,
                    skill: character.talent.skill,
                    burst: character.talent.burst,
                },
            })
            .collect();
        let received_ms = super::now_ms()?;
        if let Some(profile) =
            roster::save_captured(&self.db, uid, &mapped, self.started, received_ms)?
        {
            saved.profile = Some(profile);
        }
        saved.changes.roster = true;
        self.counts.characters = mapped.len();
        self.last_characters = Some(characters.to_vec());
        self.updated.insert(Category::Characters, received_ms);
        Ok(())
    }

    fn save_inventory(
        &mut self,
        export: &Export,
        received: Received,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.items {
            return Ok(());
        }
        if self
            .last_inventory
            .as_ref()
            .is_some_and(|snapshot| snapshot.matches(export))
        {
            return Ok(());
        }
        if export.weapons.is_empty() && export.artifacts.is_empty() && export.materials.is_empty() {
            return Ok(());
        }
        // Two batches can be recognized within the same millisecond; a strictly
        // increasing capture time keeps the inventory write from colliding with
        // the previous snapshot.
        let received_ms = super::now_ms()?.max(self.last_inventory_ms + 1);
        self.last_inventory_ms = received_ms;
        let captured = to_inventory(export);
        let (profile, weapons_count, artifacts_count) =
            inventory::save_captured_inventory(&self.db, uid, &captured, received_ms)?;
        if !export.weapons.is_empty() {
            self.counts.weapons = weapons_count;
            self.updated.insert(Category::Weapons, received_ms);
        }
        if !export.artifacts.is_empty() {
            self.counts.artifacts = artifacts_count;
            self.updated.insert(Category::Artifacts, received_ms);
        }
        saved.changes.inventory = true;
        saved.profile = Some(profile);
        // The three arrays share one snapshot cache; a later batch that adds
        // a missing category produces a different tuple and is saved again.
        self.last_inventory = Some(InventorySnapshot {
            weapons: export.weapons.clone(),
            artifacts: export.artifacts.clone(),
            materials: export.materials.clone(),
        });
        Ok(())
    }

    fn save_achievements(
        &mut self,
        ids: &[u32],
        received: Received,
        capture: AchievementCapture,
        uid: &str,
        saved: &mut Saved,
    ) -> Result<(), String> {
        if !received.achievements {
            return Ok(());
        }
        // A new complete scan must be applied even when its content matches the
        // previous scan, so manual edits between the two scans are corrected.
        // Repeated saves of the same scan are skipped to keep edits made after
        // that scan intact.
        let new_scan = capture.complete && capture.scan > self.achievement_scan;
        if self.last_achievements.as_deref() == Some(ids) && !new_scan {
            return Ok(());
        }
        let received_ms = super::now_ms()?;
        let (profile, _) = if new_scan {
            self.achievement_scan = capture.scan;
            self.captured = ids.iter().copied().collect();
            achievements::store::save_captured_snapshot(&self.db, uid, ids)?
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
        self.last_achievements = Some(ids.to_vec());
        self.updated.insert(Category::Achievements, received_ms);
        Ok(())
    }
}

fn to_inventory(export: &Export) -> Inventory {
    Inventory {
        weapons: export
            .weapons
            .iter()
            .map(|weapon| Weapon {
                key: weapon.key.clone(),
                level: weapon.level,
                ascension: weapon.ascension,
                refinement: weapon.refinement,
                location: Some(weapon.location.clone()),
                lock: Some(weapon.lock),
                extra: BTreeMap::new(),
            })
            .collect(),
        artifacts: export
            .artifacts
            .iter()
            .map(|artifact| Artifact {
                set_key: artifact.set_key.clone(),
                slot_key: artifact.slot_key.clone(),
                rarity: artifact.rarity,
                main_stat_key: artifact.main_stat_key.clone(),
                level: artifact.level,
                substats: map_substats(&artifact.substats),
                unactivated_substats: map_substats(&artifact.unactivated_substats),
                location: Some(artifact.location.clone()),
                lock: Some(artifact.lock),
                extra: BTreeMap::new(),
            })
            .collect(),
        materials: export.materials.clone(),
    }
}

fn map_substats(substats: &[export::Substat]) -> Vec<Substat> {
    substats
        .iter()
        .map(|stat| Substat {
            key: stat.key.clone(),
            value: stat.value,
            initial_value: Some(stat.initial_value),
            rolls: stat.rolls.clone(),
            extra: BTreeMap::new(),
        })
        .collect()
}
