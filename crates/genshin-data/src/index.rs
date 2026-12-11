//! Runtime indexes over one loaded game resource pack.
//!
//! [`GameDataIndex::build`] consumes one [`IndexSource`] of plain records, so
//! the builder never depends on a concrete container or entity model. Every
//! lookup index is built once and answered through ordered maps:
//!
//! - GOOD key ↔ internal ID for characters, weapons, artifact sets, and
//!   materials (`O(log n)` per direction);
//! - achievement stage ID → achievement and its reverse (`O(log n)`);
//! - material → the characters, weapons, and talents that consume it
//!   (`O(log n)`);
//! - player-facing Simplified Chinese search over names, skill names,
//!   constellation names, and extra display terms (`O(log n + matches)`).
//!
//! The Chinese search index normalizes every term to Han characters only, so
//! GOOD keys and internal IDs can never become player-searchable keywords.
//! Exact business lookups by key or ID live on the separate typed methods.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::error::DataError;
use crate::keys::{ArtifactSetKey, CharacterKey, InternalId, MaterialKey, WeaponKey};

/// Category of one indexed entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityKind {
    /// Playable character.
    Character,
    /// Weapon.
    Weapon,
    /// Artifact set.
    ArtifactSet,
    /// Material.
    Material,
    /// Achievement.
    Achievement,
    /// Achievement group.
    AchievementGroup,
    /// Domain.
    Domain,
    /// Enemy.
    Enemy,
    /// Food.
    Food,
    /// Crafting recipe.
    Craft,
}

/// Stable reference to one indexed entity.
///
/// Internal IDs are only unique inside a category, so the kind travels with
/// the ID whenever a reference leaves a typed index or search result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityRef {
    kind: EntityKind,
    id: InternalId,
}

impl EntityRef {
    /// Creates one typed reference from a category and its internal ID.
    #[must_use]
    pub const fn new(kind: EntityKind, id: InternalId) -> Self {
        Self { kind, id }
    }

    /// Returns the referenced category.
    #[must_use]
    pub const fn kind(self) -> EntityKind {
        self.kind
    }

    /// Returns the internal ID inside the referenced category.
    #[must_use]
    pub const fn id(self) -> InternalId {
        self.id
    }
}

/// One keyed entity exposed to the index builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedRecord<K> {
    /// GOOD key alias of the entity.
    pub key: K,
    /// Stable in-game integer ID.
    pub id: InternalId,
    /// Simplified Chinese display name.
    pub name: String,
}

impl<K> KeyedRecord<K> {
    /// Creates one keyed record from its alias, internal ID, and display name.
    #[must_use]
    pub fn new(key: K, id: InternalId, name: impl Into<String>) -> Self {
        Self {
            key,
            id,
            name: name.into(),
        }
    }
}

/// One character exposed to the index builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterRecord {
    /// Canonical GOOD character key alias.
    pub key: CharacterKey,
    /// Stable in-game character ID.
    pub id: InternalId,
    /// Simplified Chinese character name.
    pub name: String,
    /// Additional GOOD aliases that resolve to the same character.
    ///
    /// The Traveler is exported under one key per element (`TravelerAnemo`,
    /// `TravelerPyro`, ...), so the element keys travel here while the
    /// canonical key stays the unified equipment key (`Traveler`).
    pub aliases: Vec<CharacterKey>,
    /// Simplified Chinese talent and skill names owned by the character.
    pub skill_names: Vec<String>,
    /// Simplified Chinese constellation names owned by the character.
    pub constellation_names: Vec<String>,
}

impl CharacterRecord {
    /// Creates one character record without aliases, skills, or constellations.
    #[must_use]
    pub fn new(key: CharacterKey, id: InternalId, name: impl Into<String>) -> Self {
        Self {
            key,
            id,
            name: name.into(),
            aliases: Vec::new(),
            skill_names: Vec::new(),
            constellation_names: Vec::new(),
        }
    }

    /// Adds extra GOOD aliases that resolve to this character.
    #[must_use]
    pub fn with_aliases(mut self, aliases: Vec<CharacterKey>) -> Self {
        self.aliases = aliases;
        self
    }
}

/// One achievement exposed to the index builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AchievementRecord {
    /// Stable in-game achievement ID.
    pub id: InternalId,
    /// Simplified Chinese achievement name.
    pub name: String,
    /// Stage IDs belonging to the achievement.
    pub stage_ids: Vec<u32>,
}

impl AchievementRecord {
    /// Creates one achievement record with its stage IDs.
    #[must_use]
    pub fn new(id: InternalId, name: impl Into<String>, stage_ids: Vec<u32>) -> Self {
        Self {
            id,
            name: name.into(),
            stage_ids,
        }
    }
}

/// Kind of growth consumption that uses a material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MaterialUsage {
    /// Character level ascension.
    CharacterAscension,
    /// Character talent upgrade.
    CharacterTalent,
    /// Weapon level ascension.
    WeaponAscension,
}

/// One entity and growth step that consumes a material.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MaterialConsumer {
    /// Consuming character or weapon.
    pub entity: EntityRef,
    /// Growth step that spends the material.
    pub usage: MaterialUsage,
}

impl MaterialConsumer {
    /// Creates one material consumer.
    #[must_use]
    pub const fn new(entity: EntityRef, usage: MaterialUsage) -> Self {
        Self { entity, usage }
    }
}

/// One material-to-consumer edge exposed to the index builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialUsageRecord {
    /// Material that is consumed.
    pub material: MaterialKey,
    /// Character or weapon that consumes it.
    pub consumer: MaterialConsumer,
}

impl MaterialUsageRecord {
    /// Creates one material usage edge.
    #[must_use]
    pub const fn new(material: MaterialKey, consumer: MaterialConsumer) -> Self {
        Self { material, consumer }
    }
}

/// One player-facing search term exposed to the index builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchTermRecord {
    /// Entity the term locates.
    pub target: EntityRef,
    /// Simplified Chinese text; non-Han characters are ignored.
    pub text: String,
}

impl SearchTermRecord {
    /// Creates one extra search term.
    #[must_use]
    pub fn new(target: EntityRef, text: impl Into<String>) -> Self {
        Self {
            target,
            text: text.into(),
        }
    }
}

/// Plain entity collections accepted by [`GameDataIndex::build`].
///
/// The builder reads only this struct, so it stays independent of the pack
/// container and of the strong entity model that later fills these records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexSource {
    /// Characters with their skills and constellations.
    pub characters: Vec<CharacterRecord>,
    /// Weapons.
    pub weapons: Vec<KeyedRecord<WeaponKey>>,
    /// Artifact sets.
    pub artifact_sets: Vec<KeyedRecord<ArtifactSetKey>>,
    /// Materials.
    pub materials: Vec<KeyedRecord<MaterialKey>>,
    /// Achievements and their stage IDs.
    pub achievements: Vec<AchievementRecord>,
    /// Material consumption edges.
    pub material_usages: Vec<MaterialUsageRecord>,
    /// Extra player-facing terms beyond names, skills, and constellations.
    pub search_terms: Vec<SearchTermRecord>,
}

/// Indexed aliases and internal IDs for one entity category.
#[derive(Clone, Debug)]
struct KeyIndex<K> {
    by_key: BTreeMap<K, InternalId>,
    by_id: BTreeMap<InternalId, K>,
}

impl<K> Default for KeyIndex<K> {
    fn default() -> Self {
        Self {
            by_key: BTreeMap::new(),
            by_id: BTreeMap::new(),
        }
    }
}

impl<K: Clone + Ord + fmt::Display> KeyIndex<K> {
    fn insert(&mut self, kind: &'static str, key: K, id: InternalId) -> Result<(), DataError> {
        if self.by_id.contains_key(&id) {
            return Err(DataError::DuplicateInternalId { kind, id: id.get() });
        }
        if self.by_key.contains_key(&key) {
            return Err(DataError::DuplicateGoodKey {
                kind,
                key: key.to_string(),
            });
        }
        self.by_key.insert(key.clone(), id);
        self.by_id.insert(id, key);
        Ok(())
    }

    fn insert_alias(
        &mut self,
        kind: &'static str,
        key: K,
        id: InternalId,
    ) -> Result<(), DataError> {
        if self.by_key.contains_key(&key) {
            return Err(DataError::DuplicateGoodKey {
                kind,
                key: key.to_string(),
            });
        }
        self.by_key.insert(key, id);
        Ok(())
    }

    fn id_for(&self, key: &K) -> Option<InternalId> {
        self.by_key.get(key).copied()
    }

    fn key_for(&self, id: InternalId) -> Option<&K> {
        self.by_id.get(&id)
    }
}

/// Suffix index over normalized Han-only search terms.
#[derive(Clone, Debug, Default)]
struct ChineseSearchIndex {
    suffixes: BTreeMap<String, BTreeSet<EntityRef>>,
}

impl ChineseSearchIndex {
    fn add(&mut self, text: &str, target: EntityRef) {
        let normalized = normalize_zh(text);
        if normalized.is_empty() {
            return;
        }
        for (start, _) in normalized.char_indices() {
            self.suffixes
                .entry(normalized[start..].to_owned())
                .or_default()
                .insert(target);
        }
    }

    fn search(&self, query: &str) -> Vec<EntityRef> {
        let normalized = normalize_zh(query);
        if normalized.is_empty() {
            return Vec::new();
        }
        let mut matches = BTreeSet::new();
        for (suffix, targets) in self.suffixes.range(normalized.clone()..) {
            if !suffix.starts_with(&normalized) {
                break;
            }
            matches.extend(targets.iter().copied());
        }
        matches.into_iter().collect()
    }
}

/// Runtime index set built once over one loaded game resource pack.
#[derive(Clone, Debug, Default)]
pub struct GameDataIndex {
    characters: KeyIndex<CharacterKey>,
    weapons: KeyIndex<WeaponKey>,
    artifact_sets: KeyIndex<ArtifactSetKey>,
    materials: KeyIndex<MaterialKey>,
    stage_owners: BTreeMap<u32, InternalId>,
    achievement_stages: BTreeMap<InternalId, BTreeSet<u32>>,
    material_reverse: BTreeMap<InternalId, BTreeSet<MaterialConsumer>>,
    search: ChineseSearchIndex,
}

impl GameDataIndex {
    /// Builds every index from one plain entity collection.
    pub fn build(source: &IndexSource) -> Result<Self, DataError> {
        let mut index = Self::default();

        for character in &source.characters {
            let reference = EntityRef::new(EntityKind::Character, character.id);
            index
                .characters
                .insert("CharacterKey", character.key.clone(), character.id)?;
            for alias in &character.aliases {
                index
                    .characters
                    .insert_alias("CharacterKey", alias.clone(), character.id)?;
            }
            index.search.add(&character.name, reference);
            for skill in &character.skill_names {
                index.search.add(skill, reference);
            }
            for constellation in &character.constellation_names {
                index.search.add(constellation, reference);
            }
        }

        for weapon in &source.weapons {
            index
                .weapons
                .insert("WeaponKey", weapon.key.clone(), weapon.id)?;
            index
                .search
                .add(&weapon.name, EntityRef::new(EntityKind::Weapon, weapon.id));
        }

        for artifact_set in &source.artifact_sets {
            index.artifact_sets.insert(
                "ArtifactSetKey",
                artifact_set.key.clone(),
                artifact_set.id,
            )?;
            index.search.add(
                &artifact_set.name,
                EntityRef::new(EntityKind::ArtifactSet, artifact_set.id),
            );
        }

        for material in &source.materials {
            index
                .materials
                .insert("MaterialKey", material.key.clone(), material.id)?;
            index.search.add(
                &material.name,
                EntityRef::new(EntityKind::Material, material.id),
            );
        }

        for achievement in &source.achievements {
            if index.achievement_stages.contains_key(&achievement.id) {
                return Err(DataError::DuplicateInternalId {
                    kind: "Achievement",
                    id: achievement.id.get(),
                });
            }
            let mut stages = BTreeSet::new();
            for stage_id in &achievement.stage_ids {
                if index
                    .stage_owners
                    .insert(*stage_id, achievement.id)
                    .is_some()
                {
                    return Err(DataError::DuplicateStageId { id: *stage_id });
                }
                stages.insert(*stage_id);
            }
            index.achievement_stages.insert(achievement.id, stages);
            index.search.add(
                &achievement.name,
                EntityRef::new(EntityKind::Achievement, achievement.id),
            );
        }

        for usage in &source.material_usages {
            let material_id = index
                .materials
                .id_for(&usage.material)
                .ok_or_else(|| unknown_key("MaterialKey", usage.material.as_str()))?;
            index
                .material_reverse
                .entry(material_id)
                .or_default()
                .insert(usage.consumer.clone());
        }

        for term in &source.search_terms {
            index.search.add(&term.text, term.target);
        }

        Ok(index)
    }

    /// Resolves a raw character alias against the loaded catalog.
    pub fn resolve_character_key(&self, raw: &str) -> Result<CharacterKey, DataError> {
        resolve_key("CharacterKey", raw, CharacterKey::from_key, |key| {
            self.characters.id_for(key).is_some()
        })
    }

    /// Resolves a raw weapon alias against the loaded catalog.
    pub fn resolve_weapon_key(&self, raw: &str) -> Result<WeaponKey, DataError> {
        resolve_key("WeaponKey", raw, WeaponKey::from_key, |key| {
            self.weapons.id_for(key).is_some()
        })
    }

    /// Resolves a raw artifact set alias against the loaded catalog.
    pub fn resolve_artifact_set_key(&self, raw: &str) -> Result<ArtifactSetKey, DataError> {
        resolve_key("ArtifactSetKey", raw, ArtifactSetKey::from_key, |key| {
            self.artifact_sets.id_for(key).is_some()
        })
    }

    /// Resolves a raw material alias against the loaded catalog.
    pub fn resolve_material_key(&self, raw: &str) -> Result<MaterialKey, DataError> {
        resolve_key("MaterialKey", raw, MaterialKey::from_key, |key| {
            self.materials.id_for(key).is_some()
        })
    }

    /// Returns the internal ID of one character key.
    #[must_use]
    pub fn character_id(&self, key: &CharacterKey) -> Option<InternalId> {
        self.characters.id_for(key)
    }

    /// Returns the character key of one internal ID.
    #[must_use]
    pub fn character_key(&self, id: InternalId) -> Option<&CharacterKey> {
        self.characters.key_for(id)
    }

    /// Returns the internal ID of one weapon key.
    #[must_use]
    pub fn weapon_id(&self, key: &WeaponKey) -> Option<InternalId> {
        self.weapons.id_for(key)
    }

    /// Returns the weapon key of one internal ID.
    #[must_use]
    pub fn weapon_key(&self, id: InternalId) -> Option<&WeaponKey> {
        self.weapons.key_for(id)
    }

    /// Returns the internal ID of one artifact set key.
    #[must_use]
    pub fn artifact_set_id(&self, key: &ArtifactSetKey) -> Option<InternalId> {
        self.artifact_sets.id_for(key)
    }

    /// Returns the artifact set key of one internal ID.
    #[must_use]
    pub fn artifact_set_key(&self, id: InternalId) -> Option<&ArtifactSetKey> {
        self.artifact_sets.key_for(id)
    }

    /// Returns the internal ID of one material key.
    #[must_use]
    pub fn material_id(&self, key: &MaterialKey) -> Option<InternalId> {
        self.materials.id_for(key)
    }

    /// Returns the material key of one internal ID.
    #[must_use]
    pub fn material_key(&self, id: InternalId) -> Option<&MaterialKey> {
        self.materials.key_for(id)
    }

    /// Returns the achievement that owns one stage ID.
    #[must_use]
    pub fn achievement_for_stage(&self, stage_id: u32) -> Option<InternalId> {
        self.stage_owners.get(&stage_id).copied()
    }

    /// Returns every stage ID owned by one achievement.
    #[must_use]
    pub fn achievement_stages(&self, achievement_id: InternalId) -> Option<&BTreeSet<u32>> {
        self.achievement_stages.get(&achievement_id)
    }

    /// Returns every consumer of one material key.
    #[must_use]
    pub fn material_consumers(
        &self,
        material: &MaterialKey,
    ) -> Option<&BTreeSet<MaterialConsumer>> {
        let id = self.materials.id_for(material)?;
        self.material_consumers_by_id(id)
    }

    /// Returns every consumer of one material internal ID.
    #[must_use]
    pub fn material_consumers_by_id(
        &self,
        material_id: InternalId,
    ) -> Option<&BTreeSet<MaterialConsumer>> {
        self.material_reverse.get(&material_id)
    }

    /// Searches player-facing Chinese names and returns matching entities.
    ///
    /// Only Han characters participate in matching, so GOOD keys and internal
    /// IDs never match. Results are ordered by [`EntityKind`] and internal ID.
    #[must_use]
    pub fn search_zh(&self, query: &str) -> Vec<EntityRef> {
        self.search.search(query)
    }
}

/// Parses one raw alias and then requires it to be present in the catalog.
fn resolve_key<K>(
    kind: &'static str,
    raw: &str,
    parse: impl FnOnce(&str) -> Result<K, DataError>,
    present: impl FnOnce(&K) -> bool,
) -> Result<K, DataError> {
    let key = parse(raw)?;
    if present(&key) {
        Ok(key)
    } else {
        Err(unknown_key(kind, raw))
    }
}

fn unknown_key(kind: &'static str, raw: &str) -> DataError {
    DataError::UnknownEnumValue {
        kind,
        value: raw.to_owned(),
    }
}

/// Keeps only Han characters so ASCII keys and numeric IDs cannot match.
fn normalize_zh(text: &str) -> String {
    text.chars()
        .filter(|character| is_han(*character))
        .collect()
}

const fn is_han(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
    )
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "index fixtures and assertions fail fast with their context"
)]
mod tests;
