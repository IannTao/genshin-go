//! Conversion from merged source fields into the strong typed `genshin-data`
//! entities, growth table, and capture mapping tables.

#![expect(
    clippy::bind_instead_of_map,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::collapsible_if,
    clippy::map_unwrap_or,
    clippy::needless_borrows_for_generic_args,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::unnecessary_wraps,
    reason = "the conversion pass is intentionally a flat, auditable mapping over the full Genshin domain surface"
)]

use std::collections::{BTreeMap, BTreeSet};

use genshin_data::container::{
    ArtifactRow, CharacterRow, GameDataTables, SkillKind, SubAffixRow, TableId, WeaponRow,
};
use genshin_data::entities::{
    Achievement, AchievementGroup, AchievementStage, ArtifactPiece, ArtifactPieces, ArtifactSet,
    ArtifactSlotIcons, AscensionCost, AscensionIcon, Character, CharacterAscension,
    CharacterBaseStats, CharacterDepots, CombatSkill, Constellation, Craft, Domain, DomainType,
    Element, Enemy, EnemyType, EntityCatalog, Food, FoodFilter, FoodType, FoodVariant,
    FoodVariants, Icon, ItemRef, ItemStack, Material, MaterialCategory, MaterialCost, MonsterSpawn,
    MonsterType, PassiveTalent, Rarity, RefinementPassive, RewardPreview, ScalingLevel, SideIcon,
    SkillDepot, TalentCost, TravelerDepot, TravelerDepots, TravelerGrowthKey, Weapon,
    WeaponAscension, WeaponType,
};
use genshin_data::growth::{
    ARTIFACT_MAX_LEVEL, CHARACTER_MAX_LEVEL, ENEMY_MAX_LEVEL, GrowthRule, GrowthTable,
    MASTERLESS_STELLA_FORTUNA_ID, PARITY_FEMALE_ID, PARITY_MALE_ID, STARFANG_SWORD_LEVELS,
    WEAPON_MAX_LEVEL,
};
use genshin_data::keys::{
    ArtifactSetKey, CharacterKey, InternalId, MaterialKey, SlotKey, StatKey, WeaponKey,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::derive::{
    character_key, collision_suggestion, derive_key, material_key, material_variant_key,
    register_key, weapon_key,
};
use crate::error::GenError;
use crate::input::{
    CORE_AVATAR_CURVE, CORE_AVATAR_EXTRA_LEVEL, CORE_AVATAR_LEVEL, CORE_ENEMY_CURVE,
    CORE_RELIQUARY_AFFIX, CORE_RELIQUARY_LEVEL, CORE_WEAPON_CURVE, CORE_WEAPON_LEVEL,
    CoverageWarning, Domain as SourceDomain, SourceBundle, SourceName,
};
use crate::material_collision_allowlist::DUPLICATE_MATERIAL_BASE_KEYS;
use crate::merge::{Conflict, MergedRecord, merge_domain};
use crate::observation::{ObservationKind, ObservationSnapshot, validate_icon_url};

/// One special growth rule recorded in `core/growth-rules.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GrowthRuleEntry {
    /// Entity internal ID.
    pub id: u32,
    /// Stable rule key such as `standard` or `10000117`.
    pub rule: String,
    /// Fixed quest-milestone levels, empty for regular entries.
    pub levels: Vec<u8>,
}

/// `core/growth-rules.json` body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GrowthRulesDocument {
    /// File schema version.
    pub schema_version: u32,
    /// Stable domain name.
    pub domain: String,
    /// Special growth rules for characters and weapons.
    pub rules: Vec<GrowthRuleEntry>,
    /// Material consumed by the 95/100 levels.
    pub extra_level_material: u32,
    /// Fixed levels of the quest milestone weapon.
    pub starfang_levels: Vec<u8>,
    /// Parity character IDs.
    pub parity_ids: Vec<u32>,
    /// Highest character level.
    pub character_max_level: u8,
    /// Highest weapon level.
    pub weapon_max_level: u8,
    /// Highest enemy level.
    pub enemy_max_level: u16,
    /// Highest artifact level.
    pub artifact_max_level: u8,
}

/// Everything produced by one conversion pass.
#[derive(Clone, Debug)]
pub(crate) struct Converted {
    /// Strong typed entities.
    pub catalog: EntityCatalog,
    /// Strong typed growth table.
    pub growth: GrowthTable,
    /// Capture mapping tables.
    pub capture: GameDataTables,
    /// Growth rules document.
    pub growth_rules: GrowthRulesDocument,
    /// Field conflicts.
    pub conflicts: Vec<Conflict>,
    /// Coverage warnings.
    pub warnings: Vec<CoverageWarning>,
    /// Icons filled from the observation snapshot, keyed by report category.
    pub icons: BTreeMap<String, usize>,
}

/// Converts the merged sources into strong typed documents.
pub(crate) fn convert(bundle: &SourceBundle) -> Result<Converted, GenError> {
    let mut warnings = bundle.warnings.clone();
    let mut conflicts = Vec::new();

    let characters_domain = merge_domain(SourceDomain::Characters, bundle)?;
    conflicts.extend(characters_domain.conflicts);
    let mut character_records = characters_domain.records;
    drop_unreleased_records(
        SourceDomain::Characters,
        &mut character_records,
        bundle,
        &mut warnings,
    );
    drop_duplicate_character_rows(&mut character_records, &mut warnings);
    drop_skill_depotless_characters(&mut character_records, &mut warnings);

    let weapons_domain = merge_domain(SourceDomain::Weapons, bundle)?;
    conflicts.extend(weapons_domain.conflicts);
    let mut weapon_records = weapons_domain.records;
    drop_unreleased_records(
        SourceDomain::Weapons,
        &mut weapon_records,
        bundle,
        &mut warnings,
    );
    drop_duplicate_weapon_rows(&mut weapon_records, &mut warnings);

    let artifacts_domain = merge_domain(SourceDomain::ArtifactSets, bundle)?;
    conflicts.extend(artifacts_domain.conflicts);
    let mut artifact_records = artifacts_domain.records;
    drop_unreleased_records(
        SourceDomain::ArtifactSets,
        &mut artifact_records,
        bundle,
        &mut warnings,
    );

    let materials_domain = merge_domain(SourceDomain::Materials, bundle)?;
    conflicts.extend(materials_domain.conflicts);
    let mut material_records = materials_domain.records;
    exclude_known_unnamed_records(
        "materials",
        &mut material_records,
        KNOWN_UNNAMED_MATERIALS,
        &mut warnings,
    );

    let domains_domain = merge_domain(SourceDomain::Domains, bundle)?;
    conflicts.extend(domains_domain.conflicts);
    let mut domain_records = domains_domain.records;
    drop_unreleased_records(
        SourceDomain::Domains,
        &mut domain_records,
        bundle,
        &mut warnings,
    );

    let enemies_domain = merge_domain(SourceDomain::Enemies, bundle)?;
    conflicts.extend(enemies_domain.conflicts);
    let mut enemy_records = enemies_domain.records;
    drop_unreleased_records(
        SourceDomain::Enemies,
        &mut enemy_records,
        bundle,
        &mut warnings,
    );

    let achievements_domain = merge_domain(SourceDomain::Achievements, bundle)?;
    conflicts.extend(achievements_domain.conflicts);
    let mut achievement_records = achievements_domain.records;
    drop_unreleased_records(
        SourceDomain::Achievements,
        &mut achievement_records,
        bundle,
        &mut warnings,
    );

    let groups_domain = merge_domain(SourceDomain::AchievementGroups, bundle)?;
    conflicts.extend(groups_domain.conflicts);
    let mut group_records = groups_domain.records;
    drop_unreleased_records(
        SourceDomain::AchievementGroups,
        &mut group_records,
        bundle,
        &mut warnings,
    );

    let foods_domain = merge_domain(SourceDomain::Foods, bundle)?;
    conflicts.extend(foods_domain.conflicts);
    let mut food_records = foods_domain.records;
    drop_unreleased_records(
        SourceDomain::Foods,
        &mut food_records,
        bundle,
        &mut warnings,
    );

    let crafts_domain = merge_domain(SourceDomain::Crafts, bundle)?;
    conflicts.extend(crafts_domain.conflicts);
    let mut craft_records = crafts_domain.records;
    drop_unreleased_records(
        SourceDomain::Crafts,
        &mut craft_records,
        bundle,
        &mut warnings,
    );

    let mut icons = BTreeMap::new();
    if let Some(snapshot) = bundle.observation.as_ref() {
        patch_icons(
            &mut character_records,
            ObservationKind::Character,
            snapshot,
            &mut icons,
        );
        patch_icons(
            &mut weapon_records,
            ObservationKind::Weapon,
            snapshot,
            &mut icons,
        );
        patch_icons(
            &mut artifact_records,
            ObservationKind::ArtifactSet,
            snapshot,
            &mut icons,
        );
        patch_icons(
            &mut domain_records,
            ObservationKind::Domain,
            snapshot,
            &mut icons,
        );
        patch_icons(
            &mut enemy_records,
            ObservationKind::Enemy,
            snapshot,
            &mut icons,
        );
        patch_material_icons(&mut material_records, &craft_records, snapshot, &mut icons);
        patch_icons(
            &mut food_records,
            ObservationKind::Food,
            snapshot,
            &mut icons,
        );
        patch_icons(
            &mut group_records,
            ObservationKind::AchievementGroup,
            snapshot,
            &mut icons,
        );
    }
    for (records, domain) in [
        (&character_records, "characters"),
        (&weapon_records, "weapons"),
        (&artifact_records, "artifact-sets"),
        (&material_records, "materials"),
        (&domain_records, "domains"),
        (&enemy_records, "enemies"),
        (&achievement_records, "achievements"),
        (&group_records, "achievement-groups"),
        (&food_records, "foods"),
        (&craft_records, "crafts"),
    ] {
        validate_icon_urls(records, domain)?;
    }

    let material_keys = derive_material_keys(&material_records, &mut warnings)?;
    let material_names: BTreeMap<u32, String> = material_records
        .iter()
        .filter_map(|record| Some((record.id, record.trimmed(&["name"])?.to_owned())))
        .collect();
    let character_keys = derive_character_keys(&character_records)?;
    let weapon_keys = derive_simple_keys("weapons", &weapon_records, |record| {
        record
            .trimmed(&["englishName"])
            .map(|name| weapon_key(record.id, name))
    })?;
    let artifact_keys = derive_simple_keys("artifact-sets", &artifact_records, |record| {
        record.trimmed(&["englishName"]).map(derive_key)
    })?;

    let mut capture_skills = BTreeMap::new();
    let characters = build_characters(
        &character_records,
        &character_keys,
        &material_keys,
        &mut capture_skills,
        &mut warnings,
    )?;
    let weapons = build_weapons(&weapon_records, &weapon_keys, &material_keys, &mut warnings)?;
    let artifact_sets = build_artifact_sets(&artifact_records, &artifact_keys, &mut warnings)?;
    let materials = build_materials(
        &material_records,
        &material_keys,
        &domain_records,
        &mut warnings,
    )?;
    let domains = build_domains(&domain_records, &enemy_records, &mut warnings)?;
    let enemies = build_enemies(&enemy_records, &mut warnings)?;
    let achievement_groups =
        build_achievement_groups(&group_records, &material_names, &mut warnings)?;
    let achievements = build_achievements(&achievement_records, &mut warnings)?;
    let foods = build_foods(&food_records, &mut warnings)?;
    let crafts = build_crafts(&craft_records, &material_names, &mut warnings)?;

    let growth = build_growth(bundle, &mut warnings)?;
    let capture = build_capture(
        &characters,
        &weapons,
        &artifact_sets,
        &materials,
        &artifact_keys,
        &material_keys,
        &capture_skills,
        bundle,
        &mut warnings,
    );
    let growth_rules = build_growth_rules(&characters, &weapons);
    let catalog = EntityCatalog {
        characters,
        weapons,
        artifact_sets,
        materials,
        domains,
        enemies,
        achievements,
        achievement_groups,
        foods,
        crafts,
        growth_table: Some(growth.clone()),
    };
    catalog.validate()?;
    catalog.build_index()?;

    Ok(Converted {
        catalog,
        growth,
        capture,
        growth_rules,
        conflicts,
        warnings,
        icons,
    })
}

/// Fills missing `iconUrl` values from one observation category.
///
/// Domains match by entrance name first and fall back to the dungeon display
/// name; every other category matches by exact Chinese name. A record that
/// stays unmatched keeps its `iconName` and an empty `iconUrl`.
fn patch_icons(
    records: &mut [MergedRecord],
    kind: ObservationKind,
    snapshot: &ObservationSnapshot,
    icons: &mut BTreeMap<String, usize>,
) {
    for record in records {
        if record.trimmed(&["iconUrl"]).is_some() {
            continue;
        }
        let matched = if kind == ObservationKind::Domain {
            record
                .trimmed(&["entrance"])
                .and_then(|name| snapshot.icon_url(kind, name))
                .or_else(|| {
                    record
                        .trimmed(&["name"])
                        .and_then(|name| snapshot.icon_url(kind, name))
                })
        } else {
            record
                .trimmed(&["name"])
                .and_then(|name| snapshot.icon_url(kind, name))
        };
        if let Some(url) = matched {
            record.set_text("iconUrl", Some(url.to_owned()));
            *icons.entry(kind.count_key().to_owned()).or_default() += 1;
        }
    }
}

/// Fills material icons, including the synthesis-output fallback.
///
/// A synthesis material without its own icon reuses the icon of the material
/// produced by a recipe that consumes it. The fallback never invents a URL: it
/// only copies an icon that another material already resolved.
fn patch_material_icons(
    records: &mut [MergedRecord],
    crafts: &[MergedRecord],
    snapshot: &ObservationSnapshot,
    icons: &mut BTreeMap<String, usize>,
) {
    patch_icons(records, ObservationKind::Material, snapshot, icons);

    let resolved: BTreeMap<u32, String> = records
        .iter()
        .filter_map(|record| Some((record.id, record.trimmed(&["iconUrl"])?.to_owned())))
        .collect();
    let mut ingredient_products: BTreeMap<u32, u32> = BTreeMap::new();
    for craft in crafts {
        let Some(result) = craft.u32(&["resultItemId"]) else {
            continue;
        };
        let Some(items) = craft.json(&["recipe"]).and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let Some(id) = value_u32(item, &["id", "Id"]) else {
                continue;
            };
            ingredient_products.entry(id).or_insert(result);
        }
    }

    for record in records {
        if record.trimmed(&["iconUrl"]).is_some() {
            continue;
        }
        let Some(product) = ingredient_products.get(&record.id) else {
            continue;
        };
        let Some(url) = resolved.get(product) else {
            continue;
        };
        record.set_text("iconUrl", Some(url.clone()));
        *icons.entry("materials-synthesis".to_owned()).or_default() += 1;
    }
}

/// Rejects any merged `iconUrl` that is not HTTPS on an official host.
fn validate_icon_urls(records: &[MergedRecord], domain: &'static str) -> Result<(), GenError> {
    for record in records {
        let Some(url) = record.trimmed(&["iconUrl"]) else {
            continue;
        };
        validate_icon_url(url).map_err(|reason| GenError::IconUrlRejected {
            domain,
            name: record
                .trimmed(&["name"])
                .or_else(|| record.trimmed(&["entrance"]))
                .map_or_else(|| record.id.to_string(), ToOwned::to_owned),
            url: url.to_owned(),
            reason,
        })?;
    }
    Ok(())
}

/// Drops AnimeGameData-only rows that neither Snap.Metadata nor genshin-db
/// ships.
///
/// For every non-material domain, presence in either downstream source is the
/// explicit release signal. The 7.2 dump contains test avatars, discarded story
/// weapons, placeholder sets, and unreleased domains/monsters that have no
/// player-facing release record (and often no required field). A new row is
/// skipped with a coverage warning instead of aborting the build; a row present
/// in Snap or genshin-db is never dropped here.
fn drop_unreleased_records(
    domain: SourceDomain,
    records: &mut Vec<MergedRecord>,
    bundle: &SourceBundle,
    warnings: &mut Vec<CoverageWarning>,
) {
    let released: BTreeSet<u32> = [SourceName::SnapMetadata, SourceName::GenshinDb]
        .into_iter()
        .filter_map(|source| bundle.data.iter().find(|data| data.name == source))
        .flat_map(|data| data.records(domain).iter().map(|record| record.id))
        .collect();
    let mut dropped = Vec::new();
    records.retain(|record| {
        let named =
            record.trimmed(&["name"]).is_some() || record.trimmed(&["englishName"]).is_some();
        if released.contains(&record.id) && named {
            return true;
        }
        dropped.push(record.id);
        false
    });
    for id in dropped {
        warnings.push(CoverageWarning::new(
            domain.as_str(),
            Some(id),
            "source",
            "仅 AnimeGameData 存在或缺少汉英显示名称的未发布/测试条目，已跳过（见 docs/genshin-data-repository.md）",
        ));
    }
}

/// Special `奇偶` manekin avatars that genshin-db publishes without a talent or
/// constellation library (`manekin.json` / `manekina.json`).
///
/// They are growth-rule markers (`PARITY_MALE_ID` / `PARITY_FEMALE_ID`), not
/// playable skill-depot characters, so `core/growth-rules.json` keeps their IDs
/// while the encyclopedia catalog skips the character row with a warning.
const SKILL_DEPOTLESS_CHARACTERS: &[u32] = &[10_000_117, 10_000_118];

fn drop_skill_depotless_characters(
    records: &mut Vec<MergedRecord>,
    warnings: &mut Vec<CoverageWarning>,
) {
    for id in SKILL_DEPOTLESS_CHARACTERS {
        let present = records.iter().any(|record| record.id == *id);
        if !present {
            continue;
        }
        records.retain(|record| record.id != *id);
        warnings.push(CoverageWarning::new(
            "characters",
            Some(*id),
            "talents",
            "奇偶人偶没有天赋/命座库，仅作为成长规则 ID 使用，已跳过角色目录条目",
        ));
    }
}

/// Explicit character rows that duplicate a canonical row under one GOOD key.
///
/// GOOD v3 has one alias per character. `AnimeGameData` 7.2 (build
/// `CNRELWin7.2.0`) ships extra rows whose English names collide: male/female
/// Traveler variants, crossbow Traveler rows without an element, and `1009xxx`
/// test copies of Ineffa and Columbina. The canonical row is the lower,
/// released internal ID; the duplicates are skipped with a coverage warning.
/// An unlisted collision still reaches the fail-closed gate, so a new upstream
/// duplicate must be reviewed and added here explicitly.
const DUPLICATE_CHARACTER_ROWS: &[(u32, u32)] = &[
    (10_000_007, 10_000_005),
    (10_000_134, 10_000_005),
    (10_000_135, 10_000_005),
    (10_000_903, 10_000_116),
    (10_000_904, 10_000_125),
    (11_000_039, 11_000_017),
];

fn drop_duplicate_character_rows(
    records: &mut Vec<MergedRecord>,
    warnings: &mut Vec<CoverageWarning>,
) {
    for (duplicate, canonical) in DUPLICATE_CHARACTER_ROWS {
        let has_canonical = records.iter().any(|record| record.id == *canonical);
        let has_duplicate = records.iter().any(|record| record.id == *duplicate);
        if !has_canonical || !has_duplicate {
            continue;
        }
        records.retain(|record| record.id != *duplicate);
        warnings.push(CoverageWarning::new(
            "characters",
            Some(*duplicate),
            "key",
            format!("与 ID {canonical} 共享英文名与 GOOD 键，已保留 {canonical} 并跳过该重复行"),
        ));
    }
}

/// Explicit weapon rows that duplicate a canonical row with no distinct
/// `genshin-db` entry.
///
/// `11429` and `11506` are unreleased copies of "Sword of Narzissenkreuz" and
/// "Primordial Jade Cutter"; genshin-db publishes only the canonical IDs
/// `11428` and `11505`. Skipping them keeps one stable GOOD key per released
/// weapon; any other duplicate still fails the key gate.
const DUPLICATE_WEAPON_ROWS: &[(u32, u32)] = &[(11_429, 11_428), (11_506, 11_505)];

fn drop_duplicate_weapon_rows(
    records: &mut Vec<MergedRecord>,
    warnings: &mut Vec<CoverageWarning>,
) {
    for (duplicate, canonical) in DUPLICATE_WEAPON_ROWS {
        let has_canonical = records.iter().any(|record| record.id == *canonical);
        let has_duplicate = records.iter().any(|record| record.id == *duplicate);
        if !has_canonical || !has_duplicate {
            continue;
        }
        records.retain(|record| record.id != *duplicate);
        warnings.push(CoverageWarning::new(
            "weapons",
            Some(*duplicate),
            "key",
            format!(
                "与 ID {canonical} 同名且无独立 genshin-db 条目，已保留 {canonical} 并跳过该重复行"
            ),
        ));
    }
}

/// Materials that upstream ships without any display name in all three sources.
///
/// Verified against `AnimeGameData` 7.2 (`CNRELWin7.2.0`), `Snap.Metadata`
/// `5acafba` and `genshin-db` `8e5badd`: these IDs are internal placeholders
/// (`MATERIAL_QUEST` / `MATERIAL_ADSORBATE` rows) with icon names but no
/// `nameTextMapHash` text in `TextMap_MediumCHS.json`, no Snap row and no
/// genshin-db file. They cannot produce a truthful locale name or GOOD key, so
/// they are skipped from the player-facing materials domain and reported in
/// `reports/coverage.json`. Any other unnamed material is left in place and
/// still fails `build` through the missing-`name` gate; adding an ID here is an
/// explicit, reviewable decision rather than a silent drop.
const KNOWN_UNNAMED_MATERIALS: &[u32] = &[2_800, 101_555, 101_556, 101_557, 121_117, 121_534];

fn exclude_known_unnamed_records(
    domain: &'static str,
    records: &mut Vec<MergedRecord>,
    known: &[u32],
    warnings: &mut Vec<CoverageWarning>,
) {
    records.retain(|record| {
        if known.contains(&record.id) {
            warnings.push(CoverageWarning::new(
                domain,
                Some(record.id),
                "name",
                "上游三源均未提供可用的显示名称或英文名，已按显式排除清单跳过（见 docs/genshin-data-repository.md）",
            ));
            return false;
        }
        true
    });
}

/// Derives every material key with a deterministic, documented disambiguation
/// pass.
///
/// Materials whose English name is missing receive the stable synthetic base
/// `VirtualMaterial<id>`; the coverage report records each one. A base key that
/// several internal IDs share (TCG cards are named after their characters, for
/// example) is suffixed with the internal ID by the registered
/// [`material_variant_key`] rule. The final keys still go through
/// [`register_key`], so any collision that survives this pass remains
/// fail-closed.
fn derive_material_keys(
    records: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<BTreeMap<u32, MaterialKey>, GenError> {
    let mut bases: Vec<(u32, String, &str)> = Vec::with_capacity(records.len());
    for record in records {
        let derived = record
            .trimmed(&["englishName"])
            .map(|english| material_key(record.id, english))
            .unwrap_or_default();
        let base = if derived.is_empty() {
            let synthetic = format!("VirtualMaterial{}", record.id);
            warnings.push(CoverageWarning::new(
                "materials",
                Some(record.id),
                "englishName",
                format!("上游未提供可派生的英文名，使用稳定合成键 `{synthetic}`"),
            ));
            synthetic
        } else {
            derived
        };
        bases.push((record.id, base, record.first_source.label()));
    }

    let mut occurrences = BTreeMap::<String, Vec<u32>>::new();
    for (id, base, _) in &bases {
        occurrences.entry(base.clone()).or_default().push(*id);
    }
    let sources: BTreeMap<u32, &str> = bases.iter().map(|(id, _, source)| (*id, *source)).collect();

    let mut keys = BTreeMap::new();
    let mut registry = BTreeMap::new();
    for (id, base, source) in bases {
        let key = match occurrences.get(base.as_str()) {
            Some(ids) if ids.len() > 1 => {
                if !DUPLICATE_MATERIAL_BASE_KEYS.contains(&base.as_str()) {
                    let first_id = ids[0];
                    let second_id = ids[1];
                    return Err(GenError::GoodKeyCollision {
                        domain: "materials",
                        key: base,
                        first_source: sources
                            .get(&first_id)
                            .copied()
                            .unwrap_or("unknown")
                            .to_owned(),
                        first_id,
                        second_source: sources
                            .get(&second_id)
                            .copied()
                            .unwrap_or("unknown")
                            .to_owned(),
                        second_id,
                        suggestion: collision_suggestion("materials"),
                    });
                }
                if ids.last() == Some(&id) {
                    warnings.push(CoverageWarning::new(
                        "materials",
                        Some(id),
                        "key",
                        format!(
                            "英文名 `{base}` 被多个内部 ID 共享，按登记规则追加内部 ID：{}",
                            ids.iter()
                                .map(|id| format!("`{base}{id}`"))
                                .collect::<Vec<_>>()
                                .join("、")
                        ),
                    ));
                }
                material_variant_key(&base, id)
            }
            _ => base,
        };
        let key = MaterialKey::from_key(&key)?;
        register_key(
            "materials",
            &mut registry,
            key.as_str().to_owned(),
            id,
            source,
        )?;
        keys.insert(id, key);
    }
    Ok(keys)
}

fn derive_character_keys(
    records: &[MergedRecord],
) -> Result<BTreeMap<u32, CharacterKey>, GenError> {
    let mut keys = BTreeMap::new();
    let mut registry = BTreeMap::new();
    for record in records {
        let english = record
            .trimmed(&["englishName"])
            .ok_or(GenError::MissingField {
                domain: "characters",
                id: record.id,
                field: "englishName",
            })?;
        let key = CharacterKey::from_key(&character_key(english))?;
        register_key(
            "characters",
            &mut registry,
            key.as_str().to_owned(),
            record.id,
            record.first_source.label(),
        )?;
        keys.insert(record.id, key);
    }
    Ok(keys)
}

fn derive_simple_keys(
    domain: &'static str,
    records: &[MergedRecord],
    derive: impl Fn(&MergedRecord) -> Option<String>,
) -> Result<BTreeMap<u32, String>, GenError> {
    let mut keys = BTreeMap::new();
    let mut registry = BTreeMap::new();
    for record in records {
        let key = derive(record).ok_or(GenError::MissingField {
            domain,
            id: record.id,
            field: "englishName",
        })?;
        if key.is_empty() {
            return Err(GenError::MissingField {
                domain,
                id: record.id,
                field: "englishName",
            });
        }
        register_key(
            domain,
            &mut registry,
            key.clone(),
            record.id,
            record.first_source.label(),
        )?;
        keys.insert(record.id, key);
    }
    Ok(keys)
}

fn build_characters(
    records: &[MergedRecord],
    keys: &BTreeMap<u32, CharacterKey>,
    material_keys: &BTreeMap<u32, MaterialKey>,
    capture_skills: &mut BTreeMap<u32, SkillKind>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Character>, GenError> {
    let mut characters = Vec::with_capacity(records.len());
    for record in records {
        let key = keys
            .get(&record.id)
            .cloned()
            .ok_or(GenError::MissingField {
                domain: "characters",
                id: record.id,
                field: "key",
            })?;
        let name = required_text(record, "characters", &["name"])?;
        let rarity = required_rarity(record, "characters", &["rarity"])?;
        let weapon_type = required_weapon_type(record, "characters", &["weaponType"])?;
        let element = record
            .text(&["element"])
            .and_then(parse_element)
            .or_else(|| {
                if record.id == 10_000_005 || record.id == 10_000_007 {
                    None
                } else {
                    warnings.push(CoverageWarning::new(
                        "characters",
                        Some(record.id),
                        "element",
                        "三个来源均未提供可识别的元素，已按无元素处理",
                    ));
                    None
                }
            });
        let base_stats = build_base_stats(record);
        let ascension_stats = build_character_ascension_stats(record, warnings);
        let specialized_stat = record
            .text(&["specializedStat"])
            .and_then(parse_stat_key)
            .or_else(|| {
                json_text(record.json(&["genshinStats"]), &["specialized"]).and_then(parse_stat_key)
            });
        let ascension_costs = build_character_ascension_costs(record, material_keys, warnings);
        let skill_depots = if record.id == 10_000_005 || record.id == 10_000_007 {
            build_traveler_depots(record, material_keys, warnings)?
        } else {
            CharacterDepots::Single(Box::new(build_skill_depot(
                record,
                material_keys,
                warnings,
            )?))
        };
        if let Some(depot) = record.json(&["snapSkillDepot"]) {
            collect_skill_ids(depot, capture_skills);
        }
        let icon_name = record
            .trimmed(&["iconName"])
            .map_or_else(String::new, ToOwned::to_owned);
        let side_icon_name = record
            .trimmed(&["sideIconName"])
            .map_or_else(String::new, ToOwned::to_owned);
        let title = record
            .trimmed(&["title"])
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "characters",
                    Some(record.id),
                    "title",
                    "三个来源均未提供角色称号，回退为角色名",
                ));
                name.clone()
            });
        characters.push(Character {
            id: InternalId::new(record.id),
            key,
            name,
            title,
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            rarity,
            element,
            weapon_type,
            region: record.trimmed(&["region"]).unwrap_or_default().to_owned(),
            affiliation: record
                .trimmed(&["affiliation"])
                .unwrap_or_default()
                .to_owned(),
            constellation: record
                .trimmed(&["constellation"])
                .unwrap_or_default()
                .to_owned(),
            birthday: record.trimmed(&["birthday"]).map(ToOwned::to_owned),
            ascension_costs,
            base_stats,
            ascension_stats,
            specialized_stat,
            icon: Icon::new(
                icon_name,
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
            side_icon: SideIcon {
                side_icon_name,
                side_icon_url: None,
            },
            gacha_icon_name: record
                .trimmed(&["gachaIconName"])
                .unwrap_or_default()
                .to_owned(),
            skill_depots,
        });
    }
    Ok(characters)
}

fn build_traveler_depots(
    record: &MergedRecord,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<CharacterDepots, GenError> {
    let depots = record
        .json(&["travelerDepots"])
        .and_then(Value::as_object)
        .ok_or(GenError::MissingField {
            domain: "characters",
            id: record.id,
            field: "travelerDepots",
        })?;
    let mut elements = Vec::with_capacity(7);
    for element in Element::ALL {
        let source = depots
            .get(&format!("{element:?}"))
            .ok_or(GenError::MissingField {
                domain: "characters",
                id: record.id,
                field: "travelerDepots.element",
            })?;
        let talents = source.get("talents").ok_or(GenError::MissingField {
            domain: "characters",
            id: record.id,
            field: "travelerDepots.talents",
        })?;
        let stats = source.get("talentStats").unwrap_or(&Value::Null);
        let constellations = source.get("constellations").ok_or(GenError::MissingField {
            domain: "characters",
            id: record.id,
            field: "travelerDepots.constellations",
        })?;
        let skills = build_skill_depot_from_values(
            talents,
            stats,
            constellations,
            None,
            material_keys,
            warnings,
        )?;
        elements.push(TravelerDepot::new(
            *element,
            CharacterKey::from_key(element.traveler_good_key())?,
            TravelerGrowthKey::for_element(*element),
            skills,
        ));
    }
    let elements: [TravelerDepot; 7] = elements
        .try_into()
        .map_err(|_| GenError::Invalid("旅行者技能库必须完整覆盖 7 个元素".to_owned()))?;
    Ok(CharacterDepots::Traveler(Box::new(TravelerDepots::new(
        CharacterKey::from_key("Traveler")?,
        elements,
    )?)))
}

fn build_skill_depot(
    record: &MergedRecord,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<SkillDepot, GenError> {
    if let Some(snap) = record.json(&["snapSkillDepot"]) {
        if let Some(depot) = build_snap_skill_depot(snap, material_keys, warnings) {
            return Ok(depot);
        }
    }
    let talents = record.json(&["talents"]).ok_or(GenError::MissingField {
        domain: "characters",
        id: record.id,
        field: "talents",
    })?;
    let stats = record.json(&["talentStats"]).unwrap_or(&Value::Null);
    let constellations = record
        .json(&["constellations"])
        .ok_or(GenError::MissingField {
            domain: "characters",
            id: record.id,
            field: "constellations",
        })?;
    let costs = record.json(&["costs"]);
    build_skill_depot_from_values(
        talents,
        stats,
        constellations,
        costs,
        material_keys,
        warnings,
    )
}

fn build_snap_skill_depot(
    depot: &Value,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Option<SkillDepot> {
    let skills = depot.get("Skills").and_then(Value::as_array)?;
    let normal = skills.first()?;
    let skill = skills.get(1)?;
    let burst = depot.get("EnergySkill")?;
    let normal_attack = snap_combat(normal)?;
    let elemental_skill = snap_combat(skill)?;
    let elemental_burst = snap_combat(burst)?;
    let passives = depot
        .get("Inherents")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.get("Name")?.as_str()?.to_owned();
                    let description = item
                        .get("Description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let passive = PassiveTalent::new(name, description);
                    Some(match text_field(item, "Icon") {
                        Some(icon) => passive.with_icon_name(icon),
                        None => passive,
                    })
                })
                .collect()
        });
    let mut constellations: Vec<Constellation> = depot
        .get("Talents")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(index, item)| {
                    let name = item.get("Name")?.as_str()?.to_owned();
                    let description = item
                        .get("Description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let constellation =
                        Constellation::new(u8::try_from(index + 1).ok()?, name, description);
                    Some(match text_field(item, "Icon") {
                        Some(icon) => constellation.with_icon_name(icon),
                        None => constellation,
                    })
                })
                .collect()
        });
    if constellations.len() != 6 {
        warnings.push(CoverageWarning::new(
            "characters",
            None,
            "snapSkillDepot",
            "Snap.Metadata 技能库命座不足 6 层，回退 genshin-db",
        ));
        return None;
    }
    constellations.sort_by_key(|constellation| constellation.level);
    Some(SkillDepot {
        normal_attack,
        elemental_skill,
        elemental_burst,
        passives,
        constellations,
        talent_costs: Vec::new(),
    })
    .filter(|depot| {
        let ok = depot.validate().is_ok();
        if !ok {
            warnings.push(CoverageWarning::new(
                "characters",
                None,
                "snapSkillDepot",
                "Snap.Metadata 技能库结构不完整，回退 genshin-db",
            ));
        }
        ok
    })
    .map(|depot| SkillDepot {
        talent_costs: build_talent_costs_from_snap(material_keys),
        ..depot
    })
}

fn snap_combat(value: &Value) -> Option<CombatSkill> {
    let name = value.get("Name")?.as_str()?.to_owned();
    let description = value
        .get("Description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let proud = value.get("Proud")?;
    let labels = proud
        .get("Descriptions")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        });
    let mut scaling = Vec::new();
    for row in proud.get("Parameters").and_then(Value::as_array)? {
        let level = row.get("Level").and_then(Value::as_u64)?;
        let level = u8::try_from(level).ok()?;
        let values = row
            .get("Parameters")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |values| {
                values.iter().filter_map(Value::as_f64).collect()
            });
        scaling.push(ScalingLevel::new(level, values));
    }
    if scaling.len() != 15 {
        return None;
    }
    let skill = CombatSkill::new(name, description, labels, scaling);
    Some(match text_field(value, "Icon") {
        Some(icon) => skill.with_icon_name(icon),
        None => skill,
    })
}

fn build_talent_costs_from_snap(_material_keys: &BTreeMap<u32, MaterialKey>) -> Vec<TalentCost> {
    Vec::new()
}

fn build_skill_depot_from_values(
    talents: &Value,
    stats: &Value,
    constellations: &Value,
    costs: Option<&Value>,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<SkillDepot, GenError> {
    let normal_attack = genshin_combat(talents, stats, "combat1", warnings);
    let elemental_skill = genshin_combat(talents, stats, "combat2", warnings);
    let elemental_burst = genshin_combat(talents, stats, "combat3", warnings);
    let mut passives = Vec::new();
    for key in ["passive1", "passive2", "passive3"] {
        if let Some(passive) = talents.get(key) {
            let name = passive
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let description = passive_description(passive);
            if !name.is_empty() {
                let item = PassiveTalent::new(name, description);
                passives.push(match text_field(passive, "icon") {
                    Some(icon) => item.with_icon_name(icon),
                    None => item,
                });
            }
        }
    }
    let mut constellation_rows = Vec::new();
    for level in 1..=6 {
        if let Some(item) = constellations.get(&format!("c{level}")) {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name.is_empty() {
                return Err(GenError::MissingField {
                    domain: "characters",
                    id: 0,
                    field: "constellations.name",
                });
            }
            let row = Constellation::new(level, name, passive_description(item));
            constellation_rows.push(match text_field(item, "icon") {
                Some(icon) => row.with_icon_name(icon),
                None => row,
            });
        }
    }
    if constellation_rows.len() != 6 {
        return Err(GenError::MissingField {
            domain: "characters",
            id: 0,
            field: "constellations",
        });
    }
    let talent_costs = build_talent_costs(costs, material_keys, warnings);
    Ok(SkillDepot {
        normal_attack,
        elemental_skill,
        elemental_burst,
        passives,
        constellations: constellation_rows,
        talent_costs,
    })
}

fn passive_description(value: &Value) -> String {
    value
        .get("description")
        .or_else(|| value.get("descriptionRaw"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn genshin_combat(
    talents: &Value,
    stats: &Value,
    key: &str,
    warnings: &mut Vec<CoverageWarning>,
) -> CombatSkill {
    let talent = talents.get(key).cloned().unwrap_or(Value::Null);
    let name = talent
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let description = passive_description(&talent);
    let labels = talent
        .get("attributes")
        .and_then(|attributes| attributes.get("labels"))
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        });
    let params = label_params(&labels);
    let stats_object = stats.get(key);
    let mut scaling = Vec::with_capacity(15);
    for level in 1..=15 {
        let mut values = Vec::with_capacity(params.len());
        for param in &params {
            let value = stats_object
                .and_then(|stats| stats.get(format!("param{param}")))
                .and_then(Value::as_array)
                .and_then(|values| values.get(usize::from(level) - 1))
                .and_then(Value::as_f64);
            if value.is_none() {
                warnings.push(CoverageWarning::new(
                    "characters",
                    None,
                    "talentStats",
                    format!("{key} param{param} 第 {level} 级缺失，已置零"),
                ));
            }
            values.push(value.unwrap_or(0.0));
        }
        scaling.push(ScalingLevel::new(level, values));
    }
    let skill = CombatSkill::new(name, description, labels, scaling);
    match text_field(&talent, "icon") {
        Some(icon) => skill.with_icon_name(icon),
        None => skill,
    }
}

fn label_params(labels: &[String]) -> Vec<u32> {
    let mut params = BTreeSet::new();
    for label in labels {
        let mut rest = label.as_str();
        while let Some(index) = rest.find("{param") {
            rest = &rest[index + 6..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(param) = digits.parse::<u32>() {
                params.insert(param);
            }
            rest = rest.get(digits.len()..).unwrap_or_default();
        }
    }
    params.into_iter().collect()
}

fn build_talent_costs(
    costs: Option<&Value>,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<TalentCost> {
    let Some(costs) = costs.and_then(Value::as_object) else {
        warnings.push(CoverageWarning::new(
            "characters",
            None,
            "talentCosts",
            "三个来源均未提供天赋升级材料",
        ));
        return Vec::new();
    };
    let mut rows = Vec::new();
    for level in 2..=10 {
        let Some(items) = costs.get(&format!("lvl{level}")).and_then(Value::as_array) else {
            continue;
        };
        let materials = material_costs(items, material_keys, warnings);
        rows.push(TalentCost::new(level, materials));
    }
    rows
}

fn material_costs(
    items: &[Value],
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<MaterialCost> {
    let mut materials = Vec::new();
    for item in items {
        let Some(id) = value_u32(item, &["id", "Id"]) else {
            continue;
        };
        let Some(key) = material_keys.get(&id).cloned() else {
            warnings.push(CoverageWarning::new(
                "materials",
                Some(id),
                "key",
                "材料不在材料目录中，已从消耗列表跳过",
            ));
            continue;
        };
        let quantity = value_u32(item, &["count", "Count"]).unwrap_or(1);
        materials.push(MaterialCost::new(key, quantity));
    }
    materials
}

fn build_character_ascension_costs(
    record: &MergedRecord,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<AscensionCost> {
    if let Some(rows) = record.json(&["animePromote"]).and_then(Value::as_array) {
        let mut steps = Vec::new();
        for row in rows {
            let Some(phase) = row
                .get("promoteLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            if !(1..=6).contains(&phase) {
                continue;
            }
            let materials = row
                .get("costItems")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |items| {
                    material_costs(items, material_keys, warnings)
                });
            steps.push(AscensionCost::new(phase, materials));
        }
        if !steps.is_empty() {
            steps.sort_by_key(|step| step.phase);
            return steps;
        }
    }
    if let Some(costs) = record.json(&["costs"]).and_then(Value::as_object) {
        let mut steps = Vec::new();
        for phase in 1..=6 {
            let Some(items) = costs
                .get(&format!("ascend{phase}"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            steps.push(AscensionCost::new(
                phase,
                material_costs(items, material_keys, warnings),
            ));
        }
        if !steps.is_empty() {
            return steps;
        }
    }
    warnings.push(CoverageWarning::new(
        "characters",
        Some(record.id),
        "ascensionCosts",
        "三个来源均未提供角色突破材料",
    ));
    Vec::new()
}

fn build_weapon_ascension_costs(
    record: &MergedRecord,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<AscensionCost> {
    if let Some(rows) = record.json(&["animePromote"]).and_then(Value::as_array) {
        let mut steps = Vec::new();
        for row in rows {
            let Some(phase) = row
                .get("promoteLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            if !(1..=6).contains(&phase) {
                continue;
            }
            let materials = row
                .get("costItems")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |items| {
                    material_costs(items, material_keys, warnings)
                });
            steps.push(AscensionCost::new(phase, materials));
        }
        if !steps.is_empty() {
            steps.sort_by_key(|step| step.phase);
            return steps;
        }
    }
    if let Some(costs) = record.json(&["costs"]).and_then(Value::as_object) {
        let mut steps = Vec::new();
        for phase in 1..=6 {
            let Some(items) = costs
                .get(&format!("ascend{phase}"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            steps.push(AscensionCost::new(
                phase,
                material_costs(items, material_keys, warnings),
            ));
        }
        if !steps.is_empty() {
            return steps;
        }
    }
    warnings.push(CoverageWarning::new(
        "weapons",
        Some(record.id),
        "ascensionCosts",
        "三个来源均未提供武器突破材料",
    ));
    Vec::new()
}

fn build_base_stats(record: &MergedRecord) -> Option<CharacterBaseStats> {
    if let Some(stats) = record.json(&["animeStats"]) {
        let hp = stats.get("hp").and_then(Value::as_f64);
        let attack = stats.get("attack").and_then(Value::as_f64);
        let defense = stats.get("defense").and_then(Value::as_f64);
        let crit_rate = stats
            .get("critRate")
            .and_then(Value::as_f64)
            .unwrap_or(0.05);
        let crit_damage = stats
            .get("critDamage")
            .and_then(Value::as_f64)
            .unwrap_or(0.5);
        if let (Some(hp), Some(attack), Some(defense)) = (hp, attack, defense) {
            return Some(CharacterBaseStats::new(
                hp,
                attack,
                defense,
                crit_rate,
                crit_damage,
            ));
        }
    }
    if let Some(stats) = record
        .json(&["genshinStats"])
        .and_then(|stats| stats.get("base"))
    {
        let hp = stats.get("hp").and_then(Value::as_f64);
        let attack = stats.get("attack").and_then(Value::as_f64);
        let defense = stats.get("defense").and_then(Value::as_f64);
        let crit_rate = stats
            .get("critrate")
            .and_then(Value::as_f64)
            .unwrap_or(0.05);
        let crit_damage = stats.get("critdmg").and_then(Value::as_f64).unwrap_or(0.5);
        if let (Some(hp), Some(attack), Some(defense)) = (hp, attack, defense) {
            return Some(CharacterBaseStats::new(
                hp,
                attack,
                defense,
                crit_rate,
                crit_damage,
            ));
        }
    }
    if let Some(stats) = record.json(&["snapStats"]) {
        let hp = stats.get("HpBase").and_then(Value::as_f64);
        let attack = stats.get("AttackBase").and_then(Value::as_f64);
        let defense = stats.get("DefenseBase").and_then(Value::as_f64);
        if let (Some(hp), Some(attack), Some(defense)) = (hp, attack, defense) {
            return Some(CharacterBaseStats::new(hp, attack, defense, 0.05, 0.5));
        }
    }
    None
}

fn build_character_ascension_stats(
    record: &MergedRecord,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<CharacterAscension> {
    if let Some(rows) = record.json(&["animePromote"]).and_then(Value::as_array) {
        let mut points = Vec::new();
        for row in rows {
            let Some(phase) = row
                .get("promoteLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            let Some(max_level) = row
                .get("unlockMaxLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            let (hp, attack, defense, specialized) = add_props(row.get("addProps"));
            points.push(CharacterAscension::new(
                phase,
                max_level,
                hp,
                attack,
                defense,
                specialized,
            ));
        }
        if !points.is_empty() {
            points.sort_by_key(|point| point.phase);
            return points;
        }
    }
    if let Some(rows) = record
        .json(&["genshinStats"])
        .and_then(|stats| stats.get("promotion"))
        .and_then(Value::as_array)
    {
        let mut points = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let phase = u8::try_from(index + 1).unwrap_or(0);
            let max_level = row
                .get("maxlevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
                .unwrap_or(20);
            points.push(CharacterAscension::new(
                phase,
                max_level,
                row.get("hp").and_then(Value::as_f64).unwrap_or(0.0),
                row.get("attack").and_then(Value::as_f64).unwrap_or(0.0),
                row.get("defense").and_then(Value::as_f64).unwrap_or(0.0),
                row.get("specialized")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            ));
        }
        if !points.is_empty() {
            return points;
        }
    }
    if let Some(rows) = record.json(&["snapPromote"]).and_then(Value::as_array) {
        const MAX_LEVELS: [u8; 6] = [20, 40, 50, 60, 70, 80];
        let mut points = Vec::new();
        for row in rows {
            let Some(phase) = row
                .get("Level")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            if !(1..=6).contains(&phase) {
                continue;
            }
            let (hp, attack, defense, specialized) = numeric_add_props(row.get("AddProperties"));
            points.push(CharacterAscension::new(
                phase,
                MAX_LEVELS[usize::from(phase) - 1],
                hp,
                attack,
                defense,
                specialized,
            ));
        }
        if !points.is_empty() {
            points.sort_by_key(|point| point.phase);
            warnings.push(CoverageWarning::new(
                "characters",
                Some(record.id),
                "ascensionStats",
                "使用 Snap.Metadata 突破加成，等级上限按标准阶段推导",
            ));
            return points;
        }
    }
    Vec::new()
}

fn add_props(props: Option<&Value>) -> (f64, f64, f64, f64) {
    let mut hp = 0.0;
    let mut attack = 0.0;
    let mut defense = 0.0;
    let mut specialized = 0.0;
    if let Some(props) = props.and_then(Value::as_array) {
        for prop in props {
            let Some(kind) = prop.get("propType").and_then(Value::as_str) else {
                continue;
            };
            let value = prop.get("value").and_then(Value::as_f64).unwrap_or(0.0);
            match kind {
                "FIGHT_PROP_BASE_HP" => hp = value,
                "FIGHT_PROP_BASE_ATTACK" => attack = value,
                "FIGHT_PROP_BASE_DEFENSE" => defense = value,
                _ => specialized = value,
            }
        }
    }
    (hp, attack, defense, specialized)
}

fn numeric_add_props(props: Option<&Value>) -> (f64, f64, f64, f64) {
    let mut hp = 0.0;
    let mut attack = 0.0;
    let mut defense = 0.0;
    let mut specialized = 0.0;
    if let Some(props) = props.and_then(Value::as_array) {
        for prop in props {
            let Some(kind) = prop.get("Type").and_then(Value::as_i64) else {
                continue;
            };
            let value = prop.get("Value").and_then(Value::as_f64).unwrap_or(0.0);
            match kind {
                1 => hp = value,
                4 => attack = value,
                7 => defense = value,
                _ => specialized = value,
            }
        }
    }
    (hp, attack, defense, specialized)
}

fn build_weapons(
    records: &[MergedRecord],
    keys: &BTreeMap<u32, String>,
    material_keys: &BTreeMap<u32, MaterialKey>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Weapon>, GenError> {
    let mut weapons = Vec::with_capacity(records.len());
    for record in records {
        let key = keys.get(&record.id).ok_or(GenError::MissingField {
            domain: "weapons",
            id: record.id,
            field: "key",
        })?;
        let name = required_text(record, "weapons", &["name"])?;
        let rarity = required_rarity(record, "weapons", &["rarity"])?;
        let weapon_type = required_weapon_type(record, "weapons", &["weaponType"])?;
        let base_attack = record
            .number(&["baseAttack"])
            .or_else(|| {
                record
                    .json(&["genshinStats"])
                    .and_then(|stats| stats.get("base"))
                    .and_then(|base| base.get("attack"))
                    .and_then(Value::as_f64)
            })
            .ok_or(GenError::MissingField {
                domain: "weapons",
                id: record.id,
                field: "baseAttack",
            })?;
        let secondary_stat = record
            .text(&["secondaryStat"])
            .and_then(parse_stat_key)
            .or_else(|| {
                json_text(record.json(&["genshinStats"]), &["mainStatType"])
                    .and_then(parse_stat_key)
            });
        let base_secondary_stat = record.number(&["baseSecondaryStat"]).or_else(|| {
            record
                .json(&["genshinStats"])
                .and_then(|stats| stats.get("base"))
                .and_then(|base| base.get("specialized"))
                .and_then(Value::as_f64)
        });
        let secondary_stat_text = record
            .trimmed(&["secondaryStatText"])
            .map(ToOwned::to_owned);
        let attack_curve = record.trimmed(&["attackCurve"]).map(ToOwned::to_owned);
        let secondary_curve = record.trimmed(&["secondaryCurve"]).map(ToOwned::to_owned);
        let refinements = build_refinements(record, warnings);
        let ascension_costs = build_weapon_ascension_costs(record, material_keys, warnings);
        let ascension_stats = build_weapon_ascension_stats(record);
        let icon_name = record
            .trimmed(&["iconName"])
            .map_or_else(String::new, ToOwned::to_owned);
        let ascension_icon_name = record
            .trimmed(&["ascensionIconName"])
            .map_or_else(String::new, ToOwned::to_owned);
        weapons.push(Weapon {
            id: InternalId::new(record.id),
            key: WeaponKey::from_key(key)?,
            name,
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            weapon_type,
            rarity,
            base_attack,
            secondary_stat,
            base_secondary_stat,
            secondary_stat_text,
            attack_curve,
            secondary_curve,
            passive_name: record
                .trimmed(&["passiveName"])
                .unwrap_or_default()
                .to_owned(),
            refinements,
            ascension_costs,
            ascension_stats,
            icon: Icon::new(
                icon_name,
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
            ascension_icon: AscensionIcon {
                ascension_icon_name,
                ascension_icon_url: None,
            },
        });
    }
    Ok(weapons)
}

fn build_refinements(
    record: &MergedRecord,
    warnings: &mut Vec<CoverageWarning>,
) -> Vec<RefinementPassive> {
    let Some(rows) = record.json(&["refinements"]).and_then(Value::as_object) else {
        warnings.push(CoverageWarning::new(
            "weapons",
            Some(record.id),
            "refinements",
            "三个来源均未提供精炼效果",
        ));
        return Vec::new();
    };
    let mut refinements = Vec::new();
    for rank in 1..=5 {
        let Some(row) = rows.get(&format!("r{rank}")) else {
            continue;
        };
        let description = row
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let values = row
            .get("values")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            });
        refinements.push(RefinementPassive::new(rank, description, values));
    }
    refinements
}

fn build_weapon_ascension_stats(record: &MergedRecord) -> Vec<WeaponAscension> {
    if let Some(rows) = record.json(&["animePromote"]).and_then(Value::as_array) {
        let mut points = Vec::new();
        for row in rows {
            let Some(phase) = row
                .get("promoteLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            let Some(max_level) = row
                .get("unlockMaxLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            let (attack, specialized) = weapon_add_props(row.get("addProps"));
            points.push(WeaponAscension::new(phase, max_level, attack, specialized));
        }
        if !points.is_empty() {
            points.sort_by_key(|point| point.phase);
            return points;
        }
    }
    if let Some(rows) = record
        .json(&["genshinStats"])
        .and_then(|stats| stats.get("promotion"))
        .and_then(Value::as_array)
    {
        let mut points = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let phase = u8::try_from(index + 1).unwrap_or(0);
            let max_level = row
                .get("maxlevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
                .unwrap_or(20);
            points.push(WeaponAscension::new(
                phase,
                max_level,
                row.get("attack").and_then(Value::as_f64).unwrap_or(0.0),
                row.get("specialized")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            ));
        }
        if !points.is_empty() {
            return points;
        }
    }
    Vec::new()
}

fn weapon_add_props(props: Option<&Value>) -> (f64, f64) {
    let mut attack = 0.0;
    let mut specialized = 0.0;
    if let Some(props) = props.and_then(Value::as_array) {
        for prop in props {
            let Some(kind) = prop.get("propType").and_then(Value::as_str) else {
                continue;
            };
            let value = prop.get("value").and_then(Value::as_f64).unwrap_or(0.0);
            if kind == "FIGHT_PROP_BASE_ATTACK" {
                attack = value;
            } else {
                specialized = value;
            }
        }
    }
    (attack, specialized)
}

fn build_artifact_sets(
    records: &[MergedRecord],
    keys: &BTreeMap<u32, String>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<ArtifactSet>, GenError> {
    let mut sets = Vec::with_capacity(records.len());
    for record in records {
        let key = keys.get(&record.id).ok_or(GenError::MissingField {
            domain: "artifact-sets",
            id: record.id,
            field: "key",
        })?;
        let name = required_text(record, "artifact-sets", &["name"])?;
        let rarities = record
            .json(&["rarities"])
            .and_then(Value::as_array)
            .map_or_else(
                || {
                    warnings.push(CoverageWarning::new(
                        "artifact-sets",
                        Some(record.id),
                        "rarities",
                        "三个来源均未记录圣遗物套装星级",
                    ));
                    Vec::new()
                },
                |items| {
                    items
                        .iter()
                        .filter_map(Value::as_u64)
                        .filter_map(|raw| u8::try_from(raw).ok())
                        .filter_map(|raw| Rarity::from_value(raw).ok())
                        .collect()
                },
            );
        let pieces = build_artifact_pieces(record, warnings);
        let icon_name = record
            .trimmed(&["iconName"])
            .map_or_else(String::new, ToOwned::to_owned);
        sets.push(ArtifactSet {
            id: InternalId::new(record.id),
            key: ArtifactSetKey::from_key(key)?,
            name,
            rarities,
            one_piece_effect: record.trimmed(&["onePieceEffect"]).map(ToOwned::to_owned),
            two_piece_effect: record.trimmed(&["twoPieceEffect"]).map(ToOwned::to_owned),
            four_piece_effect: record.trimmed(&["fourPieceEffect"]).map(ToOwned::to_owned),
            slots: ArtifactPieces::SLOTS.to_vec(),
            pieces,
            icon: Icon::new(
                icon_name,
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
            slot_icons: ArtifactSlotIcons {
                flower_icon_name: String::new(),
                flower_icon_url: None,
                plume_icon_name: String::new(),
                plume_icon_url: None,
                sands_icon_name: String::new(),
                sands_icon_url: None,
                goblet_icon_name: String::new(),
                goblet_icon_url: None,
                circlet_icon_name: String::new(),
                circlet_icon_url: None,
            },
        });
    }
    Ok(sets)
}

fn build_artifact_pieces(
    record: &MergedRecord,
    warnings: &mut Vec<CoverageWarning>,
) -> ArtifactPieces {
    let mut piece = |slot: &str| {
        record.json(&[&format!("piece_{slot}")]).map_or_else(
            || {
                warnings.push(CoverageWarning::new(
                    "artifact-sets",
                    Some(record.id),
                    "pieces",
                    format!("缺少 {slot} 部位文案"),
                ));
                ArtifactPiece::new(String::new(), String::new())
            },
            |value| {
                ArtifactPiece::new(
                    value
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    value
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )
            },
        )
    };
    ArtifactPieces {
        flower: piece("flower"),
        plume: piece("plume"),
        sands: piece("sands"),
        goblet: piece("goblet"),
        circlet: piece("circlet"),
    }
}

fn build_materials(
    records: &[MergedRecord],
    keys: &BTreeMap<u32, MaterialKey>,
    domains: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Material>, GenError> {
    let domain_names: BTreeMap<u32, String> = domains
        .iter()
        .filter_map(|domain| Some((domain.id, domain.trimmed(&["name"])?.to_owned())))
        .collect();
    let mut materials = Vec::with_capacity(records.len());
    for record in records {
        let key = keys
            .get(&record.id)
            .cloned()
            .ok_or(GenError::MissingField {
                domain: "materials",
                id: record.id,
                field: "key",
            })?;
        let name = required_text(record, "materials", &["name"])?;
        let rarity = if let Some(rarity) = record.text(&["rarity"]).and_then(parse_rarity) {
            rarity
        } else {
            warnings.push(CoverageWarning::new(
                "materials",
                Some(record.id),
                "rarity",
                "三个来源均未提供可识别的品阶，按 1 星材料处理",
            ));
            Rarity::One
        };
        let category = record
            .text(&["category"])
            .and_then(parse_material_category)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "materials",
                    Some(record.id),
                    "category",
                    "未知材料分类，按角色培养材料处理",
                ));
                MaterialCategory::AvatarMaterial
            });
        let drop_domain = record.u32(&["dropDomainId"]).and_then(|id| {
            Some(ItemRef::new(
                InternalId::new(id),
                domain_names
                    .get(&id)
                    .cloned()
                    .or_else(|| record.trimmed(&["dropDomainName"]).map(ToOwned::to_owned))
                    .unwrap_or_default(),
            ))
        });
        materials.push(Material {
            id: InternalId::new(record.id),
            key,
            name,
            rarity,
            category,
            category_text: record
                .trimmed(&["categoryText"])
                .unwrap_or_default()
                .to_owned(),
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            sources: string_vec(record.json(&["sources"])),
            drop_domain,
            days_of_week: string_vec(record.json(&["daysOfWeek"])),
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(materials)
}

fn build_domains(
    records: &[MergedRecord],
    enemies: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Domain>, GenError> {
    let enemy_names: BTreeMap<u32, String> = enemies
        .iter()
        .filter_map(|enemy| Some((enemy.id, enemy.trimmed(&["name"])?.to_owned())))
        .collect();
    let mut domains = Vec::with_capacity(records.len());
    for record in records {
        let name = required_text(record, "domains", &["name"])?;
        let domain_type = record
            .text(&["domainType"])
            .and_then(parse_domain_type)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "domains",
                    Some(record.id),
                    "domainType",
                    "未知秘境类型，按圣遗物秘境处理",
                ));
                DomainType::Artifact
            });
        let recommended_elements = record
            .json(&["recommendedElements"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(parse_element)
                    .collect()
            });
        let rewards = record
            .json(&["rewards"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = value_u32(item, &["id", "Id"])?;
                        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
                        let amount = value_f64(item, &["count", "Count"]);
                        let rarity = value_u32(item, &["rarity", "rankLevel"])
                            .and_then(|raw| u8::try_from(raw).ok())
                            .and_then(|raw| Rarity::from_value(raw).ok());
                        Some(RewardPreview::new(
                            ItemRef::new(InternalId::new(id), name),
                            rarity,
                            amount,
                        ))
                    })
                    .collect()
            });
        let monsters = record
            .json(&["monsters"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = item
                            .as_u64()
                            .and_then(|raw| u32::try_from(raw).ok())
                            .or_else(|| value_u32(item, &["id", "Id"]))?;
                        let Some(name) = item
                            .get("name")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                            .or_else(|| enemy_names.get(&id).cloned())
                        else {
                            warnings.push(CoverageWarning::new(
                                "domains",
                                Some(record.id),
                                "monsters",
                                format!(
                                    "敌人 ID {id} 不在已发布的敌人目录中，已从秘境怪物列表跳过"
                                ),
                            ));
                            return None;
                        };
                        Some(MonsterSpawn::new(InternalId::new(id), name))
                    })
                    .collect()
            });
        domains.push(Domain {
            id: InternalId::new(record.id),
            name,
            domain_type,
            region: record.trimmed(&["region"]).unwrap_or_default().to_owned(),
            entrance: record.trimmed(&["entrance"]).unwrap_or_default().to_owned(),
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            recommended_level: record.u32(&["recommendedLevel"]).unwrap_or(0),
            recommended_elements,
            unlock_rank: record.u32(&["unlockRank"]).unwrap_or(0),
            days_of_week: string_vec(record.json(&["daysOfWeek"])),
            disorder: string_vec(record.json(&["disorder"])),
            rewards,
            monsters,
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(domains)
}

fn build_enemies(
    records: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Enemy>, GenError> {
    let mut enemies = Vec::with_capacity(records.len());
    for record in records {
        let name = required_text(record, "enemies", &["name"])?;
        let enemy_type = record
            .text(&["enemyType"])
            .and_then(parse_enemy_type)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "enemies",
                    Some(record.id),
                    "enemyType",
                    "未知敌人类型，按普通敌人处理",
                ));
                EnemyType::Common
            });
        let monster_type = record
            .text(&["monsterType"])
            .and_then(parse_monster_type)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "enemies",
                    Some(record.id),
                    "monsterType",
                    "未知怪物分类，按普通怪物处理",
                ));
                MonsterType::Ordinary
            });
        let investigation = record
            .json(&["investigation"])
            .and_then(|value| {
                value
                    .get("description")
                    .or_else(|| value.get("Description"))
            })
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let rewards = record
            .json(&["rewards"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = value_u32(item, &["id", "Id"])?;
                        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
                        Some(RewardPreview::new(
                            ItemRef::new(InternalId::new(id), name),
                            value_u32(item, &["rarity", "rankLevel"])
                                .and_then(|raw| u8::try_from(raw).ok())
                                .and_then(|raw| Rarity::from_value(raw).ok()),
                            value_f64(item, &["count", "Count"]),
                        ))
                    })
                    .collect()
            });
        enemies.push(Enemy {
            id: InternalId::new(record.id),
            monster_id: InternalId::new(record.u32(&["monsterId"]).unwrap_or(record.id)),
            name,
            special_names: string_vec(record.json(&["specialNames"])),
            enemy_type,
            monster_type,
            category: record.trimmed(&["category"]).unwrap_or_default().to_owned(),
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            investigation,
            rewards,
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(enemies)
}

/// Main ID range of daily commission achievements (`84501–84584`).
const COMMISSION_ACHIEVEMENT_RANGE: std::ops::RangeInclusive<u32> = 84_501..=84_584;

/// Cross-range daily commission achievements outside the main format range.
///
/// `84054 安娜冒险记` belongs to the Mondstadt daily commission series but
/// sits in `天地万象` instead of the `84_5xx` commission block.
const COMMISSION_ACHIEVEMENT_EXCEPTIONS: &[u32] = &[84_054];

/// Returns whether an achievement is explicitly linked to daily commissions.
///
/// `genshin-data-gen` has no `DailyTaskExcelConfigData` source in its offline
/// bundle, so the structured contract uses the maintained achievement ID table
/// instead of heuristics over localized descriptions.
#[must_use]
pub(crate) fn is_commission_achievement(id: u32) -> bool {
    COMMISSION_ACHIEVEMENT_RANGE.contains(&id) || COMMISSION_ACHIEVEMENT_EXCEPTIONS.contains(&id)
}

fn build_achievements(
    records: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Achievement>, GenError> {
    let mut achievements = Vec::with_capacity(records.len());
    for record in records {
        let name = required_text(record, "achievements", &["name"])?;
        let group = record.u32(&["group"]).ok_or(GenError::MissingField {
            domain: "achievements",
            id: record.id,
            field: "group",
        })?;
        let number = record.u32(&["stageNumber"]).unwrap_or(1);
        let target = record.u32(&["target"]).unwrap_or(1);
        let all_stage_ids = record
            .json(&["stageIds"])
            .and_then(Value::as_array)
            .map_or_else(
                || vec![record.id],
                |items| {
                    items
                        .iter()
                        .filter_map(Value::as_i64)
                        .filter_map(|raw| u32::try_from(raw).ok())
                        .collect()
                },
            );
        let first_id = all_stage_ids.first().copied().unwrap_or(record.id);
        if all_stage_ids.is_empty() {
            warnings.push(CoverageWarning::new(
                "achievements",
                Some(record.id),
                "stageIds",
                "成就缺少阶段 ID 列表，已使用自身 ID",
            ));
        }
        // Every expanded stage entity owns exactly its own stage ID so the
        // runtime index never registers one stage ID twice.
        let stage_ids = vec![record.id];
        let version = record.trimmed(&["version"]).unwrap_or_default().to_owned();
        if version.is_empty() {
            warnings.push(CoverageWarning::new(
                "achievements",
                Some(record.id),
                "version",
                "三个来源均未提供成就版本",
            ));
        }
        achievements.push(Achievement {
            id: InternalId::new(record.id),
            name,
            title: record.trimmed(&["title"]).unwrap_or_default().to_owned(),
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            group: InternalId::new(group),
            version,
            reward: record.u32(&["reward"]).unwrap_or(0),
            hidden: record.boolean(&["hidden"]).unwrap_or(false),
            commission: is_commission_achievement(record.id),
            stage: AchievementStage::new(first_id, number, target),
            stage_ids,
            sort_order: record
                .u32(&["sortOrder"])
                .unwrap_or(record.id)
                .saturating_mul(10)
                .saturating_add(number),
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                None,
            ),
        });
    }
    Ok(achievements)
}

fn build_achievement_groups(
    records: &[MergedRecord],
    material_names: &BTreeMap<u32, String>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<AchievementGroup>, GenError> {
    let mut groups = Vec::with_capacity(records.len());
    for record in records {
        let name = required_text(record, "achievement-groups", &["name"])?;
        let reward = record.json(&["reward"]).and_then(|reward| {
            let id = value_u32(reward, &["id", "Id"])?;
            if id == 0 {
                return None;
            }
            let stored = reward
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            let name = if stored.is_empty() {
                material_names.get(&id).cloned().unwrap_or_default()
            } else {
                stored.to_owned()
            };
            Some(ItemRef::new(InternalId::new(id), name))
        });
        if reward.is_none() {
            warnings.push(CoverageWarning::new(
                "achievement-groups",
                Some(record.id),
                "reward",
                "成就合辑没有完成奖励",
            ));
        }
        groups.push(AchievementGroup {
            id: InternalId::new(record.id),
            name,
            sort_order: record.u32(&["sortOrder"]).unwrap_or(record.id),
            reward,
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(groups)
}

fn build_foods(
    records: &[MergedRecord],
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Food>, GenError> {
    let mut foods = Vec::with_capacity(records.len());
    for record in records {
        let name = required_text(record, "foods", &["name"])?;
        let rarity = required_rarity(record, "foods", &["rarity"])?;
        let food_type = record
            .text(&["foodType"])
            .and_then(parse_food_type)
            .unwrap_or(FoodType::Normal);
        let filter = record
            .text(&["filter"])
            .and_then(parse_food_filter)
            .unwrap_or_else(|| {
                warnings.push(CoverageWarning::new(
                    "foods",
                    Some(record.id),
                    "filter",
                    "未知食物效果分类，按功能料理处理",
                ));
                FoodFilter::Functional
            });
        let variants = build_food_variants(record);
        if variants.is_none() {
            warnings.push(CoverageWarning::new(
                "foods",
                Some(record.id),
                "variants",
                "三个来源均未提供三品质文案",
            ));
        }
        let ingredients = record
            .json(&["ingredients"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = value_u32(item, &["id", "Id"])?;
                        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
                        Some(ItemStack::new(
                            ItemRef::new(InternalId::new(id), name),
                            value_u32(item, &["count", "Count"]).unwrap_or(1),
                        ))
                    })
                    .collect()
            });
        foods.push(Food {
            id: InternalId::new(record.id),
            name,
            rarity,
            food_type,
            filter,
            filter_text: record
                .trimmed(&["filterText"])
                .unwrap_or_default()
                .to_owned(),
            effect: record.trimmed(&["effect"]).unwrap_or_default().to_owned(),
            description: record
                .trimmed(&["description"])
                .unwrap_or_default()
                .to_owned(),
            variants,
            base_dish: item_ref(record.json(&["baseDish"])),
            character: item_ref(record.json(&["character"])),
            ingredients,
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(foods)
}

fn build_food_variants(record: &MergedRecord) -> Option<FoodVariants> {
    let variant = |key: &str| {
        record.json(&[key]).map(|value| {
            FoodVariant::new(
                value
                    .get("effect")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                value
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            )
        })
    };
    Some(FoodVariants::new(
        variant("suspicious")?,
        variant("normal")?,
        variant("delicious")?,
    ))
}

fn build_crafts(
    records: &[MergedRecord],
    material_names: &BTreeMap<u32, String>,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<Vec<Craft>, GenError> {
    let mut crafts = Vec::with_capacity(records.len());
    for record in records {
        let result_item_id = record.u32(&["resultItemId"]).or_else(|| {
            record
                .json(&["result"])
                .and_then(|result| result.get("Id").or_else(|| result.get("id")))
                .and_then(Value::as_u64)
                .and_then(|raw| u32::try_from(raw).ok())
        });
        let name = record
            .trimmed(&["name"])
            .map(ToOwned::to_owned)
            .or_else(|| result_item_id.and_then(|id| material_names.get(&id).cloned()))
            .or_else(|| {
                record
                    .json(&["result"])
                    .and_then(|result| result.get("Name").or_else(|| result.get("name")))
                    .and_then(Value::as_str)
                    .filter(|name| !name.trim().is_empty())
                    .map(ToOwned::to_owned)
            });
        let Some(name) = name else {
            warnings.push(CoverageWarning::new(
                "crafts",
                Some(record.id),
                "name",
                "三个来源均未提供合成产物名称，已跳过该配方",
            ));
            continue;
        };
        let recipe = item_stacks(record.json(&["recipe"]));
        let alternative_recipes = record
            .json(&["altRecipes"])
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |rows| {
                rows.iter()
                    .filter_map(Value::as_array)
                    .map(|row| item_stacks(Some(&Value::Array(row.clone()))))
                    .collect()
            });
        crafts.push(Craft {
            id: InternalId::new(record.id),
            name,
            filter: record.trimmed(&["filter"]).unwrap_or_default().to_owned(),
            sort_order: record.u32(&["sortOrder"]).unwrap_or(record.id),
            unlock_rank: record.u32(&["unlockRank"]).unwrap_or(0),
            result_count: record.u32(&["resultCount"]).unwrap_or(1),
            mora_cost: record.u32(&["moraCost"]).unwrap_or(0),
            recipe,
            alternative_recipes,
            icon: Icon::new(
                record
                    .trimmed(&["iconName"])
                    .map_or_else(String::new, ToOwned::to_owned),
                record.trimmed(&["iconUrl"]).map(ToOwned::to_owned),
            ),
        });
    }
    Ok(crafts)
}

fn item_stacks(value: Option<&Value>) -> Vec<ItemStack> {
    value
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = value_u32(item, &["id", "Id"])?;
                    if id == 0 {
                        return None;
                    }
                    let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
                    Some(ItemStack::new(
                        ItemRef::new(InternalId::new(id), name),
                        value_u32(item, &["count", "Count"]).unwrap_or(1),
                    ))
                })
                .collect()
        })
}

fn item_ref(value: Option<&Value>) -> Option<ItemRef> {
    let value = value?;
    let id = value_u32(value, &["id", "Id"])?;
    if id == 0 {
        return None;
    }
    Some(ItemRef::new(
        InternalId::new(id),
        value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    ))
}

fn build_growth(
    bundle: &SourceBundle,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<GrowthTable, GenError> {
    let base = GrowthTable::baseline()?;
    let mut growth = serde_json::to_value(base)
        .map_err(|error| GenError::Invalid(format!("无法序列化成长基线：{error}")))?;
    let anime = bundle
        .data
        .iter()
        .find(|data| data.name == SourceName::AnimeGameData);
    let snap = bundle
        .data
        .iter()
        .find(|data| data.name == SourceName::SnapMetadata);

    if let Some(anime) = anime {
        overlay_character_curve(anime.core.get(CORE_AVATAR_CURVE), &mut growth, warnings);
        overlay_weapon_curve(anime.core.get(CORE_WEAPON_CURVE), &mut growth, warnings);
        overlay_enemy_curve(anime.core.get(CORE_ENEMY_CURVE), &mut growth, warnings);
        overlay_character_experience(anime.core.get(CORE_AVATAR_LEVEL), &mut growth, warnings);
        overlay_weapon_experience(anime.core.get(CORE_WEAPON_LEVEL), &mut growth, warnings);
        overlay_extra_level_costs(
            anime.core.get(CORE_AVATAR_EXTRA_LEVEL),
            &mut growth,
            warnings,
        );
        overlay_artifact_main_stats(anime.core.get(CORE_RELIQUARY_LEVEL), &mut growth, warnings);
        overlay_artifact_sub_stats(anime.core.get(CORE_RELIQUARY_AFFIX), &mut growth, warnings);
    }

    if let Some(snap) = snap {
        if snap.gacha.is_empty() {
            warnings.push(CoverageWarning::new(
                "gacha",
                None,
                "events",
                "Snap.Metadata 未提供卡池历史，沿用成长基线",
            ));
        } else {
            overlay_gacha(snap, &mut growth, warnings)?;
        }
        if growth
            .get("artifactMainStats")
            .and_then(Value::as_array)
            .is_some_and(|rows| rows.len() == base.artifact_main_stats.rows().len())
        {
            // AnimeGameData was absent or incomplete; try the Snap.Metadata
            // artifact table before keeping the baseline.
            overlay_snap_artifact_tables(snap, &mut growth, warnings);
        }
    }

    let text = serde_json::to_string(&growth)
        .map_err(|error| GenError::Invalid(format!("无法序列化成长数据：{error}")))?;
    GrowthTable::from_json(&text).map_err(GenError::from)
}

fn overlay_character_curve(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    let mut points = Vec::new();
    for row in rows {
        let Some(level) = row.get("level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(level) = u8::try_from(level)
            .ok()
            .filter(|level| (1..=100).contains(level))
        else {
            continue;
        };
        let curves = curve_map(row);
        let point = json!({
            "level": level,
            "hpFourStar": curves.get("GROW_CURVE_HP_S4").copied().unwrap_or(f64::NAN),
            "attackFourStar": curves.get("GROW_CURVE_ATTACK_S4").copied().unwrap_or(f64::NAN),
            "hpFiveStar": curves.get("GROW_CURVE_HP_S5").copied().unwrap_or(f64::NAN),
            "attackFiveStar": curves.get("GROW_CURVE_ATTACK_S5").copied().unwrap_or(f64::NAN),
        });
        points.push(point);
    }
    if points.len() == 100 && points.iter().all(value_is_finite) {
        growth["characterCurve"] = Value::Array(points);
    } else {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "characterCurve",
            "AnimeGameData 角色曲线不完整，沿用成长基线",
        ));
    }
}

fn overlay_weapon_curve(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    let baseline = growth["weaponCurve"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut points = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(level) = row.get("level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(level) = u8::try_from(level)
            .ok()
            .filter(|level| (1..=90).contains(level))
        else {
            continue;
        };
        let curves = curve_map(row);
        let fallback = baseline.get(index).cloned().unwrap_or_else(|| json!({}));
        let attack = fallback
            .get("attack")
            .cloned()
            .unwrap_or_else(|| json!([1.0, 1.0, 1.0, 1.0, 1.0]));
        let critical = fallback
            .get("critical")
            .cloned()
            .unwrap_or_else(|| json!([1.0, 1.0, 1.0]));
        points.push(json!({
            "level": level,
            "attack": attack,
            "critical": critical,
            "families": curves,
        }));
    }
    if points.len() == 90 {
        growth["weaponCurve"] = Value::Array(points);
    } else {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "weaponCurve",
            "AnimeGameData 武器曲线不完整，沿用成长基线",
        ));
    }
}

fn overlay_enemy_curve(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    let baseline = growth["enemyCurve"].as_array().cloned().unwrap_or_default();
    let mut points = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(level) = row.get("level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(level) = u16::try_from(level)
            .ok()
            .filter(|level| (1..=200).contains(level))
        else {
            continue;
        };
        let curves = curve_map(row);
        let fallback = baseline.get(index).cloned().unwrap_or_else(|| json!({}));
        let mut point = fallback;
        point["level"] = Value::from(level);
        for (field, curve) in [
            ("hp", "GROW_CURVE_HP"),
            ("attack", "GROW_CURVE_ATTACK"),
            ("defense", "GROW_CURVE_DEFENSE"),
            ("killExp", "GROW_CURVE_KILL_EXP"),
            ("hpLittleMonster", "GROW_CURVE_HP_LITTLEMONSTER"),
            ("mhp", "GROW_CURVE_MHP"),
            ("matk", "GROW_CURVE_MATK"),
            ("hp2", "GROW_CURVE_HP_2"),
            ("attack2", "GROW_CURVE_ATTACK_2"),
            ("environmentHp", "GROW_CURVE_HP_ENVIRONMENT"),
            ("activityAttack1", "GROW_CURVE_ATTACK_ACTIVITY_1"),
            ("activityHp1", "GROW_CURVE_HP_ACTIVITY_1"),
            ("activityDefense2", "GROW_CURVE_DEFENSE_ACTIVITY_2"),
            ("activityAttack2", "GROW_CURVE_ATTACK_ACTIVITY_2"),
            ("activityHp2", "GROW_CURVE_HP_ACTIVITY_2"),
        ] {
            if let Some(value) = curves.get(curve) {
                point[field] = Value::from(*value);
            }
        }
        points.push(point);
    }
    if points.len() == 200 {
        growth["enemyCurve"] = Value::Array(points);
    } else {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "enemyCurve",
            "AnimeGameData 敌人曲线不完整，沿用成长基线",
        ));
    }
}

fn value_is_finite(value: &Value) -> bool {
    value.as_f64().is_some_and(f64::is_finite)
        && value
            .as_object()
            .is_none_or(|object| object.values().all(value_is_finite))
}

fn curve_map(row: &Value) -> BTreeMap<String, f64> {
    let mut curves = BTreeMap::new();
    if let Some(items) = row.get("curveInfos").and_then(Value::as_array) {
        for item in items {
            if let (Some(kind), Some(value)) = (
                item.get("type").and_then(Value::as_str),
                item.get("value").and_then(Value::as_f64),
            ) {
                curves.insert(kind.to_owned(), value);
            }
        }
    }
    curves
}

fn overlay_character_experience(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    let mut required = BTreeMap::new();
    for row in rows {
        if let (Some(level), Some(exp)) = (
            row.get("level").and_then(Value::as_u64),
            row.get("exp").and_then(Value::as_u64),
        ) {
            if (1..=100).contains(&level) {
                required.insert(level, u32::try_from(exp).unwrap_or(0));
            }
        }
    }
    if required.len() != 100 {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "characterExperience",
            "AnimeGameData 角色经验表不完整，沿用成长基线",
        ));
        return;
    }
    let mut cumulative = vec![0_u32];
    for level in 1..100 {
        let next =
            cumulative.last().copied().unwrap_or(0) + required.get(&level).copied().unwrap_or(0);
        cumulative.push(next);
    }
    growth["characterExperience"] = serde_json::to_value(cumulative).unwrap_or(Value::Null);
}

fn overlay_weapon_experience(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    let mut required: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
    for row in rows {
        let Some(level) = row.get("level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(values) = row.get("requiredExps").and_then(Value::as_array) else {
            continue;
        };
        if (1..=90).contains(&level) {
            required.insert(
                level,
                values
                    .iter()
                    .filter_map(Value::as_u64)
                    .filter_map(|raw| u32::try_from(raw).ok())
                    .collect(),
            );
        }
    }
    if required.len() != 90 || required.values().any(|values| values.len() != 5) {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "weaponExperience",
            "AnimeGameData 武器经验表不完整，沿用成长基线",
        ));
        return;
    }
    let mut curves: Vec<Vec<u32>> = Vec::with_capacity(5);
    for (index, max_level) in [70_usize, 70, 90, 90, 90].into_iter().enumerate() {
        let mut curve: Vec<u32> = vec![0];
        for level in 1..max_level {
            let value = required
                .get(&u64::try_from(level).unwrap_or(0))
                .and_then(|values| values.get(index))
                .copied()
                .unwrap_or(0);
            let next = curve.last().copied().unwrap_or(0).saturating_add(value);
            curve.push(next);
        }
        curves.push(curve);
    }
    growth["weaponExperience"] = serde_json::to_value(curves).unwrap_or(Value::Null);
}

fn overlay_extra_level_costs(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    match parse_extra_level_costs(rows) {
        Ok(costs) => {
            growth["extraLevelCosts"] = serde_json::to_value(costs).unwrap_or(Value::Null);
        }
        Err(reason) => warnings.push(CoverageWarning::new(
            "core",
            None,
            "extraLevelCosts",
            format!("AnimeGameData 95/100 级混淆字段结构校验失败（{reason}），沿用成长基线"),
        )),
    }
}

/// Parses the obfuscated `AvatarExtraLevelExcelConfigData` rows.
///
/// The obfuscated keys change between game builds, so the parser identifies
/// the target level structurally: each row carries two integer level fields and
/// a `costItems` list. The larger integer is the reached level, the smaller one
/// is the previous level, and the only material must be 无主的命星 (`104300`).
pub(crate) fn parse_extra_level_costs(rows: &[Value]) -> Result<Vec<ExtraLevelCostRow>, String> {
    let mut costs = Vec::new();
    for row in rows {
        let Some(items) = row.get("costItems").and_then(Value::as_array) else {
            return Err("缺少 costItems".to_owned());
        };
        let Some(item) = items.first() else {
            return Err("costItems 为空".to_owned());
        };
        let Some(material) = item.get("id").and_then(Value::as_u64) else {
            return Err("消耗材料缺少 id".to_owned());
        };
        if material != u64::from(MASTERLESS_STELLA_FORTUNA_ID.get()) {
            return Err(format!("材料 {material} 不是无主的命星"));
        }
        let count = item
            .get("count")
            .and_then(Value::as_u64)
            .and_then(|raw| u32::try_from(raw).ok())
            .ok_or_else(|| "消耗材料缺少 count".to_owned())?;
        let mut levels: Vec<u64> = row
            .as_object()
            .map(|object| {
                object
                    .iter()
                    .filter(|(key, _)| key.as_str() != "costItems")
                    .filter_map(|(_, value)| value.as_u64())
                    .filter(|value| (1..=100).contains(value))
                    .collect()
            })
            .unwrap_or_default();
        levels.sort_unstable();
        levels.dedup();
        if levels.len() != 2 {
            return Err("无法从混淆字段识别起止等级".to_owned());
        }
        let from = levels[0];
        let level = levels[1];
        if level <= from {
            return Err("起止等级顺序无效".to_owned());
        }
        costs.push(ExtraLevelCostRow {
            level: u8::try_from(level).map_err(|_| "等级超出 u8".to_owned())?,
            material: u32::try_from(material).map_err(|_| "材料 ID 超出 u32".to_owned())?,
            count,
        });
    }
    costs.sort_by_key(|cost| cost.level);
    if costs.is_empty() {
        return Err("额外等级消耗表为空".to_owned());
    }
    if !costs.iter().any(|cost| cost.level == 95) || !costs.iter().any(|cost| cost.level == 100) {
        return Err("额外等级消耗表未覆盖 95 与 100 级".to_owned());
    }
    Ok(costs)
}

/// One parsed extra level cost row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtraLevelCostRow {
    /// Character level reached.
    pub level: u8,
    /// Consumed material ID.
    pub material: u32,
    /// Consumed count.
    pub count: u32,
}

fn overlay_artifact_main_stats(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    match parse_artifact_main_stats(rows) {
        Ok(parsed) => {
            growth["artifactMainStats"] = Value::Array(parsed);
        }
        Err(reason) => warnings.push(CoverageWarning::new(
            "core",
            None,
            "artifactMainStats",
            format!("AnimeGameData 圣遗物主词条表不可用（{reason}），沿用成长基线"),
        )),
    }
}

fn parse_artifact_main_stats(rows: &[Value]) -> Result<Vec<Value>, String> {
    let mut parsed = Vec::new();
    for row in rows {
        let Some(rank) = row.get("rank").and_then(Value::as_u64) else {
            continue;
        };
        let Some(level) = row.get("level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(rank) = u8::try_from(rank)
            .ok()
            .filter(|rank| (1..=5).contains(rank))
        else {
            continue;
        };
        let Some(level) = u8::try_from(level.saturating_sub(1))
            .ok()
            .filter(|level| *level <= ARTIFACT_MAX_LEVEL)
        else {
            continue;
        };
        let mut values = Map::new();
        for prop in row
            .get("addProps")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(kind) = prop.get("propType").and_then(Value::as_str) else {
                continue;
            };
            let Some(stat) = parse_stat_key(kind) else {
                continue;
            };
            let Some(value) = prop.get("value").and_then(Value::as_f64) else {
                continue;
            };
            if value.is_finite() && value > 0.0 {
                values.insert(stat.as_key().to_owned(), Value::from(value));
            }
        }
        if values.is_empty() {
            continue;
        }
        parsed.push(json!({
            "rarity": rank,
            "level": level,
            "values": Value::Object(values),
        }));
    }
    if parsed.is_empty() {
        return Err("没有可用的主词条行".to_owned());
    }
    Ok(parsed)
}

fn overlay_artifact_sub_stats(
    rows: Option<&Vec<Value>>,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(rows) = rows else {
        return;
    };
    match parse_artifact_sub_stats(rows) {
        Ok(parsed) => {
            growth["artifactSubStats"] = Value::Array(parsed);
        }
        Err(reason) => warnings.push(CoverageWarning::new(
            "core",
            None,
            "artifactSubStats",
            format!("AnimeGameData 圣遗物副词条表不可用（{reason}），沿用成长基线"),
        )),
    }
}

fn parse_artifact_sub_stats(rows: &[Value]) -> Result<Vec<Value>, String> {
    let mut grouped: BTreeMap<(u8, String), BTreeSet<u64>> = BTreeMap::new();
    for row in rows {
        let Some(depot) = row.get("depotId").and_then(Value::as_u64) else {
            continue;
        };
        let rarity = u8::try_from(depot / 100).map_err(|_| "depotId 超出范围".to_owned())?;
        if !(1..=5).contains(&rarity) {
            continue;
        }
        let Some(kind) = row.get("propType").and_then(Value::as_str) else {
            continue;
        };
        let Some(stat) = parse_stat_key(kind) else {
            continue;
        };
        let Some(value) = row.get("propValue").and_then(Value::as_f64) else {
            continue;
        };
        if value.is_finite() && value > 0.0 {
            grouped
                .entry((rarity, stat.as_key().to_owned()))
                .or_default()
                .insert((value * 1000.0).round() as u64);
        }
    }
    if grouped.is_empty() {
        return Err("没有可用的副词条档位".to_owned());
    }
    let mut parsed = Vec::new();
    for ((rarity, stat), values) in grouped {
        let values: Vec<f64> = values
            .into_iter()
            .map(|value| value as f64 / 1000.0)
            .collect();
        parsed.push(json!({
            "rarity": rarity,
            "stat": stat,
            "values": values,
        }));
    }
    Ok(parsed)
}

fn overlay_gacha(
    snap: &crate::input::SourceData,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<(), GenError> {
    let mut events = snap.gacha.clone();
    events.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.start.cmp(&right.start))
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.order.cmp(&right.order))
    });
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for event in events {
        if !seen.insert((event.kind, event.version.clone(), event.order)) {
            warnings.push(CoverageWarning::new(
                "gacha",
                Some(u32::from(event.kind)),
                "event",
                format!(
                    "重复卡池 {}:{:?}:{}，已跳过",
                    event.kind, event.version, event.order
                ),
            ));
            continue;
        }
        if event.up_five_stars.is_empty() {
            warnings.push(CoverageWarning::new(
                "gacha",
                Some(u32::from(event.kind)),
                "upFiveStars",
                format!("{}:{} 缺少 UP 五星，已跳过", event.version, event.order),
            ));
            continue;
        }
        rows.push(json!({
            "kind": event.kind,
            "version": event.version,
            "order": event.order,
            "name": event.name,
            "start": event.start,
            "end": event.end,
            "upFiveStars": event.up_five_stars,
            "upFourStars": event.up_four_stars,
        }));
    }
    if rows.is_empty() {
        return Err(GenError::Invalid(
            "Snap.Metadata 卡池历史全部无效".to_owned(),
        ));
    }
    growth["gachaEvents"] = Value::Array(rows);
    if let Some(standard) = growth.get("standardFiveStars").cloned() {
        let ids: BTreeSet<u64> = standard
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        if ids.is_empty() {
            return Err(GenError::Invalid("常驻五星列表为空".to_owned()));
        }
    }
    Ok(())
}

fn overlay_snap_artifact_tables(
    snap: &crate::input::SourceData,
    growth: &mut Value,
    warnings: &mut Vec<CoverageWarning>,
) {
    let Some(levels) = snap.core.get("snapReliquaryMainAffixLevel") else {
        return;
    };
    let mut parsed = Vec::new();
    for row in levels {
        let Some(rank) = row.get("Rank").and_then(Value::as_u64) else {
            continue;
        };
        let Some(level) = row.get("Level").and_then(Value::as_u64) else {
            continue;
        };
        let Some(rank) = u8::try_from(rank)
            .ok()
            .filter(|rank| (1..=5).contains(rank))
        else {
            continue;
        };
        let Some(level) = u8::try_from(level.saturating_sub(1))
            .ok()
            .filter(|level| *level <= ARTIFACT_MAX_LEVEL)
        else {
            continue;
        };
        let mut values = Map::new();
        for prop in row
            .get("Properties")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(kind) = prop.get("Type").and_then(Value::as_i64) else {
                continue;
            };
            let Some(value) = prop.get("Value").and_then(Value::as_f64) else {
                continue;
            };
            let Some(stat) = parse_stat_numeric(kind) else {
                continue;
            };
            if value.is_finite() && value > 0.0 {
                values.insert(stat.as_key().to_owned(), Value::from(value));
            }
        }
        if values.is_empty() {
            continue;
        }
        parsed.push(json!({
            "rarity": rank,
            "level": level,
            "values": Value::Object(values),
        }));
    }
    if parsed.is_empty() {
        warnings.push(CoverageWarning::new(
            "core",
            None,
            "artifactMainStats",
            "Snap.Metadata 主词条表不可用，沿用成长基线",
        ));
    } else {
        growth["artifactMainStats"] = Value::Array(parsed);
    }
}

fn build_capture(
    characters: &[Character],
    weapons: &[Weapon],
    artifact_sets: &[ArtifactSet],
    _materials: &[Material],
    artifact_keys: &BTreeMap<u32, String>,
    material_keys: &BTreeMap<u32, MaterialKey>,
    skills: &BTreeMap<u32, SkillKind>,
    bundle: &SourceBundle,
    warnings: &mut Vec<CoverageWarning>,
) -> GameDataTables {
    let mut tables = GameDataTables::default();
    for character in characters {
        tables.characters.insert(
            TableId::new(character.id.get()),
            CharacterRow {
                key: character.key.as_str().to_owned(),
                name: character.name.clone(),
            },
        );
    }
    for weapon in weapons {
        tables.weapons.insert(
            TableId::new(weapon.id.get()),
            WeaponRow {
                key: weapon.key.as_str().to_owned(),
                name: weapon.name.clone(),
                rarity: weapon.rarity.value(),
            },
        );
    }
    for (id, key) in material_keys {
        tables
            .materials
            .insert(TableId::new(*id), key.as_str().to_owned());
    }
    for (id, kind) in skills {
        tables.skills.insert(TableId::new(*id), *kind);
    }
    let set_names: BTreeMap<u32, &str> = artifact_sets
        .iter()
        .map(|set| (set.id.get(), set.name.as_str()))
        .collect();
    let Some(snap) = bundle
        .data
        .iter()
        .find(|data| data.name == SourceName::SnapMetadata)
    else {
        return tables;
    };
    if let Some(rows) = snap.core.get("snapReliquary") {
        for row in rows {
            let Some(set_id) = row.get("SetId").and_then(Value::as_u64) else {
                continue;
            };
            let Some(set_key) = artifact_keys.get(&u32::try_from(set_id).unwrap_or(0)) else {
                continue;
            };
            let Some(rarity) = row
                .get("RankLevel")
                .and_then(Value::as_u64)
                .and_then(|raw| u8::try_from(raw).ok())
            else {
                continue;
            };
            let Some(slot) = row
                .get("EquipType")
                .and_then(Value::as_i64)
                .and_then(parse_snap_slot)
            else {
                continue;
            };
            let ids = row
                .get("Ids")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |ids| {
                    ids.iter()
                        .filter_map(Value::as_u64)
                        .filter_map(|raw| u32::try_from(raw).ok())
                        .collect()
                });
            let set_name = set_names
                .get(&u32::try_from(set_id).unwrap_or(0))
                .copied()
                .unwrap_or_default()
                .to_owned();
            for id in ids {
                tables.artifacts.insert(
                    TableId::new(id),
                    ArtifactRow {
                        set: set_key.clone(),
                        set_name: set_name.clone(),
                        slot: slot.as_key().to_owned(),
                        rarity,
                    },
                );
            }
        }
    }
    if let Some(rows) = snap.core.get("snapReliquaryMainAffix") {
        for row in rows {
            let Some(id) = row.get("Id").and_then(Value::as_u64) else {
                continue;
            };
            let Some(kind) = row.get("Type").and_then(Value::as_i64) else {
                continue;
            };
            if let Some(stat) = parse_stat_numeric(kind) {
                tables.main_props.insert(
                    TableId::new(u32::try_from(id).unwrap_or(0)),
                    stat.as_key().to_owned(),
                );
            }
        }
    }
    if let Some(rows) = snap.core.get("snapReliquarySubAffix") {
        for row in rows {
            let Some(id) = row.get("Id").and_then(Value::as_u64) else {
                continue;
            };
            let Some(kind) = row.get("Type").and_then(Value::as_i64) else {
                continue;
            };
            let Some(value) = row.get("Value").and_then(Value::as_f64) else {
                continue;
            };
            if let Some(stat) = parse_stat_numeric(kind) {
                tables.sub_affixes.insert(
                    TableId::new(u32::try_from(id).unwrap_or(0)),
                    SubAffixRow {
                        property: stat.as_key().to_owned(),
                        value,
                    },
                );
            }
        }
    }
    if tables.artifacts.is_empty() {
        warnings.push(CoverageWarning::new(
            "capture",
            None,
            "artifacts",
            "Snap.Metadata 未提供圣遗物单件 ID，抓包圣遗物映射为空",
        ));
    }
    tables
}

fn parse_snap_slot(raw: i64) -> Option<SlotKey> {
    match raw {
        1 => Some(SlotKey::Flower),
        2 => Some(SlotKey::Plume),
        3 => Some(SlotKey::Sands),
        4 => Some(SlotKey::Goblet),
        5 => Some(SlotKey::Circlet),
        _ => None,
    }
}

fn collect_skill_ids(depot: &Value, skills: &mut BTreeMap<u32, SkillKind>) {
    if let Some(items) = depot.get("Skills").and_then(Value::as_array) {
        if let Some(id) = items
            .first()
            .and_then(|item| item.get("Id"))
            .and_then(Value::as_u64)
        {
            if let Ok(id) = u32::try_from(id) {
                skills.insert(id, SkillKind::Auto);
            }
        }
        if let Some(id) = items
            .get(1)
            .and_then(|item| item.get("Id"))
            .and_then(Value::as_u64)
        {
            if let Ok(id) = u32::try_from(id) {
                skills.insert(id, SkillKind::Skill);
            }
        }
    }
    if let Some(id) = depot
        .get("EnergySkill")
        .and_then(|item| item.get("Id"))
        .and_then(Value::as_u64)
    {
        if let Ok(id) = u32::try_from(id) {
            skills.insert(id, SkillKind::Burst);
        }
    }
}

fn build_growth_rules(characters: &[Character], weapons: &[Weapon]) -> GrowthRulesDocument {
    let mut rules = Vec::new();
    for character in characters {
        let rule = GrowthRule::for_character(character.id);
        rules.push(GrowthRuleEntry {
            id: character.id.get(),
            rule: rule.as_key().to_owned(),
            levels: Vec::new(),
        });
    }
    for weapon in weapons {
        let rule = GrowthRule::for_weapon(weapon.id);
        rules.push(GrowthRuleEntry {
            id: weapon.id.get(),
            rule: rule.as_key().to_owned(),
            levels: rule.quest_levels().map_or_else(Vec::new, <[u8]>::to_vec),
        });
    }
    rules.sort_by_key(|entry| entry.id);
    GrowthRulesDocument {
        schema_version: 1,
        domain: "growth-rules".to_owned(),
        rules,
        extra_level_material: MASTERLESS_STELLA_FORTUNA_ID.get(),
        starfang_levels: STARFANG_SWORD_LEVELS.to_vec(),
        parity_ids: vec![PARITY_MALE_ID.get(), PARITY_FEMALE_ID.get()],
        character_max_level: CHARACTER_MAX_LEVEL,
        weapon_max_level: WEAPON_MAX_LEVEL,
        enemy_max_level: ENEMY_MAX_LEVEL,
        artifact_max_level: ARTIFACT_MAX_LEVEL,
    }
}

fn required_text(
    record: &MergedRecord,
    domain: &'static str,
    names: &[&str],
) -> Result<String, GenError> {
    record
        .trimmed(names)
        .map(ToOwned::to_owned)
        .ok_or(GenError::MissingField {
            domain,
            id: record.id,
            field: "name",
        })
}

fn required_rarity(
    record: &MergedRecord,
    domain: &'static str,
    names: &[&str],
) -> Result<Rarity, GenError> {
    record
        .text(names)
        .and_then(parse_rarity)
        .ok_or(GenError::MissingField {
            domain,
            id: record.id,
            field: "rarity",
        })
}

fn required_weapon_type(
    record: &MergedRecord,
    domain: &'static str,
    names: &[&str],
) -> Result<WeaponType, GenError> {
    record
        .text(names)
        .and_then(parse_weapon_type)
        .ok_or(GenError::MissingField {
            domain,
            id: record.id,
            field: "weaponType",
        })
}

fn json_text<'a>(value: Option<&'a Value>, keys: &[&str]) -> Option<&'a str> {
    let value = value?;
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
}

fn text_field(value: &Value, key: &str) -> Option<String> {
    json_text(Some(value), &[key])
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned)
}

fn value_u32(value: &Value, keys: &[&str]) -> Option<u32> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_u64)
            .and_then(|raw| u32::try_from(raw).ok())
    })
}

fn value_f64(value: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_f64))
}

fn string_vec(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
}

fn parse_rarity(raw: &str) -> Option<Rarity> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "QUALITY_GREY" | "QUALITY_GRAY" => Some(Rarity::One),
        "QUALITY_GREEN" => Some(Rarity::Two),
        "QUALITY_BLUE" => Some(Rarity::Three),
        "QUALITY_PURPLE" => Some(Rarity::Four),
        "QUALITY_ORANGE" | "QUALITY_ORANGE_SP" => Some(Rarity::Five),
        other => other
            .parse::<u8>()
            .ok()
            .and_then(|value| Rarity::from_value(value).ok()),
    }
}

fn parse_element(raw: &str) -> Option<Element> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "ELEMENT_ANEMO" | "ANEMO" | "WIND" => Some(Element::Anemo),
        "ELEMENT_GEO" | "GEO" | "ROCK" => Some(Element::Geo),
        "ELEMENT_ELECTRO" | "ELECTRO" | "ELEC" => Some(Element::Electro),
        "ELEMENT_HYDRO" | "HYDRO" | "WATER" => Some(Element::Hydro),
        "ELEMENT_PYRO" | "PYRO" | "FIRE" => Some(Element::Pyro),
        "ELEMENT_CRYO" | "CRYO" | "ICE" => Some(Element::Cryo),
        "ELEMENT_DENDRO" | "DENDRO" | "GRASS" => Some(Element::Dendro),
        _ => None,
    }
}

fn parse_weapon_type(raw: &str) -> Option<WeaponType> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "WEAPON_SWORD_ONE_HAND" | "WEAPON_SWORD" | "SWORD" | "1" => Some(WeaponType::Sword),
        "WEAPON_CLAYMORE" | "CLAYMORE" | "11" => Some(WeaponType::Claymore),
        "WEAPON_POLE" | "WEAPON_POLEARM" | "POLEARM" | "13" => Some(WeaponType::Polearm),
        "WEAPON_BOW" | "BOW" | "12" => Some(WeaponType::Bow),
        "WEAPON_CATALYST" | "CATALYST" | "10" => Some(WeaponType::Catalyst),
        _ => None,
    }
}

fn parse_stat_key(raw: &str) -> Option<StatKey> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "HP" | "FIGHT_PROP_HP" | "2" => Some(StatKey::Hp),
        "HP_PERCENT" | "FIGHT_PROP_HP_PERCENT" | "3" => Some(StatKey::HpPercent),
        "ATTACK" | "FIGHT_PROP_ATTACK" | "5" => Some(StatKey::Atk),
        "ATTACK_PERCENT" | "FIGHT_PROP_ATTACK_PERCENT" | "6" => Some(StatKey::AtkPercent),
        "DEFENSE" | "FIGHT_PROP_DEFENSE" | "8" => Some(StatKey::Def),
        "DEFENSE_PERCENT" | "FIGHT_PROP_DEFENSE_PERCENT" | "9" => Some(StatKey::DefPercent),
        "ELEMENT_MASTERY" | "FIGHT_PROP_ELEMENT_MASTERY" | "28" => Some(StatKey::ElementalMastery),
        "CHARGE_EFFICIENCY" | "FIGHT_PROP_CHARGE_EFFICIENCY" | "23" => {
            Some(StatKey::EnergyRecharge)
        }
        "CRITICAL" | "FIGHT_PROP_CRITICAL" | "20" => Some(StatKey::CritRate),
        "CRITICAL_HURT" | "FIGHT_PROP_CRITICAL_HURT" | "22" => Some(StatKey::CritDamage),
        "HEAL_ADD" | "FIGHT_PROP_HEAL_ADD" | "26" => Some(StatKey::HealingBonus),
        "PHYSICAL_ADD_HURT" | "FIGHT_PROP_PHYSICAL_ADD_HURT" | "30" => {
            Some(StatKey::PhysicalDamageBonus)
        }
        "FIRE_ADD_HURT" | "FIGHT_PROP_FIRE_ADD_HURT" | "40" => Some(StatKey::PyroDamageBonus),
        "ELEC_ADD_HURT" | "FIGHT_PROP_ELEC_ADD_HURT" | "41" => Some(StatKey::ElectroDamageBonus),
        "WATER_ADD_HURT" | "FIGHT_PROP_WATER_ADD_HURT" | "42" => Some(StatKey::HydroDamageBonus),
        "WIND_ADD_HURT" | "FIGHT_PROP_WIND_ADD_HURT" | "44" => Some(StatKey::AnemoDamageBonus),
        "ROCK_ADD_HURT" | "FIGHT_PROP_ROCK_ADD_HURT" | "45" => Some(StatKey::GeoDamageBonus),
        "ICE_ADD_HURT" | "FIGHT_PROP_ICE_ADD_HURT" | "46" => Some(StatKey::CryoDamageBonus),
        // AnimeGameData names dendro as `FIGHT_PROP_GRASS_ADD_HURT`, while
        // Snap.Metadata only stores the `FightPropType` value 43.
        "GRASS_ADD_HURT" | "FIGHT_PROP_GRASS_ADD_HURT" | "43" => Some(StatKey::DendroDamageBonus),
        _ => None,
    }
}

fn parse_stat_numeric(raw: i64) -> Option<StatKey> {
    parse_stat_key(&raw.to_string())
}

fn parse_material_category(raw: &str) -> Option<MaterialCategory> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "ADSORBATE" => Some(MaterialCategory::Adsorbate),
        "AVATAR_MATERIAL" | "MATERIAL" | "ITEM_MATERIAL" => Some(MaterialCategory::AvatarMaterial),
        "CONSUME" | "CONSUMABLE" => Some(MaterialCategory::Consumable),
        "ELEM_CRYSTAL" => Some(MaterialCategory::ElementalCrystal),
        "EXCHANGE" => Some(MaterialCategory::Exchange),
        "EXP_FRUIT" => Some(MaterialCategory::ExperienceFruit),
        "FISH_BAIT" => Some(MaterialCategory::FishBait),
        "FISH_ROD" => Some(MaterialCategory::FishingRod),
        "ITEM_VIRTUAL" => Some(MaterialCategory::VirtualItem),
        "NOTICE_ADD_HP" => Some(MaterialCategory::HealingNotice),
        "WEAPON_EXP_STONE" => Some(MaterialCategory::WeaponEnhancement),
        "WOOD" => Some(MaterialCategory::Wood),
        _ => None,
    }
}

fn parse_domain_type(raw: &str) -> Option<DomainType> {
    let normalized = raw.trim().to_ascii_uppercase();
    if normalized.contains("RELIC")
        || normalized.contains("ARTIFACT")
        || normalized.contains("圣遗物")
    {
        Some(DomainType::Artifact)
    } else if normalized.contains("PROUD")
        || normalized.contains("TALENT")
        || normalized.contains("天赋")
    {
        Some(DomainType::CharacterTalent)
    } else if normalized.contains("WEAPON") || normalized.contains("武器") {
        Some(DomainType::WeaponAscension)
    } else {
        None
    }
}

fn parse_enemy_type(raw: &str) -> Option<EnemyType> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "COMMON" | "0" => Some(EnemyType::Common),
        "ELITE" | "1" => Some(EnemyType::Elite),
        "BOSS" | "2" => Some(EnemyType::Boss),
        _ => None,
    }
}

fn parse_monster_type(raw: &str) -> Option<MonsterType> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "MONSTER_ORDINARY" | "ORDINARY" | "0" => Some(MonsterType::Ordinary),
        "MONSTER_BOSS" | "BOSS" | "1" => Some(MonsterType::Boss),
        _ => None,
    }
}

fn parse_food_type(raw: &str) -> Option<FoodType> {
    let normalized = raw.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "NORMAL" | "1" => Some(FoodType::Normal),
        "SPECIALTY" | "2" => Some(FoodType::Specialty),
        _ => None,
    }
}

fn parse_food_filter(raw: &str) -> Option<FoodFilter> {
    let normalized = raw.trim().to_ascii_uppercase();
    if normalized.contains("HEAL") || normalized.contains("回复") {
        Some(FoodFilter::Healing)
    } else if normalized.contains("ATTACK") || normalized.contains("攻击") {
        Some(FoodFilter::Attack)
    } else if normalized.contains("DEFENSE") || normalized.contains("防御") {
        Some(FoodFilter::Defense)
    } else if normalized.contains("FUNCTION") || normalized.contains("功能") {
        Some(FoodFilter::Functional)
    } else {
        None
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::unreadable_literal,
    reason = "fixture assertions fail fast with their context and use upstream item IDs verbatim"
)]
mod tests {
    use super::*;

    fn extra_row(from: u64, to: u64, count: u64) -> Value {
        json!({
            "costItems": [{ "id": 104300, "count": count }],
            "OBFUSCATED_FROM": from,
            "OBFUSCATED_TO": to,
            "COLOR": "A25555FF"
        })
    }

    #[test]
    fn extra_level_cost_parser_reads_obfuscated_fields_structurally() {
        let rows = vec![extra_row(90, 95, 1), extra_row(95, 100, 2)];
        let parsed = parse_extra_level_costs(&rows).expect("parses");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].level, 95);
        assert_eq!(parsed[0].count, 1);
        assert_eq!(parsed[1].level, 100);
        assert_eq!(parsed[1].count, 2);
    }

    #[test]
    fn extra_level_cost_parser_rejects_wrong_material_and_levels() {
        let rows = vec![json!({
            "costItems": [{ "id": 202, "count": 1 }],
            "A": 90,
            "B": 95
        })];
        assert!(parse_extra_level_costs(&rows).is_err());

        let rows = vec![extra_row(90, 95, 1)];
        assert!(parse_extra_level_costs(&rows).is_err());
    }

    fn traveler_record() -> MergedRecord {
        let combat = |name: &str| {
            json!({
                "name": name,
                "description": "描述",
                "attributes": { "labels": ["伤害|{param1:F1P}"] }
            })
        };
        let mut constellations = Map::new();
        for level in 1..=6 {
            constellations.insert(
                format!("c{level}"),
                json!({ "name": format!("命座{level}"), "description": "命座描述" }),
            );
        }
        let mut talents = Map::new();
        talents.insert("combat1".to_owned(), combat("普通攻击"));
        talents.insert("combat2".to_owned(), combat("元素战技"));
        talents.insert("combat3".to_owned(), combat("元素爆发"));
        talents.insert(
            "passive1".to_owned(),
            json!({ "name": "固有天赋", "description": "描述" }),
        );
        let mut stats = Map::new();
        for key in ["combat1", "combat2", "combat3"] {
            stats.insert(
                key.to_owned(),
                json!({ "param1": [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5] }),
            );
        }
        let depot = json!({
            "talents": Value::Object(talents),
            "constellations": Value::Object(constellations),
            "talentStats": Value::Object(stats),
        });
        let mut depots = Map::new();
        for element in ["Anemo", "Geo", "Electro", "Hydro", "Pyro", "Cryo", "Dendro"] {
            depots.insert(element.to_owned(), depot.clone());
        }
        let mut fields = BTreeMap::new();
        fields.insert(
            "travelerDepots".to_owned(),
            crate::input::FieldValue::Json(Value::Object(depots)),
        );
        MergedRecord {
            id: 10_000_005,
            fields,
            sources: BTreeMap::new(),
            first_source: SourceName::GenshinDb,
            origin: "fixture".to_owned(),
        }
    }

    #[test]
    fn traveler_has_seven_element_depots() {
        let record = traveler_record();
        let mut warnings = Vec::new();
        let depots = build_traveler_depots(&record, &BTreeMap::new(), &mut warnings)
            .expect("builds traveler");
        let CharacterDepots::Traveler(traveler) = depots else {
            panic!("expected traveler depots");
        };
        assert_eq!(traveler.skill_depots.len(), 7);
        assert_eq!(traveler.elements(), Element::ALL.to_vec());
        assert_eq!(traveler.loadout_key.as_str(), "Traveler");
        for depot in &traveler.skill_depots {
            assert_eq!(depot.good_key.as_str(), depot.element.traveler_good_key());
            assert_eq!(
                depot.growth_key,
                TravelerGrowthKey::for_element(depot.element)
            );
        }
        traveler.validate().expect("traveler depots validate");
    }

    #[test]
    fn special_growth_rules_match_the_schema_contract() {
        assert_eq!(
            GrowthRule::for_character(InternalId::new(10_000_117)),
            GrowthRule::ParityMale
        );
        assert_eq!(
            GrowthRule::for_character(InternalId::new(10_000_118)),
            GrowthRule::ParityFemale
        );
        assert_eq!(
            GrowthRule::for_weapon(InternalId::new(11_521)),
            GrowthRule::QuestMilestone
        );
        assert_eq!(
            GrowthRule::QuestMilestone.quest_levels(),
            Some(STARFANG_SWORD_LEVELS.as_slice())
        );
    }

    #[test]
    fn commission_achievements_use_explicit_id_table_not_description_keywords() {
        for id in 84_501..=84_584 {
            assert!(is_commission_achievement(id), "{id} should be a commission");
        }
        assert!(is_commission_achievement(84_054), "84054 安娜冒险记");
        for id in [
            0_u32, 8_001, 80_126, 80_141, 80_159, 81_213, 84_000, 84_015, 84_053, 84_055, 84_500,
            84_585, 99_999,
        ] {
            assert!(
                !is_commission_achievement(id),
                "{id} must not be a commission"
            );
        }
    }

    #[test]
    fn achievement_group_reward_name_falls_back_to_material_name() {
        let record = MergedRecord {
            id: 1,
            fields: BTreeMap::from([
                (
                    "name".to_owned(),
                    crate::input::FieldValue::Text("尘世巡游·第一辑".to_owned()),
                ),
                (
                    "reward".to_owned(),
                    crate::input::FieldValue::Json(json!({
                        "id": 210_021,
                        "name": ""
                    })),
                ),
            ]),
            sources: BTreeMap::new(),
            first_source: SourceName::GenshinDb,
            origin: "fixture".to_owned(),
        };
        let names = BTreeMap::from([(210_021_u32, "成就·游遍".to_owned())]);
        let mut warnings = Vec::new();
        let groups = build_achievement_groups(&[record], &names, &mut warnings)
            .expect("builds group with material reward name");
        assert_eq!(
            groups[0].reward.as_ref().map(|reward| reward.name.as_str()),
            Some("成就·游遍")
        );
    }

    #[test]
    fn stat_and_rarity_mappings_cover_both_sources() {
        assert_eq!(parse_rarity("QUALITY_ORANGE"), Some(Rarity::Five));
        assert_eq!(parse_rarity("5"), Some(Rarity::Five));
        assert_eq!(parse_weapon_type("WEAPON_POLE"), Some(WeaponType::Polearm));
        assert_eq!(
            parse_stat_key("FIGHT_PROP_CRITICAL_HURT"),
            Some(StatKey::CritDamage)
        );
        assert_eq!(parse_stat_key("22"), Some(StatKey::CritDamage));
        assert_eq!(
            parse_stat_key("FIGHT_PROP_GRASS_ADD_HURT"),
            Some(StatKey::DendroDamageBonus)
        );
        assert_eq!(parse_stat_key("43"), Some(StatKey::DendroDamageBonus));
        assert_eq!(parse_element("ELEMENT_PYRO"), Some(Element::Pyro));
    }
}
