//! Static catalog, search, and calculation surface of the game resource pack.
//!
//! This module never touches the filesystem, network, or cache. The runtime
//! hands it one validated pack and every browse query, cross-link, and
//! character/weapon calculation then stays purely in memory.

use genshin_data::container::GamePack;
use genshin_data::entities::{
    Achievement, AchievementGroup, ArtifactSet, Character, Craft, Domain, Enemy, EntityCatalog,
    Food, Material, Rarity, Weapon,
};
use genshin_data::growth::GrowthTable;
use genshin_data::keys::InternalId;
use genshin_data::{calc, entities};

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

    /// Returns the display product entry used as a crafting recipe's icon.
    pub fn craft_product(&self, craft: &Craft) -> Option<EntryRef> {
        let name = craft.name.trim();
        if name.is_empty() {
            return None;
        }
        [
            Category::Materials,
            Category::Foods,
            Category::ArtifactSets,
            Category::Weapons,
            Category::Enemies,
        ]
        .into_iter()
        .find_map(|category| self.find_name(category, name))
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

    /// Searches player-facing display text, including version numbers and
    /// Latin letters, across names, titles, effects and prose.
    ///
    /// The haystack still contains only display text, never GOOD keys, internal
    /// IDs or icon names. Normalization keeps Han characters, ASCII letters,
    /// digits, dots and hyphens so queries such as `4.2` and `5.0` work.
    pub fn search(&self, query: &str) -> Vec<EntryRef> {
        let mut terms = query
            .split_whitespace()
            .map(search_fold)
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
        let hit = |text: &str| search_fold(text).contains(term);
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
                            || hit(&achievement.version)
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

fn search_rank(name: &str, terms: &[String]) -> u8 {
    let folded = search_fold(name);
    let query = search_fold(&terms.join(""));
    if folded == query {
        0
    } else if folded.starts_with(&query) {
        1
    } else if folded.contains(&query) || terms.iter().any(|term| folded.contains(term)) {
        2
    } else {
        3
    }
}

/// Folds display text for search: keeps Han characters, ASCII letters, digits,
/// dots and hyphens while lowercasing Latin text so `4.2` and `5.0` match.
fn search_fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars() {
        if is_han(character)
            || character.is_ascii_alphanumeric()
            || character == '.'
            || character == '-'
        {
            folded.extend(character.to_lowercase());
        }
    }
    folded
}

/// Matches one display name while ignoring decorative punctuation such as
/// `「」` between its characters.
fn name_matches(text: &str, term: &str) -> bool {
    search_fold(text).contains(term)
}

const fn is_han(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
    )
}
