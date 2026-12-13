//! Runtime access to the self-hosted Simplified Chinese `encyclopedia-v3` pack.
//!
//! The runtime loads the pack into the strong typed
//! [`genshin_data::entities::EntityCatalog`] instead of a dynamic JSON tree, so
//! every browse query, cross-reference and calculation reads a typed field. The
//! bundled raw-deflate baseline always makes a first offline launch usable; a
//! local cache takes precedence when valid, and an expired cache is refreshed
//! from the versioned self-hosted release in the background. A new pack replaces
//! the cache and the in-memory snapshot together only after its checksum,
//! metadata, provenance and every category minimum pass validation.

#![expect(dead_code, reason = "角色/武器详情页由后续任务继续接入属性试算")]

use crate::local_db::{AppDataDir, atomic_write};
use genshin_data::container::GamePack;
use genshin_data::entities::{
    Achievement, AchievementGroup, ArtifactSet, Character, Craft, Domain, Enemy, EntityCatalog,
    Food, Material, Rarity, Weapon,
};
use genshin_data::growth::GrowthTable;
use genshin_data::keys::InternalId;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub use genshin_data::{calc, entities, growth, keys};

/// The versioned self-hosted release asset of the typed game resource pack.
const DATA_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json";
/// The bundled pack, raw-deflate compressed (see [`bundled_bytes`]).
const BUNDLED: &[u8] = include_bytes!("../../../assets/encyclopedia-v3.json.deflate");
const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;
const CHECKSUM_MARKER: &[u8] = b",\"checksum\":\"";
const HEX: &[u8; 16] = b"0123456789abcdef";
const TALENT_MAX_LEVEL: u8 = 15;
const LINK_LOOKUP: [Category; 5] = [
    Category::Materials,
    Category::ArtifactSets,
    Category::Weapons,
    Category::Foods,
    Category::Enemies,
];

/// One top-level game resource category.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Category {
    Characters,
    Weapons,
    ArtifactSets,
    Materials,
    Domains,
    Enemies,
    Achievements,
    AchievementGroups,
    Foods,
    Crafts,
}

impl Category {
    /// Every category in display order.
    pub const ALL: [Self; 10] = [
        Self::Characters,
        Self::Weapons,
        Self::ArtifactSets,
        Self::Materials,
        Self::Domains,
        Self::Enemies,
        Self::Achievements,
        Self::AchievementGroups,
        Self::Foods,
        Self::Crafts,
    ];

    /// Returns the stable category key used in test identifiers.
    pub const fn key(self) -> &'static str {
        self.meta().key
    }

    /// Returns the player-facing Chinese label.
    pub const fn label(self) -> &'static str {
        self.meta().label
    }

    /// Returns the minimum entry count required by a publishable pack.
    pub const fn minimum(self) -> usize {
        self.meta().minimum
    }

    const fn meta(self) -> &'static CategoryMeta {
        &CATEGORY_META[self as usize]
    }
}

struct CategoryMeta {
    key: &'static str,
    label: &'static str,
    minimum: usize,
}

const CATEGORY_META: [CategoryMeta; 10] = [
    CategoryMeta {
        key: "characters",
        label: "角色",
        minimum: 100,
    },
    CategoryMeta {
        key: "weapons",
        label: "武器",
        minimum: 200,
    },
    CategoryMeta {
        key: "artifact-sets",
        label: "圣遗物",
        minimum: 50,
    },
    CategoryMeta {
        key: "materials",
        label: "材料",
        minimum: 700,
    },
    CategoryMeta {
        key: "domains",
        label: "秘境",
        minimum: 200,
    },
    CategoryMeta {
        key: "enemies",
        label: "敌人",
        minimum: 250,
    },
    CategoryMeta {
        key: "achievements",
        label: "成就",
        minimum: 1_200,
    },
    CategoryMeta {
        key: "achievement-groups",
        label: "成就合辑",
        minimum: 50,
    },
    CategoryMeta {
        key: "foods",
        label: "食物",
        minimum: 300,
    },
    CategoryMeta {
        key: "crafts",
        label: "合成",
        minimum: 200,
    },
];

/// Identifies one entry inside the active snapshot without exposing its internal ID.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EntryRef {
    /// Category that owns the entry.
    pub category: Category,
    /// Index within the category.
    pub index: usize,
}

impl EntryRef {
    /// Returns the category that owns this entry.
    pub const fn category(self) -> Category {
        self.category
    }
}

/// Where the active snapshot came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Downloaded,
    Cache,
    Bundled,
    Local,
}

impl Source {
    /// Returns a player-readable Chinese source name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Downloaded => "在线更新",
            Self::Cache => "本地缓存",
            Self::Bundled => "内置资料包",
            Self::Local => "自定义资料包",
        }
    }
}

/// A snapshot of the loader's visible state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Status {
    pub source: Source,
    pub game_version: String,
    pub fetched_at: Option<u64>,
    pub checked_at: Option<u64>,
    pub warning: Option<String>,
    pub updating: bool,
}

/// The outcome of one manual or background update attempt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RefreshOutcome {
    Updated,
    Failed(String),
    LocalOverride,
    Busy,
}

/// A validated, immutable typed encyclopedia snapshot.
pub struct Data {
    game_version: String,
    source_revision: String,
    generated_at: String,
    catalog: EntityCatalog,
    references: [Vec<EntryRef>; 10],
    achievement_stages: Vec<(u32, EntryRef)>,
}

impl Data {
    /// Parses, checksums, type-checks and validates one raw `encyclopedia-v3` pack.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let pack = GamePack::<EntityCatalog>::from_bytes(bytes).map_err(|error| {
            format!("游戏资料包无法读取：{}", crate::player_error::data(&error))
        })?;
        Self::from_pack(pack)
    }

    fn from_pack(pack: GamePack<EntityCatalog>) -> Result<Self, String> {
        let meta = pack.meta();
        for value in [
            meta.game_version.as_str(),
            meta.source_revision.as_str(),
            meta.generated_at.as_str(),
        ] {
            if value.trim().is_empty() {
                return Err("游戏资料包缺少必要信息，请重新下载资料包。".into());
            }
        }
        let game_version = meta.game_version.clone();
        let source_revision = meta.source_revision.clone();
        let generated_at = meta.generated_at.clone();
        let catalog = pack.into_body();
        catalog.validate().map_err(|error| {
            format!("游戏资料包校验失败：{}", crate::player_error::data(&error))
        })?;
        if catalog.growth_table.is_none() {
            return Err("游戏资料包缺少养成资料，请重新下载资料包。".into());
        }
        validate_categories(&catalog)?;
        let references = build_references(&catalog);
        let achievement_stages = build_achievement_stages(&references, &catalog);
        Ok(Self {
            game_version,
            source_revision,
            generated_at,
            catalog,
            references,
            achievement_stages,
        })
    }

    /// Returns the game version recorded in the pack.
    pub fn game_version(&self) -> &str {
        &self.game_version
    }

    /// Returns the upstream genshin-db revision recorded in the pack.
    pub fn source_revision(&self) -> &str {
        &self.source_revision
    }

    /// Returns the pack generation timestamp.
    pub fn generated_at(&self) -> &str {
        &self.generated_at
    }

    /// Returns the strong typed pack body.
    pub fn catalog(&self) -> &EntityCatalog {
        &self.catalog
    }

    /// Returns the growth tables carried by the pack.
    pub fn growth(&self) -> Option<&GrowthTable> {
        self.catalog.growth_table.as_ref()
    }

    /// Returns every entry in one category.
    pub fn entries(&self, category: Category) -> &[EntryRef] {
        &self.references[category as usize]
    }

    /// Returns the player-facing Chinese name named by an opaque reference.
    pub fn name(&self, entry: EntryRef) -> &str {
        match entry.category {
            Category::Characters => &self.catalog.characters[entry.index].name,
            Category::Weapons => &self.catalog.weapons[entry.index].name,
            Category::ArtifactSets => &self.catalog.artifact_sets[entry.index].name,
            Category::Materials => &self.catalog.materials[entry.index].name,
            Category::Domains => &self.catalog.domains[entry.index].name,
            Category::Enemies => &self.catalog.enemies[entry.index].name,
            Category::Achievements => &self.catalog.achievements[entry.index].name,
            Category::AchievementGroups => &self.catalog.achievement_groups[entry.index].name,
            Category::Foods => &self.catalog.foods[entry.index].name,
            Category::Crafts => &self.catalog.crafts[entry.index].name,
        }
    }

    /// Returns the stable test identifier of one entry.
    ///
    /// Characters, weapons and artifact sets use their lowercase GOOD key, so
    /// the identifier stays readable without leaking the key into player search.
    /// Categories without a GOOD key use their deterministic sort position.
    pub fn slug(&self, entry: EntryRef) -> String {
        match entry.category {
            Category::Characters => {
                let key = self.catalog.characters[entry.index].key.as_str();
                // Keep the historical Traveler identifier so existing layouts
                // and cross-links stay stable across the v2 -> v3 switch.
                if key == "Traveler" {
                    "aether".to_owned()
                } else {
                    key.to_ascii_lowercase()
                }
            }
            Category::Weapons => self.catalog.weapons[entry.index]
                .key
                .as_str()
                .to_ascii_lowercase(),
            Category::ArtifactSets => self.catalog.artifact_sets[entry.index]
                .key
                .as_str()
                .to_ascii_lowercase(),
            Category::Materials => self.catalog.materials[entry.index]
                .key
                .as_str()
                .to_ascii_lowercase(),
            Category::Crafts => self.catalog.crafts[entry.index].id.to_string(),
            _ => self
                .internal_id(entry)
                .map_or_else(|| entry.index.to_string(), |id| id.to_string()),
        }
    }

    /// Returns the star rarity of one entry when its category records one.
    pub fn rarity(&self, entry: EntryRef) -> Option<Rarity> {
        match entry.category {
            Category::Characters => Some(self.catalog.characters[entry.index].rarity),
            Category::Weapons => Some(self.catalog.weapons[entry.index].rarity),
            Category::ArtifactSets => self.catalog.artifact_sets[entry.index]
                .rarities
                .iter()
                .copied()
                .max(),
            Category::Materials => Some(self.catalog.materials[entry.index].rarity),
            Category::Foods => Some(self.catalog.foods[entry.index].rarity),
            _ => None,
        }
    }

    /// Returns one character.
    pub fn character(&self, entry: EntryRef) -> Option<&Character> {
        (entry.category == Category::Characters)
            .then(|| self.catalog.characters.get(entry.index))
            .flatten()
    }

    /// Returns one weapon.
    pub fn weapon(&self, entry: EntryRef) -> Option<&Weapon> {
        (entry.category == Category::Weapons)
            .then(|| self.catalog.weapons.get(entry.index))
            .flatten()
    }

    /// Returns one artifact set.
    pub fn artifact_set(&self, entry: EntryRef) -> Option<&ArtifactSet> {
        (entry.category == Category::ArtifactSets)
            .then(|| self.catalog.artifact_sets.get(entry.index))
            .flatten()
    }

    /// Returns one material.
    pub fn material(&self, entry: EntryRef) -> Option<&Material> {
        (entry.category == Category::Materials)
            .then(|| self.catalog.materials.get(entry.index))
            .flatten()
    }

    /// Returns one domain.
    pub fn domain(&self, entry: EntryRef) -> Option<&Domain> {
        (entry.category == Category::Domains)
            .then(|| self.catalog.domains.get(entry.index))
            .flatten()
    }

    /// Returns one enemy.
    pub fn enemy(&self, entry: EntryRef) -> Option<&Enemy> {
        (entry.category == Category::Enemies)
            .then(|| self.catalog.enemies.get(entry.index))
            .flatten()
    }

    /// Returns one achievement.
    pub fn achievement(&self, entry: EntryRef) -> Option<&Achievement> {
        (entry.category == Category::Achievements)
            .then(|| self.catalog.achievements.get(entry.index))
            .flatten()
    }

    /// Returns one achievement group.
    pub fn achievement_group(&self, entry: EntryRef) -> Option<&AchievementGroup> {
        (entry.category == Category::AchievementGroups)
            .then(|| self.catalog.achievement_groups.get(entry.index))
            .flatten()
    }

    /// Returns one food.
    pub fn food(&self, entry: EntryRef) -> Option<&Food> {
        (entry.category == Category::Foods)
            .then(|| self.catalog.foods.get(entry.index))
            .flatten()
    }

    /// Returns one crafting recipe.
    pub fn craft(&self, entry: EntryRef) -> Option<&Craft> {
        (entry.category == Category::Crafts)
            .then(|| self.catalog.crafts.get(entry.index))
            .flatten()
    }

    /// Returns the stable in-game integer ID of one entry.
    pub fn internal_id(&self, entry: EntryRef) -> Option<u32> {
        Some(match entry.category {
            Category::Characters => self.catalog.characters.get(entry.index)?.id.get(),
            Category::Weapons => self.catalog.weapons.get(entry.index)?.id.get(),
            Category::ArtifactSets => self.catalog.artifact_sets.get(entry.index)?.id.get(),
            Category::Materials => self.catalog.materials.get(entry.index)?.id.get(),
            Category::Domains => self.catalog.domains.get(entry.index)?.id.get(),
            Category::Enemies => self.catalog.enemies.get(entry.index)?.id.get(),
            Category::Achievements => self.catalog.achievements.get(entry.index)?.id.get(),
            Category::AchievementGroups => {
                self.catalog.achievement_groups.get(entry.index)?.id.get()
            }
            Category::Foods => self.catalog.foods.get(entry.index)?.id.get(),
            Category::Crafts => self.catalog.crafts.get(entry.index)?.id.get(),
        })
    }

    /// Returns the first entry with a matching slug inside one category.
    pub fn by_slug(&self, category: Category, slug: &str) -> Option<EntryRef> {
        self.entries(category)
            .iter()
            .copied()
            .find(|&entry| self.slug(entry) == slug)
    }

    /// Returns the first entry with a matching player-facing name in one category.
    pub fn find_name(&self, category: Category, name: &str) -> Option<EntryRef> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.entries(category)
            .iter()
            .copied()
            .find(|&entry| self.name(entry) == name)
    }

    /// Returns the first entry with a matching integer ID inside one category.
    pub fn by_internal_id(&self, category: Category, id: i64) -> Option<EntryRef> {
        let id = u32::try_from(id).ok().map(InternalId::new)?;
        let index = match category {
            Category::Characters => self
                .catalog
                .characters
                .binary_search_by_key(&id, |row| row.id),
            Category::Weapons => self.catalog.weapons.binary_search_by_key(&id, |row| row.id),
            Category::ArtifactSets => self
                .catalog
                .artifact_sets
                .binary_search_by_key(&id, |row| row.id),
            Category::Materials => self
                .catalog
                .materials
                .binary_search_by_key(&id, |row| row.id),
            Category::Domains => self.catalog.domains.binary_search_by_key(&id, |row| row.id),
            Category::Enemies => self.catalog.enemies.binary_search_by_key(&id, |row| row.id),
            Category::Achievements => self
                .catalog
                .achievements
                .binary_search_by_key(&id, |row| row.id),
            Category::AchievementGroups => self
                .catalog
                .achievement_groups
                .binary_search_by_key(&id, |row| row.id),
            Category::Foods => self.catalog.foods.binary_search_by_key(&id, |row| row.id),
            Category::Crafts => self.catalog.crafts.binary_search_by_key(&id, |row| row.id),
        }
        .ok()?;
        Some(EntryRef { category, index })
    }

    /// Returns the first linked entry for a cost or reward item.
    pub fn find_linked(&self, id: Option<i64>, name: &str) -> Option<EntryRef> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        id.and_then(|id| self.by_internal_id(Category::Materials, id))
            .or_else(|| {
                LINK_LOOKUP
                    .into_iter()
                    .find_map(|category| self.find_name(category, name))
            })
    }

    /// Silently resolves a GOOD key; unknown keys return `None` for caller fallback.
    ///
    /// The scan is over the four keyed categories only, so this never becomes a
    /// player-facing search and never allocates.
    pub fn by_good_key(&self, key: &str) -> Option<EntryRef> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        let character = self.catalog.characters.iter().position(|row| {
            row.key.as_str() == key
                || row.loadout_key().as_str() == key
                || (row.is_traveler()
                    && entities::Element::ALL
                        .iter()
                        .any(|element| element.traveler_good_key() == key))
        });
        if let Some(index) = character {
            return Some(EntryRef {
                category: Category::Characters,
                index,
            });
        }
        if let Some(index) = self
            .catalog
            .weapons
            .iter()
            .position(|row| row.key.as_str() == key)
        {
            return Some(EntryRef {
                category: Category::Weapons,
                index,
            });
        }
        if let Some(index) = self
            .catalog
            .artifact_sets
            .iter()
            .position(|row| row.key.as_str() == key)
        {
            return Some(EntryRef {
                category: Category::ArtifactSets,
                index,
            });
        }
        self.catalog
            .materials
            .iter()
            .position(|row| row.key.as_str() == key)
            .map(|index| EntryRef {
                category: Category::Materials,
                index,
            })
    }

    /// Silently resolves any achievement stage ID.
    pub fn achievement_by_id(&self, id: i64) -> Option<EntryRef> {
        let id = u32::try_from(id).ok()?;
        self.achievement_stages
            .binary_search_by_key(&id, |(stage, _)| *stage)
            .ok()
            .map(|index| self.achievement_stages[index].1)
    }

    /// Returns every domain whose reward preview lists one artifact set.
    pub fn artifact_domains(&self, artifact: EntryRef) -> Vec<EntryRef> {
        let Some(set) = self.artifact_set(artifact) else {
            return Vec::new();
        };
        self.catalog
            .domains
            .iter()
            .enumerate()
            .filter(|(_, domain)| {
                domain
                    .rewards
                    .iter()
                    .any(|reward| reward.item.name == set.name)
            })
            .map(|(index, _)| EntryRef {
                category: Category::Domains,
                index,
            })
            .collect()
    }

    /// Returns every achievement that belongs to one achievement group.
    pub fn achievement_group_members(&self, group: EntryRef) -> Vec<EntryRef> {
        let Some(group) = self.achievement_group(group) else {
            return Vec::new();
        };
        self.catalog
            .achievements
            .iter()
            .enumerate()
            .filter(|(_, achievement)| achievement.group == group.id)
            .map(|(index, _)| EntryRef {
                category: Category::Achievements,
                index,
            })
            .collect()
    }

    /// Returns the characters and weapons whose ascension or talent costs include a material.
    pub fn material_users(&self, material: EntryRef) -> MaterialUsers {
        let Some(material) = self.material(material) else {
            return MaterialUsers::default();
        };
        let characters = self
            .catalog
            .characters
            .iter()
            .enumerate()
            .filter(|(_, character)| {
                cost_includes(&character.ascension_costs, &material.key)
                    || character
                        .skill_depots()
                        .iter()
                        .any(|depot| cost_includes(&depot.talent_costs, &material.key))
            })
            .map(|(index, _)| EntryRef {
                category: Category::Characters,
                index,
            })
            .collect();
        let weapons = self
            .catalog
            .weapons
            .iter()
            .enumerate()
            .filter(|(_, weapon)| cost_includes(&weapon.ascension_costs, &material.key))
            .map(|(index, _)| EntryRef {
                category: Category::Weapons,
                index,
            })
            .collect();
        MaterialUsers {
            characters,
            weapons,
        }
    }

    /// Searches player-facing Chinese names, titles, titles, effects and prose.
    ///
    /// The haystack only contains Simplified Chinese display text, never GOOD
    /// keys, internal IDs, icon names or other lookup fields. A query without
    /// Han characters therefore returns no hits.
    pub fn search(&self, query: &str) -> Vec<EntryRef> {
        let mut terms = query
            .split_whitespace()
            .map(han_only)
            .filter(|term| !term.is_empty())
            .collect::<Vec<_>>();
        if terms.is_empty() {
            return Vec::new();
        }
        terms.sort_unstable();
        terms.dedup();
        let mut hits = Vec::new();
        for category in Category::ALL {
            for entry in self.entries(category) {
                if terms
                    .iter()
                    .all(|term| self.text_matches(*entry, term.as_str()))
                {
                    hits.push((search_rank(self.name(*entry), &terms), *entry));
                }
            }
        }
        hits.sort_by_key(|(rank, entry)| (*rank, *entry));
        hits.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Returns the maximum level of every ascension phase of one character.
    pub fn character_level_caps(&self, character: &Character) -> Vec<u8> {
        let mut caps = vec![20];
        caps.extend(character.ascension_stats.iter().map(|row| row.max_level));
        caps
    }

    /// Returns the maximum level of every ascension phase of one weapon.
    pub fn weapon_level_caps(&self, weapon: &Weapon) -> Vec<u8> {
        let mut caps = vec![20];
        caps.extend(weapon.ascension_stats.iter().map(|row| row.max_level));
        caps
    }

    /// Returns one weapon's refinement passive for ranks one to five.
    pub fn weapon_refinement<'a>(
        &self,
        weapon: &'a Weapon,
        rank: u8,
    ) -> Result<&'a genshin_data::entities::RefinementPassive, String> {
        if !(1..=5).contains(&rank) {
            return Err("精炼阶数须为 1 至 5".into());
        }
        weapon
            .refinements
            .iter()
            .find(|passive| passive.rank == rank)
            .ok_or_else(|| format!("游戏资料包缺少武器精炼 {rank} 阶数据"))
    }

    /// Returns one character talent's formatted multiplier rows for levels 1–15.
    pub fn talent_rows(
        &self,
        depot: &genshin_data::entities::SkillDepot,
        talent: calc::CombatTalent,
        level: u8,
    ) -> Result<Vec<calc::TalentMultiplierRow>, String> {
        if level == 0 || level > TALENT_MAX_LEVEL {
            return Err(format!("天赋等级须为 1 至 {TALENT_MAX_LEVEL}"));
        }
        calc::talent_multipliers(depot, talent, level).map_err(|error| error.to_string())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one match keeps every category's player-facing search fields visible together"
    )]
    fn text_matches(&self, entry: EntryRef, term: &str) -> bool {
        let hit = |text: &str| text.contains(term);
        let name_match = |text: &str| name_matches(text, term);
        match entry.category {
            Category::Characters => {
                let Some(character) = self.catalog.characters.get(entry.index) else {
                    return false;
                };
                if name_match(&character.name)
                    || name_match(&character.title)
                    || hit(&character.description)
                    || hit(&character.region)
                    || hit(&character.affiliation)
                    || hit(&character.constellation)
                {
                    return true;
                }
                for depot in character.skill_depots() {
                    for skill in [
                        &depot.normal_attack,
                        &depot.elemental_skill,
                        &depot.elemental_burst,
                    ] {
                        if name_match(&skill.name) || hit(&skill.description) {
                            return true;
                        }
                    }
                    if depot
                        .passives
                        .iter()
                        .any(|passive| name_match(&passive.name) || hit(&passive.description))
                    {
                        return true;
                    }
                    if depot
                        .constellations
                        .iter()
                        .any(|level| name_match(&level.name) || hit(&level.description))
                    {
                        return true;
                    }
                }
                false
            }
            Category::Weapons => self.catalog.weapons.get(entry.index).is_some_and(|weapon| {
                name_match(&weapon.name)
                    || hit(&weapon.description)
                    || hit(&weapon.passive_name)
                    || weapon
                        .refinements
                        .iter()
                        .any(|passive| hit(&passive.description))
            }),
            Category::ArtifactSets => {
                self.catalog
                    .artifact_sets
                    .get(entry.index)
                    .is_some_and(|set| {
                        name_match(&set.name)
                            || set.one_piece_effect.as_deref().is_some_and(hit)
                            || set.two_piece_effect.as_deref().is_some_and(hit)
                            || set.four_piece_effect.as_deref().is_some_and(hit)
                            || artifact_pieces(set)
                                .any(|piece| name_match(&piece.name) || hit(&piece.description))
                    })
            }
            Category::Materials => {
                self.catalog
                    .materials
                    .get(entry.index)
                    .is_some_and(|material| {
                        name_match(&material.name)
                            || hit(&material.category_text)
                            || hit(&material.description)
                            || material.sources.iter().any(|source| hit(source))
                    })
            }
            Category::Domains => self.catalog.domains.get(entry.index).is_some_and(|domain| {
                name_match(&domain.name)
                    || hit(&domain.region)
                    || hit(&domain.entrance)
                    || hit(&domain.description)
                    || domain.disorder.iter().any(|line| hit(line))
                    || domain.rewards.iter().any(|reward| hit(&reward.item.name))
                    || domain
                        .monsters
                        .iter()
                        .any(|monster| name_match(&monster.name))
            }),
            Category::Enemies => self.catalog.enemies.get(entry.index).is_some_and(|enemy| {
                name_match(&enemy.name)
                    || hit(&enemy.category)
                    || hit(&enemy.description)
                    || hit(&enemy.investigation)
                    || enemy.special_names.iter().any(|name| name_match(name))
            }),
            Category::Achievements => {
                self.catalog
                    .achievements
                    .get(entry.index)
                    .is_some_and(|achievement| {
                        name_match(&achievement.name)
                            || name_match(&achievement.title)
                            || hit(&achievement.description)
                    })
            }
            Category::AchievementGroups => self
                .catalog
                .achievement_groups
                .get(entry.index)
                .is_some_and(|group| name_match(&group.name)),
            Category::Foods => self.catalog.foods.get(entry.index).is_some_and(|food| {
                name_match(&food.name)
                    || hit(&food.filter_text)
                    || hit(&food.effect)
                    || hit(&food.description)
                    || food.variants.as_ref().is_some_and(|variants| {
                        hit(&variants.suspicious.effect)
                            || hit(&variants.suspicious.description)
                            || hit(&variants.normal.effect)
                            || hit(&variants.normal.description)
                            || hit(&variants.delicious.effect)
                            || hit(&variants.delicious.description)
                    })
                    || food
                        .base_dish
                        .as_ref()
                        .is_some_and(|dish| name_match(&dish.name))
                    || food
                        .character
                        .as_ref()
                        .is_some_and(|character| name_match(&character.name))
                    || food
                        .ingredients
                        .iter()
                        .any(|ingredient| hit(&ingredient.item.name))
            }),
            Category::Crafts => self.catalog.crafts.get(entry.index).is_some_and(|craft| {
                name_match(&craft.name)
                    || hit(&craft.filter)
                    || craft.recipe.iter().any(|item| hit(&item.item.name))
                    || craft
                        .alternative_recipes
                        .iter()
                        .flatten()
                        .any(|item| hit(&item.item.name))
            }),
        }
    }
}

fn artifact_pieces(
    set: &ArtifactSet,
) -> impl Iterator<Item = &genshin_data::entities::ArtifactPiece> {
    [
        &set.pieces.flower,
        &set.pieces.plume,
        &set.pieces.sands,
        &set.pieces.goblet,
        &set.pieces.circlet,
    ]
    .into_iter()
}

fn cost_includes<T>(costs: &[T], material: &genshin_data::keys::MaterialKey) -> bool
where
    T: MaterialOwner,
{
    costs.iter().any(|step| {
        step.materials()
            .iter()
            .any(|cost| &cost.material == material)
    })
}

trait MaterialOwner {
    fn materials(&self) -> &[genshin_data::entities::MaterialCost];
}

impl MaterialOwner for genshin_data::entities::AscensionCost {
    fn materials(&self) -> &[genshin_data::entities::MaterialCost] {
        &self.materials
    }
}

impl MaterialOwner for genshin_data::entities::TalentCost {
    fn materials(&self) -> &[genshin_data::entities::MaterialCost] {
        &self.materials
    }
}

fn validate_categories(catalog: &EntityCatalog) -> Result<(), String> {
    let counts = [
        (Category::Characters, catalog.characters.len()),
        (Category::Weapons, catalog.weapons.len()),
        (Category::ArtifactSets, catalog.artifact_sets.len()),
        (Category::Materials, catalog.materials.len()),
        (Category::Domains, catalog.domains.len()),
        (Category::Enemies, catalog.enemies.len()),
        (Category::Achievements, catalog.achievements.len()),
        (
            Category::AchievementGroups,
            catalog.achievement_groups.len(),
        ),
        (Category::Foods, catalog.foods.len()),
        (Category::Crafts, catalog.crafts.len()),
    ];
    for (category, count) in counts {
        if count < category.minimum() {
            return Err(format!(
                "游戏资料包目录不完整：{}仅 {count} 项，少于最低 {} 项",
                category.label(),
                category.minimum()
            ));
        }
    }
    Ok(())
}

fn build_references(catalog: &EntityCatalog) -> [Vec<EntryRef>; 10] {
    let lengths = [
        catalog.characters.len(),
        catalog.weapons.len(),
        catalog.artifact_sets.len(),
        catalog.materials.len(),
        catalog.domains.len(),
        catalog.enemies.len(),
        catalog.achievements.len(),
        catalog.achievement_groups.len(),
        catalog.foods.len(),
        catalog.crafts.len(),
    ];
    std::array::from_fn(|category| {
        (0..lengths[category])
            .map(|index| EntryRef {
                category: Category::ALL[category],
                index,
            })
            .collect()
    })
}

fn build_achievement_stages(
    references: &[Vec<EntryRef>; 10],
    catalog: &EntityCatalog,
) -> Vec<(u32, EntryRef)> {
    let mut stages = Vec::new();
    for (index, achievement) in catalog.achievements.iter().enumerate() {
        let entry = EntryRef {
            category: Category::Achievements,
            index,
        };
        stages.extend(achievement.stage_ids.iter().map(|stage| (*stage, entry)));
    }
    stages.sort_unstable_by_key(|(stage, _)| *stage);
    let _ = references;
    stages
}

/// A character's computed panel values.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterStats {
    pub hp: f64,
    pub attack: f64,
    pub defense: f64,
    pub crit_rate: f64,
    pub crit_damage: f64,
    pub specialized: Option<Specialized>,
}

/// A weapon's computed panel values.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponStats {
    pub attack: f64,
    pub specialized: Option<Specialized>,
}

/// One ascension-granted secondary stat.
#[derive(Clone, Debug, PartialEq)]
pub struct Specialized {
    pub stat: String,
    pub label: String,
    pub percent: bool,
    pub value: f64,
}

/// The characters and weapons that consume one material while ascending or improving talents.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MaterialUsers {
    pub characters: Vec<EntryRef>,
    pub weapons: Vec<EntryRef>,
}

/// One enemy resistance value with its player-facing label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resistance {
    pub key: &'static str,
    pub label: &'static str,
    pub value: f64,
}

/// One character talent that exposes multiplier rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Talent {
    NormalAttack,
    ElementalSkill,
    ElementalBurst,
}

impl Talent {
    /// Returns the matching typed combat talent.
    pub const fn combat(self) -> calc::CombatTalent {
        match self {
            Self::NormalAttack => calc::CombatTalent::NormalAttack,
            Self::ElementalSkill => calc::CombatTalent::ElementalSkill,
            Self::ElementalBurst => calc::CombatTalent::ElementalBurst,
        }
    }

    /// Returns the player-facing Chinese label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::NormalAttack => "普通攻击",
            Self::ElementalSkill => "元素战技",
            Self::ElementalBurst => "元素爆发",
        }
    }
}

/// One formatted talent multiplier row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TalentRow {
    pub label: String,
    pub value: String,
}

/// Shared runtime handle for the active encyclopedia snapshot.
#[derive(Clone)]
pub struct Encyclopedia {
    inner: Arc<Inner>,
}

struct Inner {
    snapshot: RwLock<Snapshot>,
    status: Mutex<Status>,
    cache_path: PathBuf,
    url: String,
    local: bool,
    refreshing: AtomicBool,
    revision: AtomicU64,
}

struct Startup {
    cache_path: PathBuf,
    url: String,
    local: bool,
    snapshot: Snapshot,
    source: Source,
    game_version: String,
    fetched_at: Option<u64>,
    checked_at: Option<u64>,
    warning: Option<String>,
}

/// The active snapshot, parsed only when a page first asks for it.
enum Snapshot {
    /// Not parsed yet: `open` only resolved where the pack comes from.
    Pending(Pending),
    Ready(Arc<Data>),
}

/// Where a pending snapshot loads its pack from.
#[derive(Clone, Debug)]
enum Pending {
    /// The pack embedded in the executable.
    Bundled,
    /// The cache file written by an earlier download.
    Cache(PathBuf),
}

/// What loading one pending pack produced.
struct Loaded {
    data: Arc<Data>,
    source: Source,
    warning: Option<String>,
}

impl Pending {
    /// Parses the pending pack, falling back to the bundled baseline exactly as
    /// an eager `open` did when a cache turned out to be unusable.
    fn load(&self) -> Result<Loaded, String> {
        match self {
            Self::Bundled => Ok(Loaded {
                data: bundled_data()?,
                source: Source::Bundled,
                warning: None,
            }),
            Self::Cache(path) => match read_cache(path) {
                Ok(Some((_fetched_at, data))) => Ok(Loaded {
                    data,
                    source: Source::Cache,
                    warning: None,
                }),
                Ok(None) => Ok(Loaded {
                    data: bundled_data()?,
                    source: Source::Bundled,
                    warning: Some("本地游戏资料包缓存已不存在；已使用内置资料包".into()),
                }),
                Err(error) => Ok(Loaded {
                    data: bundled_data()?,
                    source: Source::Bundled,
                    warning: Some(format!(
                        "本地游戏资料包缓存不可用：{error}；已使用内置资料包"
                    )),
                }),
            },
        }
    }
}

impl Encyclopedia {
    /// Loads the override, local cache or bundled baseline without touching the network.
    pub fn open(app_data: &AppDataDir) -> Result<Self, String> {
        Self::open_with(app_data.encyclopedia_v3_path(), local_override())
    }

    /// Returns the active validated snapshot, parsing a pending pack on first use.
    ///
    /// `open` reads only the pack's header; the pack is parsed the first time a
    /// page asks for it, and every later call clones the same snapshot. The
    /// workbench builds every page at startup today, so the first ask happens
    /// during the first frame instead of inside `open`.
    pub fn data(&self) -> Result<Arc<Data>, String> {
        {
            let guard = match self.inner.snapshot.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Snapshot::Ready(data) = &*guard {
                return Ok(Arc::clone(data));
            }
        }

        let mut guard = match self.inner.snapshot.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let pending = match &*guard {
            Snapshot::Ready(data) => return Ok(Arc::clone(data)),
            Snapshot::Pending(pending) => pending.clone(),
        };
        // Parse while holding the write lock: a second caller waits for this
        // result instead of parsing the same pack again.
        log::info!("首次解析游戏资料包");
        let loaded = pending.load()?;
        self.update_status(|status| {
            status.source = loaded.source;
            loaded
                .data
                .game_version()
                .clone_into(&mut status.game_version);
            if loaded.warning.is_some() {
                status.warning = loaded.warning;
            }
        });
        *guard = Snapshot::Ready(Arc::clone(&loaded.data));
        Ok(loaded.data)
    }

    /// Returns the current visible status.
    pub fn status(&self) -> Status {
        self.inner.status.lock().map_or_else(
            |poisoned| poisoned.into_inner().clone(),
            |guard| guard.clone(),
        )
    }

    /// Returns a monotonically increasing snapshot revision for UI invalidation.
    pub fn revision(&self) -> u64 {
        self.inner.revision.load(Ordering::SeqCst)
    }

    /// Reports whether the cache is absent, stale or from the future.
    pub fn needs_refresh(&self) -> bool {
        self.needs_refresh_at(unix_now())
    }

    /// Reports whether an update is due at the supplied Unix time.
    pub fn needs_refresh_at(&self, now: u64) -> bool {
        if self.inner.local {
            return false;
        }
        self.status().fetched_at.is_none_or(|fetched_at| {
            now < fetched_at || now.saturating_sub(fetched_at) >= CACHE_TTL_SECS
        })
    }

    /// Downloads, validates and atomically applies a new data pack.
    pub async fn refresh(&self) -> RefreshOutcome {
        self.refresh_with(unix_now(), fetch_url).await
    }

    /// Runs one real HTTP download against a short timeout.
    ///
    /// Unit tests point the runtime at a loopback server and keep the wait
    /// small so a deliberately silent server proves the timeout path quickly.
    #[cfg(test)]
    async fn refresh_over_http(&self, now: u64, timeout: std::time::Duration) -> RefreshOutcome {
        self.refresh_with(now, |url| fetch_over_http(url, timeout, timeout))
            .await
    }

    /// Deletes the downloaded pack and falls back to the bundled baseline.
    ///
    /// The cache is first renamed to a sibling file and only then removed, so a
    /// failed removal can restore the original name and keep the previous pack.
    /// Only `<data>/encyclopedia-v3.json` is touched; the database, image cache
    /// and settings stay as they are.
    pub fn reset_cache(&self) -> Result<(), String> {
        self.reset_cache_with(
            |from, to| fs::rename(from, to),
            |path| fs::remove_file(path),
        )
    }

    fn reset_cache_with<R, D>(&self, mut rename: R, remove: D) -> Result<(), String>
    where
        R: FnMut(&Path, &Path) -> io::Result<()>,
        D: FnOnce(&Path) -> io::Result<()>,
    {
        if self.inner.local {
            return Err("当前使用自定义资料包，资料包缓存保持不变".into());
        }
        let Some(_guard) = RefreshGuard::acquire(&self.inner.refreshing) else {
            return Err("正在检查更新，请稍候再重置；资料包缓存保持不变".into());
        };
        let data = bundled_data().map_err(|error| format!("{error}；资料包缓存保持不变"))?;
        let cache_path = &self.inner.cache_path;
        let backup_path = reset_backup_path(cache_path);
        match rename(cache_path, &backup_path) {
            Ok(()) => {
                if let Err(error) = remove(&backup_path) {
                    return match rename(&backup_path, cache_path) {
                        Ok(()) => Err(format!("删除资料包缓存失败：{error}；原缓存已保留")),
                        Err(rollback) => Err(format!(
                            "删除资料包缓存失败：{error}；恢复原缓存也失败：{rollback}"
                        )),
                    };
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("重命名资料包缓存失败：{error}；原缓存已保留"));
            }
        }

        let version = data.game_version().to_owned();
        self.swap(data);
        self.update_status(|status| {
            status.source = Source::Bundled;
            status.game_version = version;
            status.fetched_at = None;
            status.checked_at = None;
            status.warning = None;
            status.updating = false;
        });
        self.inner.revision.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Creates the runtime handle for an explicit cache path and override.
    ///
    /// Only a local override is parsed here (it is a developer hook whose
    /// validity the caller wants to see immediately); the cache and bundled
    /// packs stay pending until a page asks for [`Encyclopedia::data`].
    fn open_with(
        cache_path: PathBuf,
        local_override: Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::open_with_url(cache_path, local_override, data_url())
    }

    /// Opens the runtime against an explicit release URL.
    ///
    /// Only tests use this to point the real HTTP downloader at a loopback
    /// fixture; the production entry point always resolves [`DATA_URL`] (or its
    /// documented environment override).
    fn open_with_url(
        cache_path: PathBuf,
        local_override: Result<Option<PathBuf>, String>,
        url: String,
    ) -> Result<Self, String> {
        match local_override {
            Ok(Some(path)) => {
                let data = fs::read(&path)
                    .map_err(|error| {
                        format!(
                            "读取自定义游戏资料包失败：{}",
                            crate::player_error::io(&error)
                        )
                    })
                    .and_then(|bytes| Data::parse(&bytes));
                return match data {
                    Ok(data) => Ok(Self::new(Startup {
                        cache_path,
                        url,
                        local: true,
                        game_version: data.game_version.clone(),
                        snapshot: Snapshot::Ready(Arc::new(data)),
                        source: Source::Local,
                        fetched_at: None,
                        checked_at: None,
                        warning: None,
                    })),
                    Err(error) => {
                        let data = bundled_data()?;
                        Ok(Self::new(Startup {
                            cache_path,
                            url,
                            local: true,
                            game_version: data.game_version.clone(),
                            snapshot: Snapshot::Ready(data),
                            source: Source::Bundled,
                            fetched_at: None,
                            checked_at: None,
                            warning: Some(format!(
                                "自定义游戏资料包不可用：{error}；已使用内置资料包"
                            )),
                        }))
                    }
                };
            }
            Err(error) => {
                let data = bundled_data()?;
                return Ok(Self::new(Startup {
                    cache_path,
                    url,
                    local: true,
                    game_version: data.game_version.clone(),
                    snapshot: Snapshot::Ready(data),
                    source: Source::Bundled,
                    fetched_at: None,
                    checked_at: None,
                    warning: Some(format!("自定义游戏资料包不可用：{error}；已使用内置资料包")),
                }));
            }
            Ok(None) => {}
        }

        match read_cache_meta(&cache_path) {
            Ok(Some(meta)) => Ok(Self::new(Startup {
                cache_path: cache_path.clone(),
                url,
                local: false,
                game_version: meta.game_version,
                snapshot: Snapshot::Pending(Pending::Cache(cache_path)),
                source: Source::Cache,
                fetched_at: Some(meta.fetched_at),
                checked_at: None,
                warning: None,
            })),
            Ok(None) => Ok(Self::new(Startup {
                cache_path,
                url,
                local: false,
                game_version: bundled_game_version().unwrap_or_default(),
                snapshot: Snapshot::Pending(Pending::Bundled),
                source: Source::Bundled,
                fetched_at: None,
                checked_at: None,
                warning: None,
            })),
            Err(error) => Ok(Self::new(Startup {
                cache_path,
                url,
                local: false,
                game_version: bundled_game_version().unwrap_or_default(),
                snapshot: Snapshot::Pending(Pending::Bundled),
                source: Source::Bundled,
                fetched_at: None,
                checked_at: None,
                warning: Some(format!(
                    "本地游戏资料包缓存不可用：{error}；已使用内置资料包"
                )),
            })),
        }
    }

    fn new(startup: Startup) -> Self {
        let Startup {
            cache_path,
            url,
            local,
            snapshot,
            source,
            game_version,
            fetched_at,
            checked_at,
            warning,
        } = startup;
        let status = Status {
            source,
            game_version,
            fetched_at,
            checked_at,
            warning,
            updating: false,
        };
        Self {
            inner: Arc::new(Inner {
                snapshot: RwLock::new(snapshot),
                status: Mutex::new(status),
                cache_path,
                url,
                local,
                refreshing: AtomicBool::new(false),
                revision: AtomicU64::new(0),
            }),
        }
    }

    async fn refresh_with<F, Fut>(&self, now: u64, fetch: F) -> RefreshOutcome
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Result<Vec<u8>, String>>,
    {
        self.refresh_with_writer(now, fetch, write_cache).await
    }

    async fn refresh_with_writer<F, Fut, W>(&self, now: u64, fetch: F, write: W) -> RefreshOutcome
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Result<Vec<u8>, String>>,
        W: FnOnce(&Path, u64, &str) -> Result<(), String>,
    {
        if self.inner.local {
            return RefreshOutcome::LocalOverride;
        }
        let Some(_guard) = RefreshGuard::acquire(&self.inner.refreshing) else {
            return RefreshOutcome::Busy;
        };
        self.update_status(|status| status.updating = true);
        let result = match fetch(self.inner.url.clone()).await {
            Ok(bytes) => self.apply_download(now, &bytes, write),
            Err(error) => Err(format!("下载游戏资料包失败：{error}")),
        };
        match result {
            Ok(()) => RefreshOutcome::Updated,
            Err(error) => {
                log::warn!("游戏资料包更新失败：{error}");
                let current = self.status();
                let message = refresh_warning(&error, current.source, &current.game_version);
                self.update_status(|status| {
                    status.checked_at = Some(now);
                    status.warning = Some(message);
                    status.updating = false;
                });
                RefreshOutcome::Failed(error)
            }
        }
    }

    fn apply_download(
        &self,
        now: u64,
        bytes: &[u8],
        write: impl FnOnce(&Path, u64, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        let data = Data::parse(bytes)?;
        let document = std::str::from_utf8(trim_newlines(bytes)).map_err(|error| {
            log::warn!("游戏资料包不是有效的 UTF-8：{error}");
            "游戏资料包内容无法识别，请重新下载。".to_owned()
        })?;
        write(&self.inner.cache_path, now, document)
            .map_err(|error| format!("写入本地游戏资料包缓存失败：{error}"))?;
        let version = data.game_version.clone();
        self.swap(Arc::new(data));
        self.update_status(|status| {
            status.source = Source::Downloaded;
            status.game_version = version;
            status.fetched_at = Some(now);
            status.checked_at = Some(now);
            status.warning = None;
            status.updating = false;
        });
        self.inner.revision.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn swap(&self, data: Arc<Data>) {
        match self.inner.snapshot.write() {
            Ok(mut guard) => *guard = Snapshot::Ready(data),
            Err(poisoned) => *poisoned.into_inner() = Snapshot::Ready(data),
        }
    }

    fn update_status(&self, update: impl FnOnce(&mut Status)) {
        match self.inner.status.lock() {
            Ok(mut guard) => update(&mut guard),
            Err(poisoned) => update(&mut poisoned.into_inner()),
        }
    }
}

/// Turns a technical refresh failure into a calm player-facing status line.
///
/// The detailed error still goes to the log and to the returned
/// [`RefreshOutcome::Failed`] payload; the Library card only shows this summary
/// so players see what stayed usable instead of checksum or transport terms.
fn refresh_warning(error: &str, source: Source, version: &str) -> String {
    let reason = if error.contains("超时") {
        "检查更新超时，请稍后再试"
    } else if error.contains("写入本地") {
        "无法保存新资料包"
    } else {
        "新资料包暂时不可用"
    };
    format!("{reason}，已继续使用{}（版本 {version}）。", source.label())
}

struct RefreshGuard<'a>(&'a AtomicBool);

impl<'a> RefreshGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        if flag.swap(true, Ordering::SeqCst) {
            None
        } else {
            Some(Self(flag))
        }
    }
}

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// What `open` needs from a cache file before parsing its pack.
struct CacheMeta {
    fetched_at: u64,
    game_version: String,
}

/// One downloaded pack wrapped with its download time.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    fetched_at: u64,
    document: String,
}

/// Reads only the cache wrapper (download time and pack version), so the pack
/// itself is parsed on first use instead of at startup.
fn read_cache_meta(path: &Path) -> Result<Option<CacheMeta>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "读取本地游戏资料包缓存失败：{}",
                crate::player_error::io(&error)
            ));
        }
    };
    if bytes.len() > MAX_DOCUMENT_BYTES * 2 {
        return Err("本地游戏资料包缓存超过大小限制".into());
    }
    let cache: CacheFile = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "本地游戏资料包缓存无法读取：{}",
            crate::player_error::json(&error)
        )
    })?;
    if cache.fetched_at == 0 {
        return Err("本地游戏资料包缓存缺少下载时间".into());
    }
    let game_version = document_game_version(cache.document.as_bytes())
        .ok_or_else(|| "本地游戏资料包缓存缺少版本信息，请重新下载资料包".to_owned())?;
    Ok(Some(CacheMeta {
        fetched_at: cache.fetched_at,
        game_version,
    }))
}

/// Reads `gameVersion` from the head of one pack document.
fn document_game_version(bytes: &[u8]) -> Option<String> {
    const MARKER: &[u8] = b"\"gameVersion\":\"";
    let start = bytes
        .windows(MARKER.len())
        .position(|window| window == MARKER)?
        + MARKER.len();
    let rest = &bytes[start..];
    let end = rest.iter().position(|&byte| byte == b'"')?;
    std::str::from_utf8(&rest[..end]).ok().map(str::to_owned)
}

/// Reads the bundled pack's version by inflating only its first block.
fn bundled_game_version() -> Option<String> {
    use std::io::Read as _;

    let mut head = [0_u8; 512];
    let mut decoder = flate2::read::DeflateDecoder::new(BUNDLED);
    let mut filled = 0_usize;
    while filled < head.len() {
        match decoder.read(&mut head[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(read) => filled += read,
        }
    }
    document_game_version(&head[..filled])
}

fn read_cache(path: &Path) -> Result<Option<(u64, Arc<Data>)>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "读取本地游戏资料包缓存失败：{}",
                crate::player_error::io(&error)
            ));
        }
    };
    if bytes.len() > MAX_DOCUMENT_BYTES * 2 {
        return Err("本地游戏资料包缓存超过大小限制".into());
    }
    let cache: CacheFile = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "本地游戏资料包缓存无法读取：{}",
            crate::player_error::json(&error)
        )
    })?;
    if cache.fetched_at == 0 {
        return Err("本地游戏资料包缓存缺少下载时间".into());
    }
    let data = Data::parse(cache.document.as_bytes())
        .map_err(|error| format!("本地游戏资料包内容无效：{error}"))?;
    Ok(Some((cache.fetched_at, Arc::new(data))))
}

fn write_cache(path: &Path, fetched_at: u64, document: &str) -> Result<(), String> {
    let cache = CacheFile {
        fetched_at,
        document: document.to_owned(),
    };
    let bytes = serde_json::to_vec(&cache).map_err(|error| {
        format!(
            "无法编码游戏资料包缓存：{}",
            crate::player_error::json(&error)
        )
    })?;
    atomic_write(path, &bytes)
}

/// Builds an unused sibling name for the temporary move before cache deletion.
fn reset_backup_path(cache_path: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let name = cache_path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("encyclopedia-v3.json");
    cache_path.with_file_name(format!(".{name}.reset-{}-{stamp}", std::process::id()))
}

fn bundled_data() -> Result<Arc<Data>, String> {
    static BUNDLED_DATA: std::sync::OnceLock<Result<Arc<Data>, String>> =
        std::sync::OnceLock::new();
    BUNDLED_DATA
        .get_or_init(|| {
            bundled_bytes()
                .and_then(|bytes| Data::parse(&bytes))
                .map(Arc::new)
        })
        .clone()
}

/// Inflates the data pack shipped inside the executable.
pub fn bundled_bytes() -> Result<Vec<u8>, String> {
    crate::assets::inflate(BUNDLED, MAX_DOCUMENT_BYTES)
}

fn local_override() -> Result<Option<PathBuf>, String> {
    local_path(std::env::var_os("GENSHIN_GO_ENCYCLOPEDIA"))
}

fn local_path(value: Option<std::ffi::OsString>) -> Result<Option<PathBuf>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!(
            "GENSHIN_GO_ENCYCLOPEDIA 必须是绝对路径：{}",
            path.display()
        ));
    }
    Ok(Some(path))
}

fn data_url() -> String {
    std::env::var("GENSHIN_GO_ENCYCLOPEDIA_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DATA_URL.to_owned())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Serves a comma-separated response sequence for offline update tests:
/// `valid` returns the bundled pack, `invalid` fails the download.
fn fixture_response() -> Option<Result<Vec<u8>, String>> {
    static STEP: AtomicUsize = AtomicUsize::new(0);
    let sequence = std::env::var("GENSHIN_GO_ENCYCLOPEDIA_FIXTURE").ok()?;
    let steps = sequence
        .split(',')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .collect::<Vec<_>>();
    if steps.is_empty() {
        return None;
    }
    let index = STEP.fetch_add(1, Ordering::SeqCst).min(steps.len() - 1);
    Some(match steps[index] {
        "valid" => fixture_pack(),
        "corrupt" => Ok(br#"{"format":"broken"}"#.to_vec()),
        "timeout" => Err("下载游戏资料包超时".into()),
        "invalid" => Err("模拟下载游戏资料包失败".into()),
        _ => Err(format!("未知的游戏资料包夹具：{}", steps[index])),
    })
}

/// Re-stamps the bundled pack as version 7.3 with a matching checksum so the
/// update card can prove it replaced the visible snapshot.
fn fixture_pack() -> Result<Vec<u8>, String> {
    let bundled = bundled_bytes()?;
    let document = trim_newlines(&bundled);
    let (payload, _) = checksum_parts(document)?;
    let payload = std::str::from_utf8(&payload)
        .map_err(|error| format!("资料包夹具不是有效 UTF-8：{error}"))?;
    let marker = "\"gameVersion\":\"";
    let start = payload.find(marker).ok_or("资料包夹具缺少 gameVersion")? + marker.len();
    let end = payload[start..]
        .find('"')
        .ok_or("资料包夹具的 gameVersion 缺少结束引号")?
        + start;
    let updated = format!("{}7.3{}", &payload[..start], &payload[end..]);
    let checksum = sha256_hex(updated.as_bytes());
    let body = format!(
        "{},\"checksum\":\"{checksum}\"}}",
        &updated[..updated.len().saturating_sub(1)]
    );
    Ok(body.into_bytes())
}

async fn fetch_url(url: String) -> Result<Vec<u8>, String> {
    if let Some(response) = fixture_response() {
        return response;
    }

    fetch_over_http(
        url,
        std::time::Duration::from_secs(30),
        std::time::Duration::from_secs(8),
    )
    .await
}

/// Downloads one pack over HTTP with explicit timeouts.
async fn fetch_over_http(
    url: String,
    timeout: std::time::Duration,
    connect_timeout: std::time::Duration,
) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt as _;

    let client = reqwest::Client::builder()
        .user_agent("Genshin-Go")
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .build()
        .map_err(|error| format!("创建游戏资料包下载客户端失败：{error}"))?;
    let response = client.get(&url).send().await.map_err(|error| {
        if error.is_timeout() {
            "下载游戏资料包超时".to_owned()
        } else {
            format!("下载游戏资料包失败：{error}")
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("游戏资料包下载返回 {status}"));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_DOCUMENT_BYTES as u64)
    {
        return Err("游戏资料包超过大小限制".into());
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            if error.is_timeout() {
                "下载游戏资料包超时".to_owned()
            } else {
                format!("读取游戏资料包失败：{error}")
            }
        })?;
        if bytes.len() + chunk.len() > MAX_DOCUMENT_BYTES {
            return Err("游戏资料包超过大小限制".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn search_rank(name: &str, terms: &[String]) -> u8 {
    let query = terms.join("");
    if name == query {
        0
    } else if name.starts_with(&query) {
        1
    } else if name.contains(&query) || terms.iter().any(|term| name.contains(term)) {
        2
    } else {
        3
    }
}

/// Keeps only Han characters so ASCII GOOD keys and numeric IDs cannot match.
fn han_only(text: &str) -> String {
    text.chars()
        .filter(|character| is_han(*character))
        .collect()
}

/// Matches one Chinese name while ignoring decorative punctuation such as
/// `「」` between its characters.
fn name_matches(text: &str, term: &str) -> bool {
    text.contains(term) || han_only(text).contains(term)
}

const fn is_han(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
    )
}

fn trim_newlines(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'\r' | b'\n') {
        end -= 1;
    }
    &bytes[..end]
}

fn checksum_parts(bytes: &[u8]) -> Result<(Vec<u8>, String), String> {
    if !bytes.ends_with(b"\"}") {
        return Err("游戏资料包缺少位于末尾的校验和".into());
    }
    let index = bytes
        .windows(CHECKSUM_MARKER.len())
        .rposition(|window| window == CHECKSUM_MARKER)
        .ok_or("游戏资料包缺少位于末尾的校验和")?;
    let start = index + CHECKSUM_MARKER.len();
    let end = bytes.len() - 2;
    let checksum = bytes
        .get(start..end)
        .filter(|checksum| checksum.len() == 64)
        .ok_or("游戏资料包校验和格式无效")?;
    if !checksum
        .iter()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
    {
        return Err("游戏资料包校验和格式无效".into());
    }
    let mut payload = bytes[..index].to_vec();
    payload.push(b'}');
    Ok((
        payload,
        String::from_utf8(checksum.to_vec()).map_err(|error| error.to_string())?,
    ))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
