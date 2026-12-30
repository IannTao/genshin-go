//! Single native icon deep module shared by every player-facing page.
//!
//! `NativeIcons` owns the only `ImageCache` consumer for icons, the single
//! `item_icon` URL resolution rules, and the structured `ready`/`missing`/
//! `failed` JSON projection. Legacy request payloads from the profile,
//! inventory, achievement, encyclopedia, wishes and daily-note pages are all
//! accepted and normalized into the same `IconRef` union.

use crate::encyclopedia::{Category, Data, Encyclopedia};
use crate::image_cache::{ImageCache, ImageOutcome};
use crate::item_icon::{
    AbilityKind, AbilitySlot, ability_icon_url_for_kind, ability_icon_url_for_name,
    character_icon_url, entry_icon_url, entry_icon_url_for_slot, gacha_icon_url,
    resolve_item_entry, trusted_https_url,
};
use nsh_core::prelude::*;
use serde_json::Value;
use std::cell::RefCell;

/// One profile roster/detail icon reference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProfileIconRef {
    Character {
        key: String,
        config_id: Option<String>,
    },
    Gacha {
        key: String,
        config_id: Option<String>,
    },
    Weapon {
        key: String,
    },
    Artifact {
        set_key: String,
        slot: String,
    },
    Item {
        key: String,
    },
    Ability {
        key: String,
        config_id: Option<String>,
        element: Option<String>,
        ability: AbilityKind,
    },
}

/// One achievement group or reward item icon reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AchievementIconKind {
    Group,
    Item,
}

/// One daily-note metric slot with a fixed official material key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DailyNoteIconSlot {
    Resin,
    Expedition,
    HomeCoin,
    Commission,
    Lixing,
}

impl DailyNoteIconSlot {
    const fn material_key(self) -> &'static str {
        match self {
            Self::Resin => "OriginalResin",
            Self::Expedition => "CompanionshipEXP",
            Self::HomeCoin => "RealmCurrency",
            Self::Commission => "AdventureEXP",
            Self::Lixing => "DustOfEnlightenment",
        }
    }

    fn from_key(value: &str) -> Option<Self> {
        match value {
            "resin" => Some(Self::Resin),
            "expedition" => Some(Self::Expedition),
            "home_coin" => Some(Self::HomeCoin),
            "commission" => Some(Self::Commission),
            "lixing" => Some(Self::Lixing),
            _ => None,
        }
    }
}

/// Encyclopedia entry icon variant selector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum EncyclopediaIconKind {
    Entry,
    Slot(Option<String>),
    Side,
    Ascension,
    Gacha {
        config_id: Option<String>,
    },
    Ability {
        icon_name: String,
        element: Option<String>,
        config_id: Option<String>,
    },
}

/// One encyclopedia or wish entry icon reference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EncyclopediaIconRef {
    pub(crate) category: Category,
    pub(crate) slug: String,
    pub(crate) kind: EncyclopediaIconKind,
}

/// Union of every icon request shape consumed by `NativeIcons`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum IconRef {
    Profile(ProfileIconRef),
    Inventory {
        category: Category,
        key: String,
        slot: Option<String>,
    },
    Achievement {
        kind: AchievementIconKind,
        id: i64,
    },
    Encyclopedia(EncyclopediaIconRef),
    DailyNoteSlot(DailyNoteIconSlot),
    ExpeditionAvatar {
        url: String,
    },
}

/// Parses one legacy or canonical JSON request into the typed `IconRef` union.
#[expect(
    clippy::too_many_lines,
    reason = "one legacy request parser keeps every page payload shape together"
)]
pub(crate) fn parse_icon_ref(request: &Value) -> Result<IconRef, &'static str> {
    let object = request.as_object().ok_or("unresolved")?;
    let category = object.get("category").and_then(Value::as_str);
    if let Some(category_key) = category {
        let category = category_from_key(category_key).ok_or("unresolved")?;
        if let Some(slug) = object.get("slug").and_then(Value::as_str) {
            let kind = match object
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("entry")
            {
                "entry" => EncyclopediaIconKind::Entry,
                "slot" => EncyclopediaIconKind::Slot(
                    object
                        .get("slot")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                ),
                "side" => EncyclopediaIconKind::Side,
                "ascension" => EncyclopediaIconKind::Ascension,
                "gacha" => EncyclopediaIconKind::Gacha {
                    config_id: string_field(object, "configId"),
                },
                "ability" => EncyclopediaIconKind::Ability {
                    icon_name: string_field(object, "iconName").ok_or("unresolved")?,
                    element: string_field(object, "element"),
                    config_id: string_field(object, "configId"),
                },
                _ => return Err("unresolved"),
            };
            return Ok(IconRef::Encyclopedia(EncyclopediaIconRef {
                category,
                slug: slug.to_owned(),
                kind,
            }));
        }
        let key = object
            .get("key")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or("unresolved")?;
        return Ok(IconRef::Inventory {
            category,
            key,
            slot: string_field(object, "slot"),
        });
    }

    match object.get("kind").and_then(Value::as_str) {
        Some("character") => Ok(IconRef::Profile(ProfileIconRef::Character {
            key: string_field(object, "key").ok_or("unresolved")?,
            config_id: string_field(object, "configId"),
        })),
        Some("gacha") => Ok(IconRef::Profile(ProfileIconRef::Gacha {
            key: string_field(object, "key").ok_or("unresolved")?,
            config_id: string_field(object, "configId"),
        })),
        Some("weapon") => Ok(IconRef::Profile(ProfileIconRef::Weapon {
            key: string_field(object, "key").ok_or("unresolved")?,
        })),
        Some("artifact") => Ok(IconRef::Profile(ProfileIconRef::Artifact {
            set_key: string_field(object, "setKey").ok_or("unresolved")?,
            slot: string_field(object, "slot").ok_or("unresolved")?,
        })),
        Some("item") if object.contains_key("id") => Ok(IconRef::Achievement {
            kind: AchievementIconKind::Item,
            id: numeric_id(object.get("id")).ok_or("unresolved")?,
        }),
        Some("item") => Ok(IconRef::Profile(ProfileIconRef::Item {
            key: string_field(object, "key").ok_or("unresolved")?,
        })),
        Some("group") => Ok(IconRef::Achievement {
            kind: AchievementIconKind::Group,
            id: numeric_id(object.get("id")).ok_or("unresolved")?,
        }),
        Some("skill") => {
            let ability = match string_field(object, "slot").as_deref() {
                Some("normalAttack") => AbilityKind::Skill(AbilitySlot::NormalAttack),
                Some("elementalSkill") => AbilityKind::Skill(AbilitySlot::ElementalSkill),
                Some("elementalBurst") => AbilityKind::Skill(AbilitySlot::ElementalBurst),
                _ => return Err("unresolved"),
            };
            Ok(IconRef::Profile(ProfileIconRef::Ability {
                key: string_field(object, "key").ok_or("unresolved")?,
                config_id: string_field(object, "configId"),
                element: string_field(object, "element"),
                ability,
            }))
        }
        Some("passive") => {
            let index = string_field(object, "index")
                .and_then(|value| value.parse::<usize>().ok())
                .ok_or("unresolved")?;
            Ok(IconRef::Profile(ProfileIconRef::Ability {
                key: string_field(object, "key").ok_or("unresolved")?,
                config_id: string_field(object, "configId"),
                element: string_field(object, "element"),
                ability: AbilityKind::Passive(index),
            }))
        }
        Some("constellation") => {
            let level = object
                .get("level")
                .and_then(Value::as_u64)
                .or_else(|| {
                    object.get("index").and_then(|value| {
                        value
                            .as_u64()
                            .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
                    })
                })
                .and_then(|value| u8::try_from(value).ok())
                .ok_or("unresolved")?;
            Ok(IconRef::Profile(ProfileIconRef::Ability {
                key: string_field(object, "key").ok_or("unresolved")?,
                config_id: string_field(object, "configId"),
                element: string_field(object, "element"),
                ability: AbilityKind::Constellation(level),
            }))
        }
        Some("slot") => Ok(IconRef::DailyNoteSlot(
            string_field(object, "slot")
                .as_deref()
                .and_then(DailyNoteIconSlot::from_key)
                .ok_or("unresolved")?,
        )),
        Some("expedition_avatar") => Ok(IconRef::ExpeditionAvatar {
            url: string_field(object, "url").ok_or("unresolved")?,
        }),
        _ => Err("unresolved"),
    }
}

/// Resolves one typed icon reference to its official URL.
pub(crate) fn resolve_icon_ref(data: &Data, icon: &IconRef) -> Result<String, &'static str> {
    let url = match icon {
        IconRef::Profile(profile) => resolve_profile_icon(data, profile),
        IconRef::Inventory {
            category,
            key,
            slot,
        } => resolve_item_entry(data, *category, key).and_then(|entry| match category {
            Category::ArtifactSets => entry_icon_url_for_slot(data, entry, slot.as_deref()),
            Category::Characters => character_icon_url(data, entry, None),
            _ => entry_icon_url(data, entry),
        }),
        IconRef::Achievement { kind, id } => {
            let category = match kind {
                AchievementIconKind::Group => Category::AchievementGroups,
                AchievementIconKind::Item => Category::Materials,
            };
            data.by_internal_id(category, *id)
                .and_then(|entry| entry_icon_url(data, entry))
        }
        IconRef::Encyclopedia(reference) => resolve_encyclopedia_icon(data, reference),
        IconRef::DailyNoteSlot(slot) => {
            resolve_item_entry(data, Category::Materials, slot.material_key())
                .and_then(|entry| entry_icon_url(data, entry))
        }
        IconRef::ExpeditionAvatar { url } => trusted_https_url(url),
    };
    url.ok_or(
        if matches!(icon, IconRef::Profile(ProfileIconRef::Gacha { .. })) {
            "splash_unavailable"
        } else {
            "unresolved"
        },
    )
}

/// Parses and resolves one raw JSON icon request.
pub(crate) fn resolve_icon_request(data: &Data, request: &Value) -> Result<String, &'static str> {
    let icon = parse_icon_ref(request)?;
    resolve_icon_ref(data, &icon)
}

fn resolve_profile_icon(data: &Data, icon: &ProfileIconRef) -> Option<String> {
    match icon {
        ProfileIconRef::Character { key, config_id } => {
            let entry = data
                .by_good_key(key)
                .filter(|entry| entry.category() == Category::Characters)?;
            character_icon_url(data, entry, config_id.as_deref())
        }
        ProfileIconRef::Gacha { key, config_id } => {
            let entry = data
                .by_good_key(key)
                .filter(|entry| entry.category() == Category::Characters)?;
            gacha_icon_url(data, entry, config_id.as_deref())
        }
        ProfileIconRef::Weapon { key } => {
            let entry = resolve_item_entry(data, Category::Weapons, key)?;
            entry_icon_url(data, entry)
        }
        ProfileIconRef::Item { key } => {
            let entry = resolve_item_entry(data, Category::Materials, key)?;
            entry_icon_url(data, entry)
        }
        ProfileIconRef::Artifact { set_key, slot } => {
            let entry = resolve_item_entry(data, Category::ArtifactSets, set_key)?;
            entry_icon_url_for_slot(data, entry, Some(slot))
        }
        ProfileIconRef::Ability {
            key,
            config_id,
            element,
            ability,
        } => {
            let entry = resolve_item_entry(data, Category::Characters, key)?;
            ability_icon_url_for_kind(
                data,
                entry,
                *ability,
                config_id.as_deref(),
                element.as_deref(),
            )
        }
    }
}

fn resolve_encyclopedia_icon(data: &Data, reference: &EncyclopediaIconRef) -> Option<String> {
    let entry = data.by_slug(reference.category, &reference.slug)?;
    match &reference.kind {
        EncyclopediaIconKind::Entry => entry_icon_url(data, entry),
        EncyclopediaIconKind::Slot(slot) => entry_icon_url_for_slot(data, entry, slot.as_deref()),
        EncyclopediaIconKind::Side => crate::item_icon::character_side_icon_url(data, entry),
        EncyclopediaIconKind::Ascension => crate::item_icon::weapon_ascension_icon_url(data, entry),
        EncyclopediaIconKind::Gacha { config_id } => {
            gacha_icon_url(data, entry, config_id.as_deref())
        }
        EncyclopediaIconKind::Ability {
            icon_name,
            element,
            config_id,
        } => ability_icon_url_for_name(
            data,
            entry,
            icon_name,
            config_id.as_deref(),
            element.as_deref(),
        ),
    }
}

fn string_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn numeric_id(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64)
}

fn category_from_key(key: &str) -> Option<Category> {
    match key {
        "characters" => Some(Category::Characters),
        "weapons" => Some(Category::Weapons),
        "artifact-sets" => Some(Category::ArtifactSets),
        "materials" => Some(Category::Materials),
        "domains" => Some(Category::Domains),
        "enemies" => Some(Category::Enemies),
        "achievements" => Some(Category::Achievements),
        "achievement-groups" => Some(Category::AchievementGroups),
        "foods" => Some(Category::Foods),
        "crafts" => Some(Category::Crafts),
        _ => None,
    }
}

#[derive(Clone, Default)]
struct IconService {
    encyclopedia: Option<Encyclopedia>,
    image_cache: Option<ImageCache>,
}

thread_local! {
    static SERVICE: RefCell<Option<IconService>> = const { RefCell::new(None) };
}

/// Installs the shared encyclopedia snapshot and the one image cache instance.
pub(crate) fn install(encyclopedia: Option<Encyclopedia>, image_cache: Option<ImageCache>) {
    SERVICE.with(|slot| {
        *slot.borrow_mut() = Some(IconService {
            encyclopedia,
            image_cache,
        });
    });
}

fn current_service() -> IconService {
    SERVICE.with(|slot| slot.borrow().clone().unwrap_or_default())
}

/// Legacy-compatible icon request payload normalized by the icon deep module.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct IconRequest {
    /// Encyclopedia category key, when the request targets an encyclopedia entry.
    #[prop(skip_none)]
    pub category: Option<String>,
    /// Catalog key for profile or inventory icons.
    #[prop(skip_none)]
    pub key: Option<String>,
    /// Encyclopedia entry slug.
    #[prop(skip_none)]
    pub slug: Option<String>,
    /// Icon variant key.
    #[prop(skip_none)]
    pub kind: Option<String>,
    /// Slot or ability slot key.
    #[prop(skip_none)]
    pub slot: Option<String>,
    /// Encyclopedia ability icon name.
    #[prop(skip_none)]
    pub icon_name: Option<String>,
    /// Character element key.
    #[prop(skip_none)]
    pub element: Option<String>,
    /// Character config id.
    #[prop(skip_none)]
    pub config_id: Option<String>,
    /// Artifact set key.
    #[prop(skip_none)]
    pub set_key: Option<String>,
    /// Achievement group or reward id.
    #[prop(skip_none)]
    pub id: Option<i64>,
    /// Expedition avatar URL.
    #[prop(skip_none)]
    pub url: Option<String>,
    /// Optional rarity hint carried by page icon references.
    #[prop(skip_none)]
    pub rarity: Option<u32>,
    /// Optional constellation index or level.
    #[prop(skip_none)]
    pub index: Option<String>,
}

/// Structured result of loading one official icon.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct IconResponse {
    /// `ready`, `missing` or `failed`.
    pub status: String,
    /// Cached local file path when ready.
    pub path: Option<String>,
    /// Classified failure or missing reason.
    pub reason: Option<String>,
}

pub(crate) fn icon_outcome_json(outcome: ImageOutcome) -> IconResponse {
    match outcome {
        ImageOutcome::Cached(path) => IconResponse {
            status: "ready".to_owned(),
            path: Some(path.to_string_lossy().into_owned()),
            reason: None,
        },
        ImageOutcome::Unavailable(failure) => IconResponse {
            status: "failed".to_owned(),
            path: None,
            reason: Some(failure.code().to_owned()),
        },
    }
}

pub(crate) fn icon_missing_json(reason: &'static str) -> IconResponse {
    IconResponse {
        status: "missing".to_owned(),
        path: None,
        reason: Some(reason.to_owned()),
    }
}

/// Loads one official icon from the shared disk cache.
pub(crate) async fn icon_json(data: &Data, cache: &ImageCache, request: &Value) -> IconResponse {
    match resolve_icon_request(data, request) {
        Ok(url) => icon_outcome_json(cache.load(&url).await),
        Err(reason) => icon_missing_json(reason),
    }
}

/// Unified native icon module shared by profile, inventory, daily note,
/// achievements, encyclopedia and wishes pages.
#[module]
pub struct NativeIcons;

#[module]
impl NativeIcons {
    /// Loads one official icon and returns its structured status.
    pub(crate) async fn icon(request: IconRequest) -> IconResponse {
        let service = current_service();
        let Some(cache) = service.image_cache else {
            return icon_missing_json("unavailable");
        };
        let Some(encyclopedia) = service.encyclopedia else {
            return icon_missing_json("unavailable");
        };
        let Ok(data) = encyclopedia.data() else {
            return icon_missing_json("unavailable");
        };
        let payload = nsh_core::element::to_json(&request).unwrap_or(Value::Null);
        icon_json(&data, &cache, &payload).await
    }
}

#[cfg(test)]
mod tests;
