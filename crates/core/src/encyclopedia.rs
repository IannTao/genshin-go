//! Runtime access to the self-hosted Simplified Chinese encyclopedia data pack.
//!
//! The bundled baseline always makes a first offline launch usable. A local
//! cache takes precedence when valid, and an expired cache is refreshed from
//! the self-hosted release in the background. A new pack replaces the cache
//! and the in-memory snapshot together only after its checksum, metadata and
//! all twelve category minimums pass validation.

#![expect(dead_code, reason = "角色/武器详情页与业务联动仍将接入该运行时服务")]

use crate::local_db::{AppDataDir, atomic_write};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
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

const DATA_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia.json";
/// The bundled pack, raw-deflate compressed (see [`bundled_bytes`]).
const BUNDLED: &[u8] = include_bytes!("../../../assets/encyclopedia.json.deflate");
const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const FORMAT: &str = "genshin-go-encyclopedia";
const SCHEMA_VERSION: u32 = 2;
const CHECKSUM_MARKER: &[u8] = b",\"checksum\":\"";
const HEX: &[u8; 16] = b"0123456789abcdef";
const TALENT_MAX_LEVEL: u8 = 15;
const ENEMY_RESISTANCE_ORDER: [(&str, &str); 8] = [
    ("physical", "物理"),
    ("pyro", "火"),
    ("hydro", "水"),
    ("electro", "雷"),
    ("cryo", "冰"),
    ("anemo", "风"),
    ("geo", "岩"),
    ("dendro", "草"),
];
const LINK_LOOKUP: [Category; 5] = [
    Category::Materials,
    Category::Artifacts,
    Category::Weapons,
    Category::Foods,
    Category::Enemies,
];

const SEARCH_FIELDS: &[&str] = &[
    "title",
    "description",
    "effect",
    "effectName",
    "effectTemplate",
    "effect2Pc",
    "effect4Pc",
    "filterText",
    "categoryText",
    "typeText",
    "regionName",
    "domainText",
    "weaponText",
    "elementText",
    "substatText",
    "mainStatText",
    "sources",
    "specialNames",
    "tags",
    "affiliation",
    "constellation",
    "achievementGroupName",
    "combat1",
    "combat2",
    "combat3",
    "combatju",
    "combatsp",
    "passive1",
    "passive2",
    "passive3",
    "passive4",
];

/// One of the twelve encyclopedia categories.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Category {
    Characters,
    Talents,
    Constellations,
    Weapons,
    Artifacts,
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
    pub const ALL: [Self; 12] = [
        Self::Characters,
        Self::Talents,
        Self::Constellations,
        Self::Weapons,
        Self::Artifacts,
        Self::Materials,
        Self::Domains,
        Self::Enemies,
        Self::Achievements,
        Self::AchievementGroups,
        Self::Foods,
        Self::Crafts,
    ];

    /// Returns the upstream section name.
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

const CATEGORY_META: [CategoryMeta; 12] = [
    CategoryMeta {
        key: "characters",
        label: "角色",
        minimum: 100,
    },
    CategoryMeta {
        key: "talents",
        label: "天赋",
        minimum: 100,
    },
    CategoryMeta {
        key: "constellations",
        label: "命座",
        minimum: 100,
    },
    CategoryMeta {
        key: "weapons",
        label: "武器",
        minimum: 200,
    },
    CategoryMeta {
        key: "artifacts",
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
        key: "achievementgroups",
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

/// One projected encyclopedia entry.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: Option<i64>,
    #[serde(default)]
    ids: Vec<i64>,
    slug: String,
    name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    good_key: Option<String>,
    #[serde(flatten)]
    details: BTreeMap<String, Value>,
}

impl Entry {
    /// Returns the stable upstream slug.
    pub fn slug(&self) -> &str {
        &self.slug
    }

    /// Returns the player-facing Chinese name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the optional Chinese title or epithet.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the game version recorded for this entry.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Returns the silent GOOD key, when the entry participates in cross-module lookup.
    pub fn good_key(&self) -> Option<&str> {
        self.good_key
            .as_deref()
            .filter(|key| !key.trim().is_empty())
    }

    /// Returns the internal ID when the entry declares one.
    pub fn internal_id(&self) -> Option<i64> {
        self.id
    }

    /// Returns a projected field by its upstream name.
    pub fn detail(&self, key: &str) -> Option<&Value> {
        self.details.get(key)
    }

    /// Returns a projected field as text.
    pub fn detail_text(&self, key: &str) -> Option<&str> {
        self.details.get(key).and_then(Value::as_str)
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

/// A validated, immutable encyclopedia snapshot.
#[derive(Debug)]
pub struct Data {
    game_version: String,
    source_revision: String,
    generated_at: String,
    sections: [Vec<Entry>; 12],
    stats: Stats,
    curves: Curves,
    search: Vec<SearchItem>,
    good_keys: BTreeMap<String, EntryRef>,
    internal_ids: BTreeMap<(Category, i64), EntryRef>,
    achievement_ids: BTreeMap<i64, EntryRef>,
    growth: Growth,
}

/// The growth rules projected into the data pack.
#[derive(Clone, Debug)]
pub struct Growth {
    pub character_experience: Vec<u32>,
    pub weapon_experience: Vec<Vec<u32>>,
    pub characters: Vec<GrowthCharacter>,
    pub weapons: Vec<GrowthWeapon>,
    pub materials: BTreeMap<i32, String>,
}

/// One character's projected ascension and talent consumption rules.
#[derive(Clone, Debug)]
pub struct GrowthCharacter {
    pub key: String,
    pub name: String,
    pub wonderland: bool,
    pub ascension: Vec<Vec<(i32, u32)>>,
    pub talents: Vec<Vec<(i32, u32)>>,
}

/// One weapon's projected ascension consumption rules.
#[derive(Clone, Debug)]
pub struct GrowthWeapon {
    pub key: String,
    pub name: String,
    pub rarity: u8,
    pub quest_levels: Vec<u8>,
    pub ascension: Vec<Vec<(i32, u32)>>,
}

/// One searchable entry with its normalized Chinese haystack.
#[derive(Debug)]
struct SearchItem {
    entry: EntryRef,
    name: String,
    text: String,
}

impl Data {
    /// Parses, checksums and validates one raw data pack.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let document = trim_newlines(bytes);
        if document.len() > MAX_DOCUMENT_BYTES {
            return Err("游戏资料包超过大小限制".into());
        }
        let (payload, expected) = checksum_parts(document)?;
        let actual = sha256_hex(&payload);
        if actual != expected {
            return Err("游戏资料包校验和不匹配".into());
        }
        let document: Document = serde_json::from_slice(document)
            .map_err(|error| format!("游戏资料包格式无效：{error}"))?;
        Self::from_document(document)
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

    /// Returns the growth rules projected into the pack.
    pub fn growth(&self) -> &Growth {
        &self.growth
    }

    /// Returns every entry in one category.
    pub fn entries(&self, category: Category) -> &[Entry] {
        &self.sections[category as usize]
    }

    /// Returns the entry named by an opaque reference.
    pub fn entry(&self, entry: EntryRef) -> &Entry {
        &self.sections[entry.category as usize][entry.index]
    }

    /// Returns the Chinese name named by an opaque reference.
    pub fn name(&self, entry: EntryRef) -> &str {
        self.entry(entry).name()
    }

    /// Returns the first entry with a matching slug in one category.
    pub fn by_slug(&self, category: Category, slug: &str) -> Option<EntryRef> {
        self.sections[category as usize]
            .iter()
            .position(|entry| entry.slug == slug)
            .map(|index| EntryRef { category, index })
    }

    /// Returns the first entry with a matching slug across any category.
    pub fn find_slug(&self, slug: &str) -> Option<EntryRef> {
        Category::ALL.into_iter().find_map(|category| {
            self.sections[category as usize]
                .iter()
                .position(|entry| entry.slug == slug)
                .map(|index| EntryRef { category, index })
        })
    }

    /// Returns the first entry with a matching player-facing name in one category.
    pub fn find_name(&self, category: Category, name: &str) -> Option<EntryRef> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.sections[category as usize]
            .iter()
            .position(|entry| entry.name == name)
            .map(|index| EntryRef { category, index })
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

    /// Returns the domains whose reward preview lists one artifact set.
    pub fn artifact_domains(&self, artifact: EntryRef) -> Vec<EntryRef> {
        let name = self.entry(artifact).name();
        self.sections[Category::Domains as usize]
            .iter()
            .enumerate()
            .filter(|(_, domain)| {
                domain
                    .detail("rewardPreview")
                    .and_then(Value::as_array)
                    .is_some_and(|rewards| {
                        rewards
                            .iter()
                            .any(|reward| reward.get("name").and_then(Value::as_str) == Some(name))
                    })
            })
            .map(|(index, _)| EntryRef {
                category: Category::Domains,
                index,
            })
            .collect()
    }

    /// Returns every achievement that belongs to one achievement group.
    pub fn achievement_group_members(&self, group: EntryRef) -> Vec<EntryRef> {
        let name = self.entry(group).name();
        self.sections[Category::Achievements as usize]
            .iter()
            .enumerate()
            .filter(|(_, achievement)| {
                achievement.detail_text("achievementGroupName") == Some(name)
            })
            .map(|(index, _)| EntryRef {
                category: Category::Achievements,
                index,
            })
            .collect()
    }

    /// Returns the characters and weapons whose ascension or talent costs include a material.
    pub fn material_users(&self, material: EntryRef) -> MaterialUsers {
        let entry = self.entry(material);
        let id = entry.internal_id();
        let name = entry.name();
        let mut characters = self.matching_users(Category::Characters, id, name);
        let talent_users = self.sections[Category::Talents as usize]
            .iter()
            .filter(|entry| cost_includes(entry.detail("costs"), id, name))
            .filter_map(|entry| self.by_slug(Category::Characters, entry.slug()))
            .collect::<Vec<_>>();
        characters.extend(talent_users);
        characters.sort_unstable();
        characters.dedup();
        MaterialUsers {
            characters,
            weapons: self.matching_users(Category::Weapons, id, name),
        }
    }

    fn matching_users(&self, category: Category, id: Option<i64>, name: &str) -> Vec<EntryRef> {
        self.sections[category as usize]
            .iter()
            .enumerate()
            .filter(|(_, entry)| cost_includes(entry.detail("costs"), id, name))
            .map(|(index, _)| EntryRef { category, index })
            .collect()
    }

    /// Silently resolves a GOOD key; unknown keys return `None` for caller fallback.
    pub fn by_good_key(&self, key: &str) -> Option<EntryRef> {
        self.good_keys.get(key).copied()
    }

    /// Silently resolves an internal ID inside one category.
    pub fn by_internal_id(&self, category: Category, id: i64) -> Option<EntryRef> {
        self.internal_ids.get(&(category, id)).copied()
    }

    /// Silently resolves any achievement stage ID.
    pub fn achievement_by_id(&self, id: i64) -> Option<EntryRef> {
        self.achievement_ids.get(&id).copied()
    }

    /// Searches Chinese names, titles, tags, sources and effect text.
    pub fn search(&self, query: &str) -> Vec<EntryRef> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let terms = query.split_whitespace().collect::<Vec<_>>();
        let mut hits = self
            .search
            .iter()
            .filter(|item| terms.iter().all(|term| item.text.contains(term)))
            .map(|item| (search_rank(&item.name, &query, &terms), item.entry))
            .collect::<Vec<_>>();
        hits.sort_by_key(|(rank, entry)| (*rank, *entry));
        hits.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Computes a character's panel stats for one level and ascension phase.
    pub fn character_stats(
        &self,
        slug: &str,
        level: u8,
        phase: u8,
    ) -> Result<CharacterStats, String> {
        let stat = self
            .stats
            .characters
            .get(slug)
            .ok_or_else(|| format!("游戏资料包未收录角色属性：{slug}"))?;
        let caps = promotion_caps(&stat.promotion)?;
        let index = validate_progress(level, phase, &caps)?;
        let promotion = &stat.promotion[index];
        let hp =
            stat.base.hp * curve(&self.curves.characters, level, &stat.curve.hp)? + promotion.hp;
        let attack = stat.base.attack * curve(&self.curves.characters, level, &stat.curve.attack)?
            + promotion.attack;
        let defense = stat.base.defense
            * curve(&self.curves.characters, level, &stat.curve.defense)?
            + promotion.defense;
        Ok(CharacterStats {
            hp,
            attack,
            defense,
            crit_rate: stat.base.critrate,
            crit_damage: stat.base.critdmg,
            specialized: self.specialized(
                Category::Characters,
                slug,
                stat.specialized.as_str(),
                promotion.specialized,
            ),
        })
    }

    /// Computes a weapon's base attack and secondary stat for one level and ascension phase.
    pub fn weapon_stats(&self, slug: &str, level: u8, phase: u8) -> Result<WeaponStats, String> {
        let stat = self
            .stats
            .weapons
            .get(slug)
            .ok_or_else(|| format!("游戏资料包未收录武器属性：{slug}"))?;
        let caps = promotion_caps(&stat.promotion)?;
        let index = validate_progress(level, phase, &caps)?;
        let promotion = &stat.promotion[index];
        let attack = stat.base.attack * curve(&self.curves.weapons, level, &stat.curve.attack)?
            + promotion.attack;
        let specialized = stat.base.specialized
            * curve(&self.curves.weapons, level, &stat.curve.specialized)?
            + promotion.specialized;
        Ok(WeaponStats {
            attack,
            specialized: self.specialized(
                Category::Weapons,
                slug,
                stat.specialized.as_str(),
                specialized,
            ),
        })
    }

    /// Returns one character's maximum level for each ascension phase.
    pub fn character_level_caps(&self, slug: &str) -> Result<Vec<u8>, String> {
        let stat = self
            .stats
            .characters
            .get(slug)
            .ok_or_else(|| format!("游戏资料包未收录角色属性：{slug}"))?;
        promotion_caps(&stat.promotion)
    }

    /// Returns one weapon's maximum level for each ascension phase.
    pub fn weapon_level_caps(&self, slug: &str) -> Result<Vec<u8>, String> {
        let stat = self
            .stats
            .weapons
            .get(slug)
            .ok_or_else(|| format!("游戏资料包未收录武器属性：{slug}"))?;
        promotion_caps(&stat.promotion)
    }

    /// Returns one enemy's elemental and physical resistances in display order.
    pub fn enemy_resistances(&self, slug: &str) -> Result<Vec<Resistance>, String> {
        let stat = self
            .stats
            .enemies
            .get(slug)
            .ok_or_else(|| format!("游戏资料包未收录敌人属性：{slug}"))?;
        Ok(ENEMY_RESISTANCE_ORDER
            .iter()
            .filter_map(|(key, label)| {
                stat.resistance.get(*key).map(|value| Resistance {
                    key,
                    label,
                    value: *value,
                })
            })
            .collect())
    }

    /// Returns one weapon's refinement description and values for ranks 1–5.
    pub fn weapon_refinement(&self, slug: &str, rank: u8) -> Result<Refinement, String> {
        if !(1..=5).contains(&rank) {
            return Err("精炼阶数须为 1 至 5".into());
        }
        let entry = self
            .by_slug(Category::Weapons, slug)
            .map(|entry| self.entry(entry))
            .ok_or_else(|| format!("游戏资料包未收录武器：{slug}"))?;
        let key = format!("r{rank}");
        let refinement = entry
            .detail(&key)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("游戏资料包缺少武器精炼 {rank} 阶数据"))?;
        let description = refinement
            .get("description")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("游戏资料包缺少武器精炼 {rank} 阶说明"))?
            .to_owned();
        let values = refinement
            .get("values")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
        Ok(Refinement {
            description,
            values,
        })
    }

    /// Returns one character talent's formatted multiplier rows for levels 1–15.
    pub fn talent_rows(
        &self,
        slug: &str,
        talent: Talent,
        level: u8,
    ) -> Result<Vec<TalentRow>, String> {
        if level == 0 || level > TALENT_MAX_LEVEL {
            return Err(format!("天赋等级须为 1 至 {TALENT_MAX_LEVEL}"));
        }
        let entry = self
            .by_slug(Category::Talents, slug)
            .map(|entry| self.entry(entry))
            .ok_or_else(|| format!("游戏资料包未收录角色天赋：{slug}"))?;
        let labels = entry
            .detail(talent.key())
            .and_then(Value::as_object)
            .and_then(|combat| combat.get("attributes"))
            .and_then(Value::as_object)
            .and_then(|attributes| attributes.get("labels"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("游戏资料包缺少{}倍率标签", talent.label()))?;
        let params = self
            .stats
            .talents
            .get(slug)
            .and_then(|talents| talents.get(talent.key()))
            .ok_or_else(|| format!("游戏资料包缺少{}倍率数值", talent.label()))?;
        labels
            .iter()
            .map(|label| {
                let label = label
                    .as_str()
                    .ok_or_else(|| format!("{}倍率标签格式无效", talent.label()))?;
                render_talent_row(label, params, usize::from(level))
            })
            .collect()
    }

    fn specialized(
        &self,
        category: Category,
        slug: &str,
        stat: &str,
        value: f64,
    ) -> Option<Specialized> {
        if stat.trim().is_empty() {
            return None;
        }
        let label = self
            .by_slug(category, slug)
            .map(|entry| self.entry(entry))
            .and_then(|entry| {
                entry
                    .detail_text(match category {
                        Category::Characters => "substatText",
                        Category::Weapons => "mainStatText",
                        _ => return None,
                    })
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| stat.to_owned());
        Some(Specialized {
            stat: stat.to_owned(),
            label,
            percent: is_percentage_stat(stat),
            value,
        })
    }

    fn from_document(document: Document) -> Result<Self, String> {
        if document.format != FORMAT {
            return Err(format!("游戏资料包格式不受支持：{}", document.format));
        }
        if document.version != SCHEMA_VERSION {
            return Err(format!(
                "游戏资料包版本不受支持：{}（期望 {SCHEMA_VERSION}）",
                document.version
            ));
        }
        for (field, value) in [
            ("gameVersion", document.game_version.as_str()),
            ("sourceRevision", document.source_revision.as_str()),
            ("generatedAt", document.generated_at.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(format!("游戏资料包缺少 {field}"));
            }
        }
        if document.stats.characters.is_empty()
            || document.stats.weapons.is_empty()
            || document.stats.talents.is_empty()
        {
            return Err("游戏资料包缺少角色、武器或天赋属性数据".into());
        }
        if document.curves.characters.is_empty() || document.curves.weapons.is_empty() {
            return Err("游戏资料包缺少角色或武器成长曲线".into());
        }

        let growth_document = document.growth;
        let sections = [
            document.characters,
            document.talents,
            document.constellations,
            document.weapons,
            document.artifacts,
            document.materials,
            document.domains,
            document.enemies,
            document.achievements,
            document.achievementgroups,
            document.foods,
            document.crafts,
        ];
        validate_sections(&sections, document.counts)?;
        let indexes = build_indexes(&sections);
        let growth = Growth::build(&sections, growth_document)?;
        Ok(Self {
            game_version: document.game_version,
            source_revision: document.source_revision,
            generated_at: document.generated_at,
            sections,
            stats: document.stats,
            curves: document.curves,
            search: indexes.search,
            good_keys: indexes.good_keys,
            internal_ids: indexes.internal_ids,
            achievement_ids: indexes.achievement_ids,
            growth,
        })
    }
}

fn validate_sections(sections: &[Vec<Entry>; 12], counts: Counts) -> Result<(), String> {
    for (category, entries) in Category::ALL.into_iter().zip(sections) {
        let declared = counts.get(category);
        if declared != entries.len() {
            return Err(format!(
                "游戏资料包目录不完整：{}计数 {declared} 与实际 {} 不符",
                category.label(),
                entries.len()
            ));
        }
        if entries.len() < category.minimum() {
            return Err(format!(
                "游戏资料包目录不完整：{}仅 {} 项，少于最低 {} 项",
                category.label(),
                entries.len(),
                category.minimum()
            ));
        }
        for entry in entries {
            if entry.slug.trim().is_empty() {
                return Err(format!("{}目录包含缺少 slug 的条目", category.label()));
            }
            if entry.name.trim().is_empty() {
                return Err(format!(
                    "{}目录包含缺少名称的条目：{}",
                    category.label(),
                    entry.slug
                ));
            }
            if entry.id.is_none() {
                return Err(format!(
                    "{}目录包含缺少内部 ID 的条目：{}",
                    category.label(),
                    entry.slug
                ));
            }
        }
    }
    Ok(())
}

struct Indexes {
    search: Vec<SearchItem>,
    good_keys: BTreeMap<String, EntryRef>,
    internal_ids: BTreeMap<(Category, i64), EntryRef>,
    achievement_ids: BTreeMap<i64, EntryRef>,
}

fn build_indexes(sections: &[Vec<Entry>; 12]) -> Indexes {
    let mut good_keys = BTreeMap::new();
    let mut internal_ids = BTreeMap::new();
    let mut achievement_ids = BTreeMap::new();
    let mut search = Vec::new();
    for category in Category::ALL {
        for (index, entry) in sections[category as usize].iter().enumerate() {
            let reference = EntryRef { category, index };
            if let Some(id) = entry.id {
                internal_ids.insert((category, id), reference);
            }
            if category == Category::Achievements {
                for id in &entry.ids {
                    achievement_ids.insert(*id, reference);
                }
            }
            if let Some(key) = entry.good_key() {
                good_keys.entry(key.to_owned()).or_insert(reference);
            }
            search.push(SearchItem {
                entry: reference,
                name: entry.name.to_lowercase(),
                text: search_text(entry),
            });
        }
    }
    Indexes {
        search,
        good_keys,
        internal_ids,
        achievement_ids,
    }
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

/// One weapon refinement's description and substituted values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refinement {
    pub description: String,
    pub values: Vec<String>,
}

/// One character talent that exposes multiplier rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Talent {
    NormalAttack,
    ElementalSkill,
    ElementalBurst,
}

impl Talent {
    /// Returns the upstream combat key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::NormalAttack => "combat1",
            Self::ElementalSkill => "combat2",
            Self::ElementalBurst => "combat3",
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
        Self::open_with(app_data.encyclopedia_path(), local_override())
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

    /// Deletes the downloaded pack and falls back to the bundled baseline.
    ///
    /// The cache is first renamed to a sibling file and only then removed, so a
    /// failed removal can restore the original name and keep the previous pack.
    /// Only `<data>/encyclopedia.json` is touched; the database, image cache and
    /// settings stay as they are.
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
        let data = bundled_data()
            .map_err(|error| format!("读取内置资料包失败：{error}；资料包缓存保持不变"))?;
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
        let url = data_url();
        match local_override {
            Ok(Some(path)) => {
                let data = fs::read(&path)
                    .map_err(|error| format!("读取自定义游戏资料包失败：{error}"))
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
                let message = format!(
                    "无法更新游戏资料包：{error}；已继续使用{}",
                    self.status().source.label()
                );
                self.update_status(|status| {
                    status.checked_at = Some(now);
                    status.warning = Some(message.clone());
                    status.updating = false;
                });
                RefreshOutcome::Failed(message)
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
        let document = std::str::from_utf8(trim_newlines(bytes))
            .map_err(|error| format!("游戏资料包不是有效的 UTF-8：{error}"))?;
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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    characters: usize,
    talents: usize,
    constellations: usize,
    weapons: usize,
    artifacts: usize,
    materials: usize,
    domains: usize,
    enemies: usize,
    achievements: usize,
    achievementgroups: usize,
    foods: usize,
    crafts: usize,
}

impl Counts {
    fn get(self, category: Category) -> usize {
        match category {
            Category::Characters => self.characters,
            Category::Talents => self.talents,
            Category::Constellations => self.constellations,
            Category::Weapons => self.weapons,
            Category::Artifacts => self.artifacts,
            Category::Materials => self.materials,
            Category::Domains => self.domains,
            Category::Enemies => self.enemies,
            Category::Achievements => self.achievements,
            Category::AchievementGroups => self.achievementgroups,
            Category::Foods => self.foods,
            Category::Crafts => self.crafts,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    format: String,
    version: u32,
    game_version: String,
    source_revision: String,
    generated_at: String,
    counts: Counts,
    characters: Vec<Entry>,
    talents: Vec<Entry>,
    constellations: Vec<Entry>,
    weapons: Vec<Entry>,
    artifacts: Vec<Entry>,
    materials: Vec<Entry>,
    domains: Vec<Entry>,
    enemies: Vec<Entry>,
    achievements: Vec<Entry>,
    achievementgroups: Vec<Entry>,
    foods: Vec<Entry>,
    crafts: Vec<Entry>,
    stats: Stats,
    curves: Curves,
    growth: GrowthDocument,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrowthDocument {
    #[serde(default)]
    character_experience: Vec<u32>,
    #[serde(default)]
    weapon_experience: Vec<Vec<u32>>,
    #[serde(default)]
    characters: Vec<GrowthCharacterDocument>,
    #[serde(default)]
    weapons: Vec<GrowthWeaponDocument>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrowthCharacterDocument {
    key: String,
    slug: String,
    #[serde(default)]
    talent_slug: String,
    name: String,
    #[serde(default)]
    wonderland: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrowthWeaponDocument {
    key: String,
    slug: String,
    name: String,
    #[serde(default)]
    rarity: u8,
    #[serde(default)]
    quest_levels: Vec<u8>,
}

impl Growth {
    fn build(sections: &[Vec<Entry>; 12], document: GrowthDocument) -> Result<Self, String> {
        if document.character_experience.len() != 90 {
            return Err("游戏资料包角色经验曲线必须包含 90 级".into());
        }
        if document.weapon_experience.len() != 5
            || document
                .weapon_experience
                .iter()
                .any(|curve| !matches!(curve.len(), 70 | 90))
        {
            return Err("游戏资料包武器经验曲线必须覆盖 1 至 5 星".into());
        }
        if document.characters.is_empty() || document.weapons.is_empty() {
            return Err("游戏资料包养成规则为空".into());
        }
        let entry_by_slug = |category: Category| {
            sections[category as usize]
                .iter()
                .map(|entry| (entry.slug(), entry))
                .collect::<BTreeMap<_, _>>()
        };
        let characters = entry_by_slug(Category::Characters);
        let talents = entry_by_slug(Category::Talents);
        let weapons = entry_by_slug(Category::Weapons);
        let materials = sections[Category::Materials as usize]
            .iter()
            .filter_map(|entry| {
                let id = i32::try_from(entry.internal_id()?).ok()?;
                Some((id, entry.name().to_owned()))
            })
            .collect();
        let mut growth_characters = Vec::with_capacity(document.characters.len());
        let mut keys = std::collections::BTreeSet::new();
        for character in document.characters {
            if !keys.insert(character.key.clone()) {
                return Err(format!("游戏资料包养成角色重复：{}", character.key));
            }
            let source = characters
                .get(character.slug.as_str())
                .ok_or_else(|| format!("游戏资料包缺少养成角色：{}", character.slug))?;
            let ascension = cost_steps(source.detail("costs"), "ascend", &[1, 2, 3, 4, 5, 6]);
            let talents = if character.talent_slug.is_empty() {
                Vec::new()
            } else {
                let source = talents
                    .get(character.talent_slug.as_str())
                    .ok_or_else(|| format!("游戏资料包缺少养成天赋：{}", character.talent_slug))?;
                cost_steps(source.detail("costs"), "lvl", &[2, 3, 4, 5, 6, 7, 8, 9, 10])
            };
            growth_characters.push(GrowthCharacter {
                key: character.key,
                name: character.name,
                wonderland: character.wonderland,
                ascension,
                talents,
            });
        }
        let mut growth_weapons = Vec::with_capacity(document.weapons.len());
        let mut keys = std::collections::BTreeSet::new();
        for weapon in document.weapons {
            if !keys.insert(weapon.key.clone()) {
                return Err(format!("游戏资料包养成武器重复：{}", weapon.key));
            }
            let source = weapons
                .get(weapon.slug.as_str())
                .ok_or_else(|| format!("游戏资料包缺少养成武器：{}", weapon.slug))?;
            let ascension = cost_steps(source.detail("costs"), "ascend", &[1, 2, 3, 4, 5, 6]);
            growth_weapons.push(GrowthWeapon {
                key: weapon.key,
                name: weapon.name,
                rarity: weapon.rarity,
                quest_levels: weapon.quest_levels,
                ascension,
            });
        }
        Ok(Self {
            character_experience: document.character_experience,
            weapon_experience: document.weapon_experience,
            characters: growth_characters,
            weapons: growth_weapons,
            materials,
        })
    }
}

fn cost_steps(source: Option<&Value>, prefix: &str, numbers: &[u32]) -> Vec<Vec<(i32, u32)>> {
    let Some(Value::Object(costs)) = source else {
        return Vec::new();
    };
    numbers
        .iter()
        .copied()
        .map(|number| {
            let key = format!("{prefix}{number}");
            costs
                .get(&key)
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |items| {
                    items
                        .iter()
                        .filter_map(|item| {
                            let id = i32::try_from(item.get("id")?.as_i64()?).ok()?;
                            let count = u32::try_from(item.get("count")?.as_u64()?).ok()?;
                            Some((id, count))
                        })
                        .collect()
                })
        })
        .collect()
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Stats {
    #[serde(default)]
    characters: BTreeMap<String, CharacterStat>,
    #[serde(default)]
    weapons: BTreeMap<String, WeaponStat>,
    #[serde(default)]
    talents: BTreeMap<String, BTreeMap<String, BTreeMap<String, Vec<f64>>>>,
    #[serde(default)]
    enemies: BTreeMap<String, EnemyStat>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct EnemyStat {
    #[serde(default)]
    resistance: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Deserialize)]
struct CharacterStat {
    base: BaseStats,
    curve: CharacterCurve,
    #[serde(default)]
    specialized: String,
    #[serde(default)]
    promotion: Vec<Promotion>,
}

#[derive(Clone, Debug, Deserialize)]
struct BaseStats {
    #[serde(default)]
    hp: f64,
    #[serde(default)]
    attack: f64,
    #[serde(default)]
    defense: f64,
    #[serde(default)]
    critrate: f64,
    #[serde(default)]
    critdmg: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct CharacterCurve {
    hp: String,
    attack: String,
    defense: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Promotion {
    #[serde(default)]
    maxlevel: u8,
    #[serde(default)]
    hp: f64,
    #[serde(default)]
    attack: f64,
    #[serde(default)]
    defense: f64,
    #[serde(default)]
    specialized: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct WeaponStat {
    base: WeaponBase,
    curve: WeaponCurve,
    #[serde(default)]
    specialized: String,
    #[serde(default)]
    promotion: Vec<WeaponPromotion>,
}

#[derive(Clone, Debug, Deserialize)]
struct WeaponBase {
    #[serde(default)]
    attack: f64,
    #[serde(default)]
    specialized: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct WeaponCurve {
    attack: String,
    specialized: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct WeaponPromotion {
    #[serde(default)]
    maxlevel: u8,
    #[serde(default)]
    attack: f64,
    #[serde(default)]
    specialized: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Curves {
    #[serde(default)]
    characters: BTreeMap<u32, BTreeMap<String, f64>>,
    #[serde(default)]
    weapons: BTreeMap<u32, BTreeMap<String, f64>>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    fetched_at: u64,
    document: String,
}

fn search_rank(name: &str, query: &str, terms: &[&str]) -> u8 {
    if name == query {
        0
    } else if name.starts_with(query) {
        1
    } else if name.contains(query) || terms.iter().all(|term| name.contains(term)) {
        2
    } else {
        3
    }
}

fn search_text(entry: &Entry) -> String {
    let mut text = entry.name.to_lowercase();
    text.push(' ');
    if !entry.title.is_empty() {
        text.push_str(&entry.title.to_lowercase());
        text.push(' ');
    }
    append_search_fields(&entry.details, &mut text);
    text
}

fn append_search_fields(fields: &BTreeMap<String, Value>, text: &mut String) {
    for (key, value) in fields {
        if SEARCH_FIELDS.contains(&key.as_str())
            || matches!(key.as_str(), "r1" | "r2" | "r3" | "r4" | "r5")
            || matches!(key.as_str(), "suspicious" | "normal" | "delicious")
        {
            append_search_value(value, text);
        }
    }
}

fn append_search_value(value: &Value, text: &mut String) {
    match value {
        Value::String(value) => {
            text.push_str(&value.to_lowercase());
            text.push(' ');
        }
        Value::Array(values) => {
            for value in values {
                append_search_value(value, text);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                if matches!(
                    key.as_str(),
                    "description" | "effect" | "values" | "name" | "title"
                ) {
                    append_search_value(value, text);
                }
            }
        }
        _ => {}
    }
}

fn promotion_caps<T>(promotion: &[T]) -> Result<Vec<u8>, String>
where
    T: PromotionRow,
{
    if promotion.is_empty() {
        return Err("游戏资料包缺少突破阶段数据".into());
    }
    Ok(promotion.iter().map(PromotionRow::max_level).collect())
}

trait PromotionRow {
    fn max_level(&self) -> u8;
}

impl PromotionRow for Promotion {
    fn max_level(&self) -> u8 {
        self.maxlevel
    }
}

impl PromotionRow for WeaponPromotion {
    fn max_level(&self) -> u8 {
        self.maxlevel
    }
}

fn validate_progress(level: u8, phase: u8, caps: &[u8]) -> Result<usize, String> {
    let index = usize::from(phase);
    let cap = *caps
        .get(index)
        .ok_or_else(|| format!("突破阶段须为 0 至 {}", caps.len().saturating_sub(1)))?;
    // A player may ascend at the old cap and stay there, so both neighbouring
    // phases accept the boundary level.
    let minimum = index.checked_sub(1).map_or(1, |previous| caps[previous]);
    if !(minimum..=cap).contains(&level) {
        return Err(format!("此突破阶段的等级须为 {minimum} 至 {cap}"));
    }
    Ok(index)
}

fn cost_includes(costs: Option<&Value>, id: Option<i64>, name: &str) -> bool {
    let Some(Value::Object(groups)) = costs else {
        return false;
    };
    groups.values().any(|group| {
        group.as_array().is_some_and(|items| {
            items.iter().any(|item| {
                id.is_some_and(|id| item.get("id").and_then(Value::as_i64) == Some(id))
                    || item.get("name").and_then(Value::as_str) == Some(name)
            })
        })
    })
}

fn curve(
    curves: &BTreeMap<u32, BTreeMap<String, f64>>,
    level: u8,
    key: &str,
) -> Result<f64, String> {
    curves
        .get(&u32::from(level))
        .and_then(|row| row.get(key))
        .copied()
        .ok_or_else(|| format!("游戏资料包缺少 {level} 级成长曲线"))
}

fn is_percentage_stat(stat: &str) -> bool {
    !matches!(
        stat,
        "FIGHT_PROP_ELEMENT_MASTERY"
            | "FIGHT_PROP_BASE_ATTACK"
            | "FIGHT_PROP_BASE_HP"
            | "FIGHT_PROP_BASE_DEFENSE"
    )
}

fn render_talent_row(
    label: &str,
    params: &BTreeMap<String, Vec<f64>>,
    level: usize,
) -> Result<TalentRow, String> {
    let (name, template) = label.split_once('|').unwrap_or((label, ""));
    Ok(TalentRow {
        label: name.to_owned(),
        value: render_talent_template(template, params, level)?,
    })
}

fn render_talent_template(
    template: &str,
    params: &BTreeMap<String, Vec<f64>>,
    level: usize,
) -> Result<String, String> {
    let mut output = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        output.push_str(&rest[..start]);
        let end = rest[start..]
            .find('}')
            .map(|offset| start + offset)
            .ok_or("天赋倍率标签缺少右花括号")?;
        let placeholder = &rest[start + 1..end];
        let (name, format) = placeholder.split_once(':').unwrap_or((placeholder, ""));
        let value = params
            .get(name)
            .and_then(|values| values.get(level.saturating_sub(1)))
            .copied()
            .ok_or_else(|| format!("游戏资料包缺少天赋倍率参数：{name}"))?;
        output.push_str(&format_talent_value(value, format)?);
        rest = &rest[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

fn format_talent_value(value: f64, format: &str) -> Result<String, String> {
    let (scale, spec) = if let Some(spec) = format.strip_suffix('P') {
        (100.0, spec)
    } else {
        (1.0, format)
    };
    let scaled = value * scale;
    match spec {
        "" | "N" if scale > 1.0 => Ok(format!("{scaled:.1}%")),
        "" | "N" => Ok(trim_float(scaled)),
        "I" => Ok(format!("{scaled:.0}")),
        spec if spec.starts_with('F') => {
            let precision = spec[1..]
                .parse::<usize>()
                .map_err(|_| format!("天赋倍率格式无效：{format}"))?;
            let mut text = format!("{scaled:.precision$}");
            if scale > 1.0 {
                text.push('%');
            }
            Ok(text)
        }
        _ => Err(format!("天赋倍率格式无效：{format}")),
    }
}

pub fn trim_float(value: f64) -> String {
    let mut text = format!("{value}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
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
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

/// What `open` needs from a cache file before parsing its pack.
struct CacheMeta {
    fetched_at: u64,
    game_version: String,
}

/// Reads only the cache wrapper (download time and pack version), so the pack
/// itself is parsed on first use instead of at startup.
fn read_cache_meta(path: &Path) -> Result<Option<CacheMeta>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取本地游戏资料包缓存失败：{error}")),
    };
    if bytes.len() > MAX_DOCUMENT_BYTES * 2 {
        return Err("本地游戏资料包缓存超过大小限制".into());
    }
    let cache: CacheFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("本地游戏资料包缓存格式无效：{error}"))?;
    if cache.fetched_at == 0 {
        return Err("本地游戏资料包缓存缺少下载时间".into());
    }
    let game_version = document_game_version(cache.document.as_bytes())
        .ok_or_else(|| "本地游戏资料包缓存缺少 gameVersion".to_owned())?;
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
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取本地游戏资料包缓存失败：{error}")),
    };
    if bytes.len() > MAX_DOCUMENT_BYTES * 2 {
        return Err("本地游戏资料包缓存超过大小限制".into());
    }
    let cache: CacheFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("本地游戏资料包缓存格式无效：{error}"))?;
    if cache.fetched_at == 0 {
        return Err("本地游戏资料包缓存缺少下载时间".into());
    }
    let data = Data::parse(cache.document.as_bytes())
        .map_err(|error| format!("本地游戏资料包缓存无效：{error}"))?;
    Ok(Some((cache.fetched_at, Arc::new(data))))
}

fn write_cache(path: &Path, fetched_at: u64, document: &str) -> Result<(), String> {
    let cache = CacheFile {
        fetched_at,
        document: document.to_owned(),
    };
    let bytes =
        serde_json::to_vec(&cache).map_err(|error| format!("序列化游戏资料包缓存失败：{error}"))?;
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
        .unwrap_or("encyclopedia.json");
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
        .map_err(|error| format!("资料包夹具不是有效的 UTF-8：{error}"))?;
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
    use futures_util::StreamExt as _;

    if let Some(response) = fixture_response() {
        return response;
    }

    let client = reqwest::Client::builder()
        .user_agent("Genshin-Go")
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| format!("创建游戏资料包下载客户端失败：{error}"))?;
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("下载游戏资料包失败：{error}"))?;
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
        let chunk = chunk.map_err(|error| format!("读取游戏资料包失败：{error}"))?;
        if bytes.len() + chunk.len() > MAX_DOCUMENT_BYTES {
            return Err("游戏资料包超过大小限制".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
