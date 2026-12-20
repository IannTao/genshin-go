//! Shared item icon URL resolution and asynchronous image slots for the
//! encyclopedia, roster, wishes, and inventory pages.
//!
//! The published encyclopedia pack carries `iconName` asset names while its
//! `iconUrl` fields stay empty. Character and material icons live under the
//! official game-record CDN's `character_icon/` and `equip/` folders, and each
//! artifact slot uses the set's `UI_RelicIcon_<setId>_<slot>` variant. Every
//! derived URL still goes through the bounded `ImageCache` whitelist and disk
//! cache; nothing here fetches over the network directly.

use crate::encyclopedia::{
    Category, Data, EntryRef,
    entities::{ArtifactSet, Character},
};
use crate::image_cache::{ImageCache, ImageCategory, ImageElement, Placeholder};
use genshin_go_ui::components::{IconSize, icon_svg};
use genshin_go_ui::tokens::{BORDER, CONTROL, MUTED_INK};
use nsh_core::element::{ImageSrc, image};
use nsh_core::prelude::*;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

const ORIGIN: &str = "https://upload-os-bbs.mihoyo.com/game_record/genshin";

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IconOverrides {
    #[serde(default)]
    characters: BTreeMap<String, String>,
    #[serde(default)]
    weapons: BTreeMap<String, String>,
    #[serde(default)]
    artifact_sets: BTreeMap<String, String>,
    #[serde(default)]
    materials: BTreeMap<String, String>,
}

static ICON_OVERRIDES: OnceLock<IconOverrides> = OnceLock::new();

fn icon_overrides() -> &'static IconOverrides {
    ICON_OVERRIDES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../assets/official-icon-overrides.json"))
            .unwrap_or_else(|error| {
                log::warn!("官方图标覆盖表解析失败，将继续使用游戏资料 CDN：{error}");
                IconOverrides::default()
            })
    })
}

fn override_url(
    category: Category,
    key: Option<&str>,
    slot: Option<&str>,
    set_level: bool,
) -> Option<String> {
    let key = key?.trim();
    if key.is_empty() {
        return None;
    }
    let overrides = icon_overrides();
    let url = match category {
        Category::Characters => overrides.characters.get(key),
        Category::Weapons => overrides.weapons.get(key),
        Category::ArtifactSets => {
            if let Some(slot) = slot.filter(|_| !set_level) {
                overrides
                    .artifact_sets
                    .get(&format!("{key}:{}", slot.trim().to_ascii_lowercase()))
            } else {
                overrides.artifact_sets.get(&format!("{key}:set"))
            }
        }
        Category::Materials => overrides.materials.get(key),
        _ => None,
    }?;
    is_https_url(url).then(|| url.clone())
}

fn is_https_url(url: &str) -> bool {
    url.trim().starts_with("https://") && !url.trim().is_empty()
}

/// Builds the official game-record CDN PNG URL for a typed icon asset name.
///
/// Only characters, weapons, artifact sets, and materials have a verified
/// icon-name folder mapping. Unsafe asset names are rejected so a malformed
/// pack can never inject a path or query into the cache key.
pub(crate) fn official_icon_url(category: Category, icon_name: &str) -> Option<String> {
    let icon_name = icon_name.trim();
    if icon_name.is_empty()
        || !icon_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }
    let folder = match category {
        Category::Characters => "character_icon",
        Category::Weapons | Category::ArtifactSets | Category::Materials => "equip",
        _ => return None,
    };
    Some(format!("{ORIGIN}/{folder}/{icon_name}.png"))
}

/// Returns the official CDN URL for one typed encyclopedia entry.
pub(crate) fn entry_icon_url(data: &Data, entry: EntryRef) -> Option<String> {
    entry_icon_url_for_slot(data, entry, None)
}

/// Returns the official CDN URL for one typed encyclopedia entry.
///
/// For artifact sets, `slot` selects the single-piece icon (flower, plume,
/// sands, goblet, circlet) when the pack carries slot-specific fields or when
/// the set's base `UI_RelicIcon_<setId>_<n>` name can be mapped to that slot.
pub(crate) fn entry_icon_url_for_slot(
    data: &Data,
    entry: EntryRef,
    slot: Option<&str>,
) -> Option<String> {
    let category = entry.category();
    if category == Category::ArtifactSets
        && let Some(slot) = slot
        && artifact_slot_suffix(slot).is_some()
        && let Some(set) = data.artifact_set(entry)
    {
        return artifact_slot_url(set, slot);
    }
    let key = entry_good_key(data, entry);
    let icon = match category {
        Category::Characters => data.character(entry).map(|item| &item.icon),
        Category::Weapons => data.weapon(entry).map(|item| &item.icon),
        Category::ArtifactSets => data.artifact_set(entry).map(|item| &item.icon),
        Category::Materials => data.material(entry).map(|item| &item.icon),
        Category::Domains => data.domain(entry).map(|item| &item.icon),
        Category::Enemies => data.enemy(entry).map(|item| &item.icon),
        Category::Achievements => data.achievement(entry).map(|item| &item.icon),
        Category::AchievementGroups => data.achievement_group(entry).map(|item| &item.icon),
        Category::Foods => data.food(entry).map(|item| &item.icon),
        Category::Crafts => data.craft(entry).map(|item| &item.icon),
    }?;
    icon_url_from_parts(
        category,
        key,
        None,
        category == Category::ArtifactSets,
        &icon.icon_name,
        icon.icon_url.as_deref(),
    )
}

/// Returns the official CDN URL for one owned character.
///
/// The pack unifies both Travelers under one entry whose base icon is the male
/// avatar; a captured female Traveler (`config_id` `10000007`) uses the female
/// official avatar instead.
pub(crate) fn character_icon_url(
    data: &Data,
    entry: EntryRef,
    config_id: Option<&str>,
) -> Option<String> {
    let character = data.character(entry)?;
    if let Some(url) = non_empty(character.icon.icon_url.as_deref()) {
        return url.starts_with("https://").then(|| url.to_owned());
    }
    if !character.is_traveler()
        && let Some(url) = override_url(
            Category::Characters,
            Some(character.key.as_str()),
            None,
            false,
        )
    {
        return Some(url);
    }
    let icon_name = if character.is_traveler() && config_id.map(str::trim) == Some("10000007") {
        "UI_AvatarIcon_PlayerGirl"
    } else {
        character.icon.icon_name.as_str()
    };
    official_icon_url(Category::Characters, icon_name)
}

/// Derives the `UI_RelicIcon_<setId>_<slot>` asset name for one artifact slot.
///
/// The official naming uses `4` for flower, `2` for plume, `5` for sands, `1`
/// for goblet, and `3` for circlet. The set's base icon usually ends in `_4`,
/// except circlet-only sets whose base icon ends in `_3`, so the trailing
/// slot index is replaced instead of blindly appended.
pub(crate) fn artifact_slot_icon_name(icon_name: &str, slot: &str) -> Option<String> {
    let icon_name = icon_name.trim();
    if icon_name.is_empty()
        || !icon_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }
    let suffix = artifact_slot_suffix(slot)?;
    let base = icon_name
        .rsplit_once('_')
        .and_then(|(base, last)| matches!(last, "1" | "2" | "3" | "4" | "5").then_some(base))
        .unwrap_or(icon_name);
    Some(format!("{base}_{suffix}"))
}

fn artifact_slot_suffix(slot: &str) -> Option<char> {
    match slot.trim().to_ascii_lowercase().as_str() {
        "flower" => Some('4'),
        "plume" => Some('2'),
        "sands" => Some('5'),
        "goblet" => Some('1'),
        "circlet" => Some('3'),
        _ => None,
    }
}

fn artifact_slot_url(set: &ArtifactSet, slot: &str) -> Option<String> {
    let (name, url) = match slot.trim().to_ascii_lowercase().as_str() {
        "flower" => (
            set.slot_icons.flower_icon_name.as_str(),
            set.slot_icons.flower_icon_url.as_deref(),
        ),
        "plume" => (
            set.slot_icons.plume_icon_name.as_str(),
            set.slot_icons.plume_icon_url.as_deref(),
        ),
        "sands" => (
            set.slot_icons.sands_icon_name.as_str(),
            set.slot_icons.sands_icon_url.as_deref(),
        ),
        "goblet" => (
            set.slot_icons.goblet_icon_name.as_str(),
            set.slot_icons.goblet_icon_url.as_deref(),
        ),
        "circlet" => (
            set.slot_icons.circlet_icon_name.as_str(),
            set.slot_icons.circlet_icon_url.as_deref(),
        ),
        _ => return None,
    };
    if let Some(url) = non_empty(url) {
        return url.starts_with("https://").then(|| url.to_owned());
    }
    if !name.trim().is_empty() {
        return official_icon_url(Category::ArtifactSets, name);
    }
    if let Some(url) = non_empty(set.icon.icon_url.as_deref()) {
        return url.starts_with("https://").then(|| url.to_owned());
    }
    if let Some(url) = override_url(
        Category::ArtifactSets,
        Some(set.key.as_str()),
        Some(slot),
        false,
    ) {
        return Some(url);
    }
    let derived = artifact_slot_icon_name(&set.icon.icon_name, slot)?;
    official_icon_url(Category::ArtifactSets, &derived)
}

fn icon_url_from_parts(
    category: Category,
    key: Option<&str>,
    slot: Option<&str>,
    set_level: bool,
    icon_name: &str,
    icon_url: Option<&str>,
) -> Option<String> {
    if let Some(url) = non_empty(icon_url) {
        return url.starts_with("https://").then(|| url.to_owned());
    }
    if let Some(url) = override_url(category, key, slot, set_level) {
        return Some(url);
    }
    official_icon_url(category, icon_name)
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Resolves one item query inside a single category.
///
/// Matching order is exact GOOD key, internal integer ID (for numeric fallback
/// keys), normalized GOOD key or result name (case, spacing, and punctuation
/// insensitive), then a unique GOOD base key completed with the material ID
/// suffix used by our collision disambiguation pass. This covers third-party
/// GOOD snapshots with English or localized names without hardcoding samples.
pub(crate) fn resolve_item_entry(data: &Data, category: Category, query: &str) -> Option<EntryRef> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    if let Some(entry) = data.by_good_key(query)
        && entry.category() == category
    {
        return Some(entry);
    }
    if let Ok(id) = query.parse::<i64>()
        && let Some(entry) = data.by_internal_id(category, id)
    {
        return Some(entry);
    }
    let normalized = normalize_lookup(query);
    if normalized.is_empty() {
        return None;
    }
    if category == Category::Characters
        && matches!(normalized.as_str(), "aether" | "lumine" | "空" | "荧")
        && let Some(entry) = traveler_entry(data)
    {
        return Some(entry);
    }
    for &entry in data.entries(category) {
        if category == Category::Characters
            && normalized.starts_with("traveler")
            && data.character(entry).is_some_and(Character::is_traveler)
        {
            return Some(entry);
        }
        if let Some(key) = entry_good_key(data, entry)
            && normalize_lookup(key) == normalized
        {
            return Some(entry);
        }
        if normalize_lookup(data.name(entry)) == normalized {
            return Some(entry);
        }
    }
    if category == Category::Materials {
        let mut match_count = 0_u8;
        let mut matched_entry = None;
        for &entry in data.entries(category) {
            let Some(key) = data.material(entry).map(|material| material.key.as_str()) else {
                continue;
            };
            let lowered = key.to_ascii_lowercase();
            if let Some(rest) = lowered.strip_prefix(&normalized)
                && !rest.is_empty()
                && rest.bytes().all(|byte| byte.is_ascii_digit())
            {
                match_count = match_count.saturating_add(1);
                matched_entry = Some(entry);
            }
        }
        if match_count == 1 {
            return matched_entry;
        }
    }
    None
}

/// Resolves one item query against a preferred list of categories.
pub(crate) fn resolve_item_entry_any(
    data: &Data,
    query: &str,
    categories: &[Category],
) -> Option<EntryRef> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    if let Some(entry) = data.by_good_key(query)
        && categories.contains(&entry.category())
    {
        return Some(entry);
    }
    categories
        .iter()
        .find_map(|&category| resolve_item_entry(data, category, query))
}

/// Resolves one wish record's item by numeric ID first, then by GOOD key or
/// localized/English name. Unknown kinds search both characters and weapons.
pub(crate) fn resolve_wish_entry(
    data: &Data,
    item_id: &str,
    name: Option<&str>,
    kind: crate::wishes::archive::ItemKind,
) -> Option<EntryRef> {
    use crate::wishes::archive::ItemKind;
    let categories: &[Category] = match kind {
        ItemKind::Character => &[Category::Characters],
        ItemKind::Weapon => &[Category::Weapons],
        ItemKind::Unknown => &[Category::Characters, Category::Weapons],
    };
    let item_id = item_id.trim();
    if let Ok(id) = item_id.parse::<i64>() {
        for &category in categories {
            if let Some(entry) = data.by_internal_id(category, id) {
                return Some(entry);
            }
        }
    }
    if let Some(entry) = resolve_item_entry_any(data, item_id, categories) {
        return Some(entry);
    }
    if let Some(entry) = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .and_then(|name| resolve_item_entry_any(data, name, categories))
    {
        return Some(entry);
    }
    None
}

/// Returns a sensible fallback placeholder for one encyclopedia entry.
pub(crate) fn placeholder_for_entry(data: &Data, entry: EntryRef) -> Placeholder {
    let mut placeholder = Placeholder::new(match entry.category() {
        Category::Characters => ImageCategory::Character,
        Category::Weapons => ImageCategory::Weapon,
        Category::ArtifactSets => ImageCategory::Artifact,
        Category::Materials => ImageCategory::Material,
        Category::Domains => ImageCategory::Domain,
        Category::Enemies => ImageCategory::Enemy,
        Category::Achievements | Category::AchievementGroups => ImageCategory::Achievement,
        Category::Foods => ImageCategory::Food,
        Category::Crafts => ImageCategory::Craft,
    });
    let rarity = match entry.category() {
        Category::ArtifactSets => data
            .artifact_set(entry)
            .and_then(|set| set.rarities.iter().map(|rarity| rarity.value()).max()),
        _ => data
            .rarity(entry)
            .map(crate::encyclopedia::entities::Rarity::value),
    };
    if let Some(rarity) = rarity {
        placeholder = placeholder.with_rarity(rarity);
    }
    if let Some(element) = data
        .character(entry)
        .and_then(|character| character.element)
    {
        placeholder = placeholder.with_element(match element {
            super::encyclopedia::entities::Element::Pyro => ImageElement::Pyro,
            super::encyclopedia::entities::Element::Hydro => ImageElement::Hydro,
            super::encyclopedia::entities::Element::Anemo => ImageElement::Anemo,
            super::encyclopedia::entities::Element::Electro => ImageElement::Electro,
            super::encyclopedia::entities::Element::Dendro => ImageElement::Dendro,
            super::encyclopedia::entities::Element::Cryo => ImageElement::Cryo,
            super::encyclopedia::entities::Element::Geo => ImageElement::Geo,
        });
    }
    placeholder
}

fn entry_good_key(data: &Data, entry: EntryRef) -> Option<&str> {
    match entry.category() {
        Category::Characters => Some(data.character(entry)?.key.as_str()),
        Category::Weapons => Some(data.weapon(entry)?.key.as_str()),
        Category::ArtifactSets => Some(data.artifact_set(entry)?.key.as_str()),
        Category::Materials => Some(data.material(entry)?.key.as_str()),
        _ => None,
    }
}

fn traveler_entry(data: &Data) -> Option<EntryRef> {
    data.entries(Category::Characters)
        .iter()
        .copied()
        .find(|&entry| data.character(entry).is_some_and(Character::is_traveler))
}

fn normalize_lookup(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// One asynchronous image slot that renders a cached official image once
/// loaded and a fixed-size neutral Lucide placeholder while loading or on
/// failure, so card and row heights never change.
pub(crate) struct IconSlot<'a> {
    pub(crate) images: Option<&'a ImageCache>,
    pub(crate) url: Option<String>,
    pub(crate) placeholder: Placeholder,
    pub(crate) fallback_icon: &'static str,
    pub(crate) size: f32,
    pub(crate) test_id: String,
    pub(crate) image_test_id: Option<String>,
    pub(crate) placeholder_test_id: Option<String>,
}

impl IconSlot<'_> {
    /// Builds the reactive slot view.
    pub(crate) fn view(self) -> View {
        let Self {
            images,
            url,
            placeholder,
            fallback_icon,
            size,
            test_id,
            image_test_id,
            placeholder_test_id,
        } = self;
        let cached = signal(None::<ImageSrc>);
        match (images, url) {
            (Some(cache), Some(url)) => {
                let cache = cache.clone();
                spawn(async move {
                    if let Some(path) = cache.load(&url, placeholder).await.cached_path() {
                        cached.set(Some(ImageSrc::from(path.to_string_lossy().into_owned())));
                    }
                });
            }
            (None, Some(_)) => log::debug!("图片缓存不可用，显示中性占位图：{test_id}"),
            (_, None) => log::warn!("条目缺少官方图标映射，显示中性占位图：{test_id}"),
        }
        let image_id = image_test_id.unwrap_or_else(|| format!("{test_id}-image"));
        let placeholder_id =
            placeholder_test_id.unwrap_or_else(|| format!("{test_id}-placeholder"));
        let icon_size = if size >= 48.0 {
            IconSize::Large
        } else if size >= 32.0 {
            IconSize::Medium
        } else {
            IconSize::Small
        };
        view()
            .test_id(&test_id)
            .flex_shrink(0.0)
            .w(px(size))
            .h(px(size))
            .child(dynamic(move || {
                if let Some(src) = cached.get() {
                    image(src)
                        .test_id(&image_id)
                        .w(px(size))
                        .h(px(size))
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .into_element()
                } else {
                    view()
                        .test_id(&placeholder_id)
                        .w(px(size))
                        .h(px(size))
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .bg(CONTROL)
                        .border_1()
                        .border_color(BORDER)
                        .child(
                            icon_svg(fallback_icon, icon_size)
                                .flex_shrink_0()
                                .text_color(MUTED_INK),
                        )
                        .into_element()
                }
            }))
    }
}

#[cfg(test)]
mod tests;
