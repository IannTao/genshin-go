//! Growth-plan domain (catalog, requirement math, projection and the narrow
//! `NativeGrowth` bridge in `growth/bridge.rs`; see
//! `docs/architecture/profile-domain.md` for cache/revision ownership).
pub(crate) mod bridge;
pub(crate) mod contracts;
pub(crate) mod projection;
mod store;
mod weapon;

use crate::{
    encyclopedia::{
        Data,
        entities::{CharacterDepots, Element, TalentCost},
        growth::{GrowthRule, PARITY_FEMALE_ID, PARITY_MALE_ID},
    },
    inventory,
};
use genshin_go_core::local_db::LocalDb;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::RangeInclusive};

const LEVEL_CAPS: [u8; 7] = [20, 40, 50, 60, 70, 80, 90];
const TALENT_CAPS: [u8; 7] = [1, 1, 2, 4, 6, 8, 10];
const MORA: i32 = 202;
const STELLA_FORTUNA: i32 = 104_300;
/// Standard ascension Mora of each character phase.
const CHARACTER_ASCENSION_MORA: [u32; 6] = [20_000, 40_000, 60_000, 80_000, 100_000, 120_000];
/// Talent upgrade Mora of levels two through ten.
const TALENT_MORA: [u32; 9] = [
    12_500, 17_500, 25_000, 30_000, 37_500, 120_000, 260_000, 450_000, 700_000,
];
const EXP_BOOKS: [(i32, &str, u32); 3] = [
    (104_003, "大英雄的经验", 20_000),
    (104_002, "冒险家的经验", 5_000),
    (104_001, "流浪者的经验", 1_000),
];

type MaterialCounts = BTreeMap<i32, u32>;
type Cost = Vec<(i32, u32)>;
type ExperienceMaterial = (i32, &'static str, u32);

#[derive(PartialEq, Eq)]
pub(crate) struct CapturedStock {
    captured_at: String,
    counts: MaterialCounts,
}

impl CapturedStock {
    fn load(db: &LocalDb, uid: &str, data: &Data) -> Result<Option<Self>, String> {
        let Some(snapshot) = inventory::latest_materials(db, uid)? else {
            return Ok(None);
        };
        let counts = snapshot
            .quantities
            .iter()
            .filter_map(|(key, &count)| {
                let entry = data.by_good_key(key)?;
                let id = i32::try_from(data.internal_id(entry)?).ok()?;
                Some((id, count))
            })
            .collect();
        Ok(Some(Self {
            captured_at: snapshot.captured_at,
            counts,
        }))
    }

    fn quantity(&self, id: i32) -> u32 {
        self.counts.get(&id).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Character,
    Weapon,
}

impl Kind {
    fn subject(self) -> &'static str {
        match self {
            Self::Character => "角色",
            Self::Weapon => "武器",
        }
    }

    fn experience_materials(self) -> &'static [ExperienceMaterial] {
        match self {
            Self::Character => &EXP_BOOKS,
            Self::Weapon => &weapon::ORES,
        }
    }
}

pub(crate) struct Catalog {
    #[expect(
        dead_code,
        reason = "kept for fallback material naming in growth projections"
    )]
    materials: BTreeMap<i32, String>,
    experience: Curves,
    items: Vec<Item>,
}

enum Curves {
    Character(Vec<u32>),
    Weapon(Vec<Vec<u32>>),
}

struct Item {
    key: String,
    name: String,
    ascension: Vec<Cost>,
    growth: Growth,
}

enum Growth {
    Weapon {
        rarity: u8,
        quest_levels: Vec<u8>,
    },
    Character {
        wonderland: bool,
        talents: Vec<Cost>,
    },
}

impl Catalog {
    #[expect(
        clippy::too_many_lines,
        reason = "one match keeps the typed character and weapon cost projections side by side"
    )]
    fn from_data(data: &Data, kind: Kind) -> Self {
        let catalog = data.catalog();
        let growth = data.growth();
        let materials: BTreeMap<i32, String> = catalog
            .materials
            .iter()
            .filter_map(|material| {
                i32::try_from(material.id.get())
                    .ok()
                    .map(|id| (id, material.name.clone()))
            })
            .collect();
        let material_ids: BTreeMap<&str, u32> = catalog
            .materials
            .iter()
            .map(|material| (material.key.as_str(), material.id.get()))
            .collect();
        let (items, experience) = match kind {
            Kind::Character => {
                let mut items = Vec::new();
                for character in &catalog.characters {
                    let ascension = character
                        .ascension_costs
                        .iter()
                        .map(|step| {
                            material_cost_step(
                                &step.materials,
                                &material_ids,
                                ascension_mora(&CHARACTER_ASCENSION_MORA, step.phase),
                            )
                        })
                        .collect::<Vec<Cost>>();
                    match &character.skill_depots {
                        CharacterDepots::Single(depot) => {
                            let rule = GrowthRule::for_character(character.id);
                            items.push(Item {
                                key: character.id.to_string(),
                                name: character.name.clone(),
                                ascension,
                                growth: Growth::Character {
                                    wonderland: matches!(
                                        rule,
                                        GrowthRule::ParityMale | GrowthRule::ParityFemale
                                    ),
                                    talents: talent_cost(&depot.talent_costs, &material_ids),
                                },
                            });
                        }
                        CharacterDepots::Traveler(traveler) => {
                            // Each element keeps its own cohesive talent depot and
                            // existing local growth key, so saved `traveler-702` ..
                            // `traveler-708` plans keep loading unchanged.
                            for depot in &traveler.skill_depots {
                                items.push(Item {
                                    key: depot.growth_key.as_key().to_owned(),
                                    name: format!("旅行者（{}元素）", element_label(depot.element)),
                                    ascension: ascension.clone(),
                                    growth: Growth::Character {
                                        wonderland: false,
                                        talents: talent_cost(
                                            &depot.skills.talent_costs,
                                            &material_ids,
                                        ),
                                    },
                                });
                            }
                        }
                    }
                }
                // The pack models the two Wonderland manekins as growth-rule
                // markers rather than skill-depot characters, so the planner
                // keeps their stable IDs and names from the typed rule API.
                for (id, name) in [
                    (PARITY_MALE_ID, "奇偶·男性"),
                    (PARITY_FEMALE_ID, "奇偶·女性"),
                ] {
                    let key = id.to_string();
                    if !items.iter().any(|item| item.key == key) {
                        items.push(Item {
                            key,
                            name: name.to_owned(),
                            ascension: Vec::new(),
                            growth: Growth::Character {
                                wonderland: true,
                                talents: Vec::new(),
                            },
                        });
                    }
                }
                let curve = (1..=100_u8)
                    .map(|level| {
                        growth
                            .and_then(|growth| growth.character_experience.cumulative(level).ok())
                            .unwrap_or_default()
                    })
                    .collect();
                (items, Curves::Character(curve))
            }
            Kind::Weapon => {
                let items = catalog
                    .weapons
                    .iter()
                    .map(|weapon| Item {
                        key: weapon.id.to_string(),
                        name: weapon.name.clone(),
                        ascension: weapon
                            .ascension_costs
                            .iter()
                            .map(|step| {
                                material_cost_step(
                                    &step.materials,
                                    &material_ids,
                                    weapon_mora(weapon.rarity.value(), step.phase),
                                )
                            })
                            .collect(),
                        growth: Growth::Weapon {
                            rarity: weapon.rarity.value(),
                            quest_levels: GrowthRule::for_weapon(weapon.id)
                                .quest_levels()
                                .map_or_else(Vec::new, <[u8]>::to_vec),
                        },
                    })
                    .collect();
                let curves = (1..=5_u8)
                    .map(|rarity| {
                        growth
                            .and_then(|growth| {
                                crate::encyclopedia::entities::Rarity::from_value(rarity)
                                    .ok()
                                    .and_then(|rarity| growth.weapon_experience.curve(rarity).ok())
                                    .map(|curve| curve.cumulative_by_level().to_vec())
                            })
                            .unwrap_or_default()
                    })
                    .collect();
                (items, Curves::Weapon(curves))
            }
        };
        Self {
            materials,
            experience,
            items,
        }
    }

    #[expect(
        dead_code,
        reason = "kept for fallback material naming in growth projections"
    )]
    fn material_name(&self, id: i32) -> &str {
        if id == STELLA_FORTUNA {
            "无主的命星"
        } else {
            self.materials.get(&id).map_or("未知材料", String::as_str)
        }
    }
}

fn talent_cost(talents: &[TalentCost], ids: &BTreeMap<&str, u32>) -> Vec<Cost> {
    talents
        .iter()
        .map(|step| material_cost_step(&step.materials, ids, talent_mora(step.level)))
        .collect::<Vec<Cost>>()
}

const fn element_label(element: Element) -> &'static str {
    match element {
        Element::Anemo => "风",
        Element::Geo => "岩",
        Element::Electro => "雷",
        Element::Hydro => "水",
        Element::Pyro => "火",
        Element::Cryo => "冰",
        Element::Dendro => "草",
    }
}

fn material_cost_step(
    materials: &[crate::encyclopedia::entities::MaterialCost],
    ids: &BTreeMap<&str, u32>,
    mora: Option<u32>,
) -> Cost {
    let mut step = materials
        .iter()
        .filter_map(|cost| {
            let id = i32::try_from(*ids.get(cost.material.as_str())?).ok()?;
            Some((id, cost.quantity))
        })
        .collect::<Cost>();
    if let Some(mora) = mora.filter(|mora| *mora > 0) {
        step.push((MORA, mora));
    }
    step
}

fn ascension_mora(table: &[u32; 6], phase: u8) -> Option<u32> {
    table.get(usize::from(phase).checked_sub(1)?).copied()
}

/// Returns the standard ascension Mora of one weapon rarity and phase.
///
/// One- and two-star weapons stop at phase four, so their last phases carry no
/// Mora row. The values mirror the v2 pack's `ascendN` costs.
fn weapon_mora(rarity: u8, phase: u8) -> Option<u32> {
    let table: &[u32; 6] = match rarity {
        1 => &[0, 5_000, 5_000, 10_000, 0, 0],
        2 => &[5_000, 5_000, 10_000, 15_000, 0, 0],
        3 => &[5_000, 10_000, 15_000, 20_000, 25_000, 30_000],
        4 => &[5_000, 15_000, 20_000, 30_000, 35_000, 45_000],
        _ => &[10_000, 20_000, 30_000, 45_000, 55_000, 65_000],
    };
    ascension_mora(table, phase)
}

fn talent_mora(level: u8) -> Option<u32> {
    TALENT_MORA.get(usize::from(level).checked_sub(2)?).copied()
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Progress {
    level: u8,
    phase: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    talents: Option<[u8; 3]>,
}

impl Progress {
    fn phase_level(self, levels: &[u8]) -> Result<u8, String> {
        let phase = usize::from(self.phase);
        levels
            .get(phase)
            .copied()
            .ok_or_else(|| format!("突破阶段须为 0 至 {}", levels.len() - 1))
    }

    fn level_bounds(self, caps: &[u8]) -> Result<RangeInclusive<u8>, String> {
        let cap = self.phase_level(caps)?;
        let phase = usize::from(self.phase);
        let min = phase.checked_sub(1).map_or(1, |previous| caps[previous]);
        Ok(min..=cap)
    }

    fn validate_character(self, wonderland: bool) -> Result<[u8; 3], String> {
        let bounds = self.level_bounds(&LEVEL_CAPS)?;
        let (min, cap) = (*bounds.start(), *bounds.end());
        let phase = usize::from(self.phase);
        let talents = self.talents.ok_or("缺少角色的基础天赋等级")?;
        let beyond_cap = phase == 6 && matches!(self.level, 95 | 100);
        if wonderland {
            if !(self.level == cap || beyond_cap) || talents != [TALENT_CAPS[phase]; 3] {
                return Err(format!(
                    "奇偶在此突破阶段的等级须为 {cap}{}，三项天赋须为 {}",
                    if phase == 6 { "、95 或 100" } else { "" },
                    TALENT_CAPS[phase]
                ));
            }
        } else {
            if !(beyond_cap || bounds.contains(&self.level)) {
                return Err(format!(
                    "此突破阶段的等级须为 {min} 至 {cap}{}",
                    if phase == 6 { "、95 或 100" } else { "" }
                ));
            }
            let talent_cap = TALENT_CAPS[phase];
            if talents
                .iter()
                .any(|level| !(1..=talent_cap).contains(level))
            {
                return Err(format!("此突破阶段的基础天赋等级须为 1 至 {talent_cap}"));
            }
        }
        Ok(talents)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Plan {
    current: Progress,
    target: Progress,
}

impl Plan {
    fn new(item: &Item) -> Self {
        let initial = Progress {
            level: if matches!(
                item.growth,
                Growth::Character {
                    wonderland: true,
                    ..
                }
            ) {
                20
            } else {
                1
            },
            phase: 0,
            talents: matches!(item.growth, Growth::Character { .. }).then_some([1; 3]),
        };
        Self {
            current: initial,
            target: initial,
        }
    }
}

#[derive(Default)]
struct Requirements {
    experience: Experience,
    materials: MaterialCounts,
}

#[derive(Clone, Copy, Default)]
struct Experience {
    needed: u32,
    rounded: u32,
}

impl Experience {
    fn for_levels(
        curve: &[u32],
        current: u8,
        target: u8,
        caps: &[u8],
        unit: u32,
    ) -> Result<Self, String> {
        let mut result = Self::default();
        let mut from = current;
        let ends = caps
            .iter()
            .copied()
            .filter(|&cap| cap > from && cap < target)
            .collect::<Vec<_>>();
        for to in ends.into_iter().chain(std::iter::once(target)) {
            let step = curve
                .get(usize::from(to - 1))
                .zip(curve.get(usize::from(from - 1)))
                .and_then(|(end, start)| end.checked_sub(*start))
                .ok_or("缺少对应的经验等级数据")?;
            result.needed += step;
            // EXP in excess of a cap can only be recovered in whole material units.
            result.rounded += step.next_multiple_of(unit);
            from = to;
        }
        Ok(result)
    }

    fn shortfall(
        self,
        materials: &[ExperienceMaterial],
        mut quantity: impl FnMut(i32) -> Result<u32, String>,
    ) -> Result<u64, String> {
        let available = materials
            .iter()
            .try_fold(0_u64, |total, &(id, _, experience)| {
                Ok::<_, String>(total + u64::from(experience) * u64::from(quantity(id)?))
            })?;
        Ok(u64::from(self.rounded).saturating_sub(available))
    }
}

impl Requirements {
    fn add(&mut self, id: i32, count: u32) {
        if count > 0 {
            *self.materials.entry(id).or_default() += count;
        }
    }

    fn add_steps(&mut self, costs: &[Cost], range: std::ops::Range<usize>) -> Result<(), String> {
        for step in costs.get(range).ok_or("缺少对应的突破或天赋材料数据")? {
            for &(id, count) in step {
                self.add(id, count);
            }
        }
        Ok(())
    }
}

fn requirements(catalog: &Catalog, item: &Item, plan: Plan) -> Result<Requirements, String> {
    match (&catalog.experience, &item.growth) {
        (
            Curves::Weapon(curves),
            Growth::Weapon {
                rarity,
                quest_levels,
            },
        ) => weapon::requirements(curves, *rarity, quest_levels, &item.ascension, plan),
        (
            Curves::Character(curve),
            Growth::Character {
                wonderland,
                talents,
            },
        ) => character_requirements(curve, &item.ascension, *wonderland, talents, plan),
        _ => Err("养成目录中的经验数据与计划类型不匹配".into()),
    }
}

fn character_requirements(
    curve: &[u32],
    ascension: &[Cost],
    wonderland: bool,
    talents: &[Cost],
    plan: Plan,
) -> Result<Requirements, String> {
    let Plan { current, target } = plan;
    let current_talents = current
        .validate_character(wonderland)
        .map_err(|error| format!("当前状态：{error}"))?;
    let target_talents = target
        .validate_character(wonderland)
        .map_err(|error| format!("目标状态：{error}"))?;
    if target.level < current.level
        || target.phase < current.phase
        || current_talents
            .into_iter()
            .zip(target_talents)
            .any(|(from, to)| to < from)
    {
        return Err("目标等级、突破阶段和各项天赋都不能低于当前状态".into());
    }

    let mut needed = Requirements::default();
    let stella = |level| match level {
        100 => 3,
        95 => 1,
        _ => 0,
    };
    needed.add(STELLA_FORTUNA, stella(target.level) - stella(current.level));
    if wonderland {
        return Ok(needed);
    }
    needed.experience = Experience::for_levels(
        curve,
        current.level.min(90),
        target.level.min(90),
        &LEVEL_CAPS,
        1_000,
    )?;
    needed.add(MORA, needed.experience.rounded / 5);
    needed.add_steps(
        ascension,
        usize::from(current.phase)..usize::from(target.phase),
    )?;
    if !talents.is_empty() {
        for (from, to) in current_talents.into_iter().zip(target_talents) {
            needed.add_steps(talents, usize::from(from - 1)..usize::from(to - 1))?;
        }
    }
    Ok(needed)
}
