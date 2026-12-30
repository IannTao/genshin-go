//! Strongly typed projection bridge for the TSX game library page.
//!
//! Shared notice/tone conventions follow \`docs/architecture/reactive-bridge.md\`.
//!
//! Every browse query, filter, page window, Chinese search and character or
//! weapon calculation runs in Rust over the shared validated snapshot. Only
//! the current page, grouped search hits and one detail projection cross into
//! `QuickJS`; the raw pack is never handed to TSX.

use super::{
    Category, Data, Encyclopedia, EntryRef, RefreshOutcome, Source, calc,
    entities::{Character, CharacterDepots, Craft, TalentCost},
    keys::{SlotKey, StatKey},
};
use genshin_go_core::local_db::LocalDb;
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

const PAGE_SIZE_DEFAULT: usize = 24;
const SEARCH_PAGE_SIZE: usize = 8;
const LINK_PAGE_SIZE: usize = 48;
const MAX_PAGE_SIZE: usize = 48;

const ELEMENT_ORDER: [&str; 9] = ["火", "水", "风", "雷", "草", "冰", "岩", "物理", "无"];
const WEAPON_ORDER: [&str; 5] = ["单手剑", "双手剑", "长柄武器", "法器", "弓"];

/// Filter request for one encyclopedia browse query.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaFilters {
    /// Element filter value.
    pub element: Option<String>,
    /// Weapon type filter value.
    pub weapon: Option<String>,
    /// Rarity filter value.
    pub rarity: Option<String>,
    /// Kind or category filter value.
    pub kind: Option<String>,
    /// Artifact set filter value.
    pub set: Option<String>,
    /// Material purpose filter value.
    pub purpose: Option<String>,
    /// Domain open-day filter value.
    pub open_day: Option<String>,
    /// Achievement group filter value.
    pub group: Option<String>,
    /// Owned-only filter.
    pub owned: Option<bool>,
    /// Completed-only filter.
    pub completed: Option<bool>,
}

/// Request for one encyclopedia browse page.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaBrowseRequest {
    /// Tab key.
    #[prop(default)]
    pub tab: String,
    /// Active filters.
    #[prop(default)]
    pub filters: EncyclopediaFilters,
    /// Zero-based page index.
    #[prop(default)]
    pub page: usize,
    /// Optional page size.
    pub page_size: Option<usize>,
    /// Sort key.
    pub sort: Option<String>,
    /// UID for ownership projections.
    pub uid: Option<String>,
}

/// Request for a global search.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchRequest {
    /// Search query text.
    #[prop(default)]
    pub query: String,
}

/// Request for expanding one search group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchGroupRequest {
    /// Search query text.
    #[prop(default)]
    pub query: String,
    /// Tab key of the group.
    #[prop(default)]
    pub key: String,
}

/// Detail calculation and paging state passed from TSX.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaDetailState {
    /// Trial level.
    #[prop(default = 1)]
    pub level: u32,
    /// Trial ascension phase.
    #[prop(default)]
    pub phase: u32,
    /// Weapon refinement rank.
    #[prop(default = 1)]
    pub rank: u32,
    /// Talent level.
    #[prop(default = 1)]
    pub talent_level: u32,
    /// Achievement group member page.
    #[prop(default)]
    pub member_page: u32,
    /// Material character-users page.
    #[prop(default)]
    pub character_page: u32,
    /// Material weapon-users page.
    #[prop(default)]
    pub weapon_page: u32,
    /// Selected traveler element key.
    pub element: Option<String>,
}

/// Request for one encyclopedia detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaDetailRequest {
    /// Category key.
    #[prop(default)]
    pub category: String,
    /// Stable entry slug.
    #[prop(default)]
    pub slug: String,
    /// Detail calculation state.
    #[prop(default)]
    pub state: EncyclopediaDetailState,
    /// UID for ownership projections.
    pub uid: Option<String>,
}

/// One catalog tab metadata row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTabMeta {
    /// Tab key.
    pub key: String,
    /// Display label.
    pub label: String,
    /// Unit suffix.
    pub unit: String,
    /// Encyclopedia category key.
    pub category: String,
}

/// Encyclopedia pack and update status.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaStatusResponse {
    /// Whether the pack is available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Game data version.
    pub game_version: String,
    /// Pack generation timestamp.
    pub generated_at: Option<String>,
    /// Catalog tabs.
    pub tabs: Vec<EncyclopediaTabMeta>,
    /// Source key.
    pub source: Option<String>,
    /// Source display label.
    pub source_label: Option<String>,
    /// Last update check time.
    pub checked_at: Option<String>,
    /// Last fetch time.
    pub fetched_at: Option<String>,
    /// Warning text.
    pub warning: Option<String>,
    /// Whether an update is running.
    pub updating: bool,
}

/// Result of refreshing or resetting the encyclopedia pack.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaUpdateReceipt {
    /// Whether the action succeeded.
    pub ok: bool,
    /// Result message.
    pub message: String,
    /// Resulting status.
    pub status: EncyclopediaStatusResponse,
}

/// One filter choice.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaFilterOption {
    /// Option value.
    pub value: String,
    /// Option label.
    pub label: String,
}

/// One filter group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaFilterGroup {
    /// Filter field key.
    pub field: String,
    /// Group label.
    pub label: String,
    /// Group test id.
    pub test_id: String,
    /// Choices.
    pub options: Vec<EncyclopediaFilterOption>,
}

/// One encyclopedia browse card.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaCard {
    /// Category key.
    pub category: String,
    /// Category label.
    pub category_label: String,
    /// Stable slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Plain name.
    pub plain_name: String,
    /// Facts line.
    pub facts: String,
    /// Max rarity.
    pub rarity: Option<u32>,
    /// Excerpt blurb.
    pub blurb: String,
    /// Full blurb.
    pub blurb_full: String,
    /// Whether owned.
    pub owned: bool,
    /// Whether completed.
    pub completed: bool,
    /// Ownership label.
    pub owned_label: Option<String>,
}

/// One search hit.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchEntry {
    /// Category key.
    pub category: String,
    /// Category label.
    pub category_label: String,
    /// Stable slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Plain name.
    pub plain_name: String,
    /// Facts line.
    pub facts: String,
    /// Max rarity.
    pub rarity: Option<u32>,
}

/// One browse page response.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaBrowseResponse {
    /// Whether the pack is available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Tab key.
    pub tab: Option<String>,
    /// Tab label.
    pub label: Option<String>,
    /// Tab unit.
    pub unit: Option<String>,
    /// Total matches.
    pub total: Option<usize>,
    /// Current page.
    pub page: Option<usize>,
    /// Page count.
    pub page_count: Option<usize>,
    /// Page size.
    pub page_size: Option<usize>,
    /// Sort key.
    pub sort: Option<String>,
    /// Cards.
    pub cards: Option<Vec<EncyclopediaCard>>,
    /// Filter groups.
    pub filter_groups: Option<Vec<EncyclopediaFilterGroup>>,
    /// Whether filters exist.
    pub has_filters: Option<bool>,
    /// Active summary lines.
    pub summary: Option<Vec<String>>,
    /// Whether ownership scope applies.
    pub owned_scope: Option<bool>,
}

/// One search hit group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchGroup {
    /// Tab key.
    pub key: String,
    /// Tab label.
    pub label: String,
    /// Hit count.
    pub total: usize,
    /// Hit entries.
    pub entries: Vec<EncyclopediaSearchEntry>,
}

/// Global search response.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchResponse {
    /// Whether the pack is available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Query text.
    pub query: String,
    /// Total hit count.
    pub total: usize,
    /// Summary text.
    pub summary: String,
    /// Search groups.
    pub groups: Vec<EncyclopediaSearchGroup>,
}

/// Expanded search group response.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaSearchGroupResponse {
    /// Whether the pack is available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Tab key.
    pub key: Option<String>,
    /// Tab label.
    pub label: Option<String>,
    /// Hit count.
    pub total: Option<usize>,
    /// Hit entries.
    pub entries: Vec<EncyclopediaSearchEntry>,
}

/// Encyclopedia entity link target.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaLinkRef {
    /// Category key.
    pub category: String,
    /// Stable slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Trail label.
    pub trail_name: Option<String>,
    /// Link test id.
    pub test_id: Option<String>,
}

/// One material or reward chip.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaChipRef {
    /// Chip label.
    pub label: String,
    /// Chip test id.
    pub test_id: Option<String>,
    /// Link target.
    pub target: Option<EncyclopediaLinkRef>,
    /// Explicit rarity.
    pub rarity: Option<u32>,
}

/// Ownership projection for one entry.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaOwnershipProjection {
    /// Whether owned.
    pub owned: bool,
    /// Ownership label.
    pub owned_label: Option<String>,
    /// Whether completed.
    pub completed: bool,
    /// Character level.
    pub level: Option<u32>,
    /// Character constellation.
    pub constellation: Option<u32>,
    /// Owned count.
    pub count: Option<u32>,
    /// Owned quantity.
    pub quantity: Option<u32>,
    /// Completed member count.
    pub completed_count: Option<usize>,
    /// Total member count.
    pub member_count: Option<usize>,
}

/// Archive header projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaArchiveProjection {
    /// Display name.
    pub name: String,
    /// Max rarity.
    pub rarity: Option<u32>,
    /// Facts line.
    pub facts: String,
    /// Blurb text.
    pub blurb: String,
    /// Category key.
    pub category: String,
    /// Stable slug.
    pub slug: String,
    /// Ownership label.
    pub owned_label: Option<String>,
    /// Whether completed.
    pub completed: bool,
}

/// Trial stat projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaStatProjection {
    /// Whether calculation succeeded.
    pub ok: bool,
    /// Error text.
    pub error: Option<String>,
    /// HP value.
    pub hp: Option<String>,
    /// Attack value.
    pub attack: Option<String>,
    /// Defense value.
    pub defense: Option<String>,
    /// Critical rate value.
    pub crit_rate: Option<String>,
    /// Critical damage value.
    pub crit_damage: Option<String>,
    /// Specialized stat value.
    pub specialized: Option<String>,
    /// Secondary weapon stat value.
    pub secondary: Option<String>,
}

/// One ascension cost group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaAscensionGroup {
    /// Ascension phase.
    pub phase: u32,
    /// Group label.
    pub label: String,
    /// Material chips.
    pub chips: Vec<EncyclopediaChipRef>,
}

/// One staged talent cost group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTalentCostGroup {
    /// Talent level.
    pub phase: u32,
    /// Group label.
    pub label: String,
    /// Material chips.
    pub chips: Vec<EncyclopediaChipRef>,
}

/// One talent row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTalentRow {
    /// Row label.
    pub label: String,
    /// Row value.
    pub value: String,
}

/// One combat talent group.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTalentGroup {
    /// Talent name.
    pub name: String,
    /// Icon name.
    pub icon_name: String,
    /// Description text.
    pub description: String,
    /// Talent rows.
    pub rows: Vec<EncyclopediaTalentRow>,
    /// Row error.
    pub error: Option<String>,
}

/// One passive talent.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaPassiveProjection {
    /// Passive name.
    pub name: String,
    /// Icon name.
    pub icon_name: String,
    /// Description text.
    pub description: String,
}

/// One constellation.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaConstellationProjection {
    /// Constellation level.
    pub level: u32,
    /// Constellation title.
    pub title: String,
    /// Description text.
    pub description: String,
    /// Icon name.
    pub icon_name: String,
}

/// One traveler element option.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTravelerElementOption {
    /// Element key.
    pub key: String,
    /// Element label.
    pub label: String,
    /// Whether selected.
    pub selected: bool,
}

/// Talents projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaTalentsProjection {
    /// Talent level.
    pub level: u32,
    /// Whether the depot is missing.
    pub empty: bool,
    /// Combat talent groups.
    pub groups: Vec<EncyclopediaTalentGroup>,
    /// Passive talents.
    pub passives: Vec<EncyclopediaPassiveProjection>,
}

/// Character detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaCharacterProjection {
    /// Level caps.
    pub level_caps: Vec<u32>,
    /// Current level.
    pub level: u32,
    /// Current phase.
    pub phase: u32,
    /// Trial stats.
    pub stats: EncyclopediaStatProjection,
    /// Traveler element options.
    pub elements: Vec<EncyclopediaTravelerElementOption>,
    /// Selected traveler element.
    pub selected_element: Option<String>,
    /// Talents.
    pub talents: EncyclopediaTalentsProjection,
    /// Ascension cost groups.
    pub ascension: Option<Vec<EncyclopediaAscensionGroup>>,
    /// Staged talent costs.
    pub talent_costs: Vec<EncyclopediaTalentCostGroup>,
    /// Aggregated talent cost summary.
    pub talent_cost_summary: Vec<EncyclopediaChipRef>,
    /// Constellations.
    pub constellations: Vec<EncyclopediaConstellationProjection>,
}

/// Weapon refinement projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaRefinementProjection {
    /// Whether lookup succeeded.
    pub ok: bool,
    /// Error text.
    pub error: Option<String>,
    /// Refinement description.
    pub description: Option<String>,
    /// Refinement values.
    pub values: Option<Vec<String>>,
}

/// Weapon detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaWeaponProjection {
    /// Level caps.
    pub level_caps: Vec<u32>,
    /// Current level.
    pub level: u32,
    /// Current phase.
    pub phase: u32,
    /// Refinement rank.
    pub rank: u32,
    /// Trial stats.
    pub stats: EncyclopediaStatProjection,
    /// Refinement projection.
    pub refinement: EncyclopediaRefinementProjection,
    /// Ascension cost groups.
    pub ascension: Option<Vec<EncyclopediaAscensionGroup>>,
}

/// One artifact set piece.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaArtifactPieceProjection {
    /// Slot key.
    pub slot: String,
    /// Piece title.
    pub title: String,
    /// Piece description.
    pub description: String,
}

/// One artifact effect row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaArtifactEffect {
    /// Effect label.
    pub label: String,
    /// Effect text.
    pub value: String,
}

/// Artifact set detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaArtifactProjection {
    /// Set effects.
    pub effects: Vec<EncyclopediaArtifactEffect>,
    /// Set pieces.
    pub pieces: Vec<EncyclopediaArtifactPieceProjection>,
    /// Domain links.
    pub domains: Vec<EncyclopediaLinkRef>,
}

/// One paged link list.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaPagedLinks {
    /// Total links.
    pub total: usize,
    /// Current page.
    pub page: u32,
    /// Page size.
    pub page_size: usize,
    /// Page count.
    pub page_count: usize,
    /// Page entries.
    pub entries: Vec<EncyclopediaLinkRef>,
}

/// Material domain projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaMaterialDomain {
    /// Whether a domain exists.
    pub has: bool,
    /// Domain link.
    pub link: Option<EncyclopediaLinkRef>,
    /// Domain name.
    pub name: Option<String>,
    /// Open days text.
    pub days: Option<String>,
}

/// Material recipe projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaMaterialRecipe {
    /// Whether a recipe exists.
    pub has: bool,
    /// Mora line.
    pub mora_line: Option<String>,
    /// Mora chip.
    pub mora_chip: Option<EncyclopediaChipRef>,
    /// Recipe chips.
    pub chips: Option<Vec<EncyclopediaChipRef>>,
}

/// Material users projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaMaterialUsers {
    /// Whether no user exists.
    pub empty: bool,
    /// Character links.
    pub characters: EncyclopediaPagedLinks,
    /// Weapon links.
    pub weapons: EncyclopediaPagedLinks,
}

/// Material detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaMaterialProjection {
    /// Source lines.
    pub sources: Vec<String>,
    /// Domain section.
    pub domain: EncyclopediaMaterialDomain,
    /// Recipe section.
    pub recipe: EncyclopediaMaterialRecipe,
    /// Users section.
    pub users: EncyclopediaMaterialUsers,
}

/// Domain detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaDomainProjection {
    /// Open days line.
    pub open_days: Option<String>,
    /// Recommended elements line.
    pub recommended: Option<String>,
    /// Meta line.
    pub meta_line: String,
    /// Reward chips.
    pub rewards: Vec<EncyclopediaChipRef>,
    /// Monster chips.
    pub monsters: Vec<EncyclopediaChipRef>,
    /// Disorder lines.
    pub disorder: Vec<String>,
}

/// Enemy detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaEnemyProjection {
    /// Type label.
    pub type_label: String,
    /// Category line.
    pub category_line: String,
    /// Special names.
    pub special_names: Vec<String>,
    /// Investigation lines.
    pub investigation: Vec<String>,
    /// Reward chips.
    pub rewards: Vec<EncyclopediaChipRef>,
}

/// One food variant.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaFoodVariant {
    /// Variant label.
    pub label: String,
    /// Effect text.
    pub effect: String,
    /// Description text.
    pub description: String,
}

/// Food detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaFoodProjection {
    /// Effect text.
    pub effect: String,
    /// Quality variants.
    pub variants: Option<Vec<EncyclopediaFoodVariant>>,
    /// Base dish line.
    pub base_dish: Option<String>,
    /// Special character line.
    pub special_character: Option<String>,
    /// Ingredient chips.
    pub ingredients: Vec<EncyclopediaChipRef>,
}

/// One alternative craft recipe.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaCraftAlternative {
    /// Alternative title.
    pub title: String,
    /// Material chips.
    pub chips: Vec<EncyclopediaChipRef>,
}

/// Craft detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaCraftProjection {
    /// Result count line.
    pub result_count_line: String,
    /// Mora cost line.
    pub mora_line: String,
    /// Mora chip.
    pub mora_chip: Option<EncyclopediaChipRef>,
    /// Recipe chips.
    pub chips: Vec<EncyclopediaChipRef>,
    /// Alternative recipes.
    pub alternatives: Vec<EncyclopediaCraftAlternative>,
    /// Product link.
    pub product: Option<EncyclopediaLinkRef>,
}

/// Achievement detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaAchievementProjection {
    /// Achievement group link.
    pub group: Option<EncyclopediaLinkRef>,
    /// Reward line.
    pub reward_line: String,
    /// Whether hidden.
    pub hidden: bool,
    /// Stage line.
    pub stage_line: String,
}

/// Achievement group detail projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaAchievementGroupProjection {
    /// Member links.
    pub members: EncyclopediaPagedLinks,
    /// Reward line.
    pub reward_line: Option<String>,
}

/// Complete detail response.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EncyclopediaDetailResponse {
    /// Whether the pack is available.
    pub available: bool,
    /// Whether the lookup succeeded.
    pub ok: bool,
    /// Error text.
    pub error: Option<String>,
    /// Category key.
    pub category: String,
    /// Category label.
    pub category_label: String,
    /// Stable slug.
    pub slug: String,
    /// Plain name.
    pub plain_name: String,
    /// Trail text.
    pub trail_text: Option<String>,
    /// Archive header.
    pub archive: Option<EncyclopediaArchiveProjection>,
    /// Ownership projection.
    pub ownership: Option<EncyclopediaOwnershipProjection>,
    /// Character detail.
    pub character: Option<EncyclopediaCharacterProjection>,
    /// Weapon detail.
    pub weapon: Option<EncyclopediaWeaponProjection>,
    /// Artifact detail.
    pub artifact: Option<EncyclopediaArtifactProjection>,
    /// Material detail.
    pub material: Option<EncyclopediaMaterialProjection>,
    /// Domain detail.
    pub domain: Option<EncyclopediaDomainProjection>,
    /// Enemy detail.
    pub enemy: Option<EncyclopediaEnemyProjection>,
    /// Food detail.
    pub food: Option<EncyclopediaFoodProjection>,
    /// Craft detail.
    pub craft: Option<EncyclopediaCraftProjection>,
    /// Achievement detail.
    pub achievement: Option<EncyclopediaAchievementProjection>,
    /// Achievement group detail.
    pub achievement_group: Option<EncyclopediaAchievementGroupProjection>,
}
#[derive(Clone)]
struct BridgeState {
    encyclopedia: Option<Encyclopedia>,
    db: Option<LocalDb>,
}

thread_local! {
    static BRIDGE: RefCell<Option<BridgeState>> = const { RefCell::new(None) };
}

/// Shares the workbench's active encyclopedia snapshot and local database
/// with the bridge module functions. Icon loading lives in `NativeIcons`.
pub(crate) fn install(encyclopedia: Option<Encyclopedia>, db: Option<LocalDb>) {
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(BridgeState { encyclopedia, db });
    });
}

fn bridge() -> BridgeState {
    BRIDGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let (encyclopedia, db) = match genshin_go_core::local_db::AppDataDir::resolve_default()
            {
                Ok(directory) => (
                    Encyclopedia::open(&directory).ok(),
                    LocalDb::open(directory).ok(),
                ),
                Err(_) => (None, None),
            };
            *slot = Some(BridgeState { encyclopedia, db });
        }
        slot.as_ref().cloned().unwrap_or(BridgeState {
            encyclopedia: None,
            db: None,
        })
    })
}

fn active_data() -> Result<Arc<Data>, String> {
    let state = bridge();
    let encyclopedia = state
        .encyclopedia
        .ok_or_else(|| "游戏资料暂时不可用".to_owned())?;
    encyclopedia.data()
}

/// TSX-facing read-only game library bridge.
#[module]
pub struct EncyclopediaBridge;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module contract methods receive typed request structures by value from TSX"
)]
impl EncyclopediaBridge {
    /// Returns whether the encyclopedia pack is available, its game version
    /// and the nine player-facing catalog tabs.
    #[must_use]
    pub(crate) fn status() -> EncyclopediaStatusResponse {
        let state = bridge();
        match state.encyclopedia.as_ref().map(Encyclopedia::data) {
            Some(Ok(data)) => status_projection(&data, state.encyclopedia.as_ref()),
            Some(Err(error)) => EncyclopediaStatusResponse {
                error: Some(error),
                tabs: tabs_projection(),
                ..EncyclopediaStatusResponse::default()
            },
            None => EncyclopediaStatusResponse {
                error: Some("游戏资料暂时不可用".to_owned()),
                tabs: tabs_projection(),
                ..EncyclopediaStatusResponse::default()
            },
        }
    }

    /// Re-opens the local encyclopedia pack and returns the refreshed status.
    #[must_use]
    pub(crate) fn retry() -> EncyclopediaStatusResponse {
        let opened = match genshin_go_core::local_db::AppDataDir::resolve_default() {
            Ok(directory) => (
                Encyclopedia::open(&directory).ok(),
                LocalDb::open(directory).ok(),
            ),
            Err(_) => (None, None),
        };
        BRIDGE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(state) = slot.as_mut() {
                state.encyclopedia = opened.0;
                state.db = opened.1;
            } else {
                *slot = Some(BridgeState {
                    encyclopedia: opened.0,
                    db: opened.1,
                });
            }
        });
        Self::status()
    }

    /// Downloads and validates the latest game resource pack.
    pub(crate) async fn refresh() -> EncyclopediaUpdateReceipt {
        let Some(encyclopedia) = bridge().encyclopedia else {
            return EncyclopediaUpdateReceipt {
                ok: false,
                message: "游戏资料暂时不可用".to_owned(),
                status: Self::status(),
            };
        };
        let outcome = encyclopedia.refresh().await;
        let status = encyclopedia.status();
        let (ok, message) = match outcome {
            RefreshOutcome::Updated => (true, format!("已更新至版本 {}", status.game_version)),
            RefreshOutcome::Failed(_) => (
                false,
                status
                    .warning
                    .unwrap_or_else(|| "新资料包暂时不可用".to_owned()),
            ),
            RefreshOutcome::LocalOverride => (true, "当前使用自定义资料包".to_owned()),
            RefreshOutcome::Busy => (false, "正在检查更新".to_owned()),
        };
        EncyclopediaUpdateReceipt {
            ok,
            message,
            status: Self::status(),
        }
    }

    /// Resets the downloaded encyclopedia cache back to the bundled baseline.
    #[must_use]
    pub(crate) fn reset_cache() -> EncyclopediaUpdateReceipt {
        let Some(encyclopedia) = bridge().encyclopedia else {
            return EncyclopediaUpdateReceipt {
                ok: false,
                message: "游戏资料暂时不可用".to_owned(),
                status: Self::status(),
            };
        };
        match encyclopedia.reset_cache() {
            Ok(()) => EncyclopediaUpdateReceipt {
                ok: true,
                message: "资料包缓存已重置".to_owned(),
                status: Self::status(),
            },
            Err(message) => EncyclopediaUpdateReceipt {
                ok: false,
                message,
                status: Self::status(),
            },
        }
    }

    /// Returns one browse page with its active filter groups, summary and cards.
    #[must_use]
    pub(crate) fn browse(request: EncyclopediaBrowseRequest) -> EncyclopediaBrowseResponse {
        let state = bridge();
        let Ok(data) = active_data() else {
            return EncyclopediaBrowseResponse::default();
        };
        let Some(tab) = tab_from_key(&request.tab) else {
            return EncyclopediaBrowseResponse {
                available: true,
                error: Some("未知资料分类".to_owned()),
                ..EncyclopediaBrowseResponse::default()
            };
        };
        let filters = parse_filters(&request.filters);
        let sort = SortOrder::parse(request.sort.as_deref());
        let uid = request
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let ownership = load_ownership(state.db.as_ref(), uid.as_deref());
        let requested_page = request.page;
        let page_size = request
            .page_size
            .unwrap_or(PAGE_SIZE_DEFAULT)
            .clamp(1, MAX_PAGE_SIZE);
        let entries = filtered_entries(&data, tab, &filters, &ownership, sort);
        let total = entries.len();
        let page_count = total.div_ceil(page_size);
        let page = if page_count == 0 {
            0
        } else {
            requested_page.min(page_count - 1)
        };
        let start = page.saturating_mul(page_size);
        let end = (start + page_size).min(total);
        let cards = entries
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .map(|&entry| card_projection(&data, entry, &ownership))
            .collect::<Vec<_>>();
        let groups = filter_groups(&data, tab)
            .into_iter()
            .map(|group| EncyclopediaFilterGroup {
                field: group.field.key().to_owned(),
                label: group.label.to_owned(),
                test_id: group.test_id.to_owned(),
                options: group
                    .options
                    .into_iter()
                    .map(|option| EncyclopediaFilterOption {
                        value: option.value,
                        label: option.label,
                    })
                    .collect(),
            })
            .collect::<Vec<_>>();
        let summary = selected_filter_summary(&data, tab, &filters);
        let has_filters = !groups.is_empty();
        EncyclopediaBrowseResponse {
            available: true,
            error: None,
            tab: Some(tab.key().to_owned()),
            label: Some(tab.label().to_owned()),
            unit: Some(tab.unit().to_owned()),
            total: Some(total),
            page: Some(page),
            page_count: Some(page_count),
            page_size: Some(page_size),
            sort: Some(sort.key().to_owned()),
            cards: Some(cards),
            filter_groups: Some(groups),
            has_filters: Some(has_filters),
            summary: Some(summary),
            owned_scope: Some(ownership.has_uid()),
        }
    }

    /// Searches every category by player-facing Chinese text and returns
    /// grouped first-page hits.
    #[must_use]
    pub(crate) fn search(request: EncyclopediaSearchRequest) -> EncyclopediaSearchResponse {
        let Ok(data) = active_data() else {
            return EncyclopediaSearchResponse::default();
        };
        let query = request.query.trim().to_owned();
        if query.is_empty() {
            return EncyclopediaSearchResponse {
                available: true,
                ..EncyclopediaSearchResponse::default()
            };
        }
        let groups = grouped_search(&data, &query);
        let total = groups.iter().map(Vec::len).sum::<usize>();
        let summary_parts = groups
            .iter()
            .enumerate()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(index, entries)| format!("{} {}", Tab::ALL[index].label(), entries.len()))
            .collect::<Vec<_>>()
            .join(" · ");
        let summary = format!("跨类别命中 {total} 条（{summary_parts}）");
        let groups_json = groups
            .iter()
            .enumerate()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(index, entries)| {
                let tab = Tab::ALL[index];
                EncyclopediaSearchGroup {
                    key: tab.key().to_owned(),
                    label: tab.label().to_owned(),
                    total: entries.len(),
                    entries: entries
                        .iter()
                        .take(SEARCH_PAGE_SIZE)
                        .map(|&entry| search_entry_projection(&data, entry))
                        .collect::<Vec<_>>(),
                }
            })
            .collect::<Vec<_>>();
        EncyclopediaSearchResponse {
            available: true,
            error: None,
            query,
            total,
            summary,
            groups: groups_json,
        }
    }

    /// Returns every hit of one search group after the user expands it.
    #[must_use]
    pub(crate) fn search_group(
        request: EncyclopediaSearchGroupRequest,
    ) -> EncyclopediaSearchGroupResponse {
        let Ok(data) = active_data() else {
            return EncyclopediaSearchGroupResponse::default();
        };
        let query = request.query.trim();
        let Some(tab) = tab_from_key(&request.key) else {
            return EncyclopediaSearchGroupResponse {
                available: true,
                error: Some("未知搜索分组".to_owned()),
                entries: Vec::new(),
                ..EncyclopediaSearchGroupResponse::default()
            };
        };
        let groups = grouped_search(&data, query);
        let entries = &groups[tab.index()];
        EncyclopediaSearchGroupResponse {
            available: true,
            error: None,
            key: Some(tab.key().to_owned()),
            label: Some(tab.label().to_owned()),
            total: Some(entries.len()),
            entries: entries
                .iter()
                .map(|&entry| search_entry_projection(&data, entry))
                .collect::<Vec<_>>(),
        }
    }

    /// Builds one detail projection for the requested category, stable slug
    /// and calculation/paging state.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one dispatch keeps every category's detail projection visible together"
    )]
    pub(crate) fn detail(request: EncyclopediaDetailRequest) -> EncyclopediaDetailResponse {
        let Ok(data) = active_data() else {
            return EncyclopediaDetailResponse::default();
        };
        let category_key = request.category.as_str();
        let slug = request.slug.as_str();
        let Some(category) = category_from_key(category_key) else {
            return detail_error(None, category_key, "未知资料分类");
        };
        let Some(entry) = data.by_slug(category, slug) else {
            return detail_error(Some(category), slug, "未找到对应资料");
        };
        let request_state = &request.state;
        let level = u8::try_from(request_state.level).unwrap_or(1);
        let phase = u8::try_from(request_state.phase).unwrap_or(0);
        let rank = u8::try_from(request_state.rank).unwrap_or(1);
        let talent_level = u8::try_from(request_state.talent_level).unwrap_or(1);
        let member_page = request_state.member_page;
        let character_page = request_state.character_page;
        let weapon_page = request_state.weapon_page;
        let traveler_element = request_state.element.clone();
        let uid = request
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let ownership = load_ownership(bridge().db.as_ref(), uid.as_deref());
        let archive = archive_projection(&data, entry, &ownership);
        let mut response = EncyclopediaDetailResponse {
            available: true,
            ok: true,
            error: None,
            category: entry.category().key().to_owned(),
            category_label: entry.category().label().to_owned(),
            slug: data.slug(entry).clone(),
            plain_name: data.name(entry).to_owned(),
            trail_text: Some(format!("{} {}", entry.category().label(), data.name(entry))),
            archive: Some(archive),
            ownership: Some(ownership_projection(&data, entry, &ownership)),
            ..EncyclopediaDetailResponse::default()
        };
        match entry.category() {
            Category::Characters => {
                let Some(character) = data.character(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该角色");
                };
                response.character = Some(character_detail(
                    &data,
                    character,
                    DetailState {
                        level,
                        phase,
                        rank,
                        talent_level,
                        member_page,
                        character_page,
                        weapon_page,
                    },
                    traveler_element.as_deref(),
                ));
            }
            Category::Weapons => {
                let Some(weapon) = data.weapon(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该武器");
                };
                response.weapon = Some(weapon_detail(
                    &data,
                    weapon,
                    DetailState {
                        level,
                        phase,
                        rank,
                        talent_level,
                        member_page,
                        character_page,
                        weapon_page,
                    },
                ));
            }
            Category::ArtifactSets => {
                let Some(item) = data.artifact_set(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该圣遗物套装",
                    );
                };
                response.artifact = Some(artifact_detail(&data, entry, item));
            }
            Category::Materials => {
                let Some(item) = data.material(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该材料");
                };
                response.material = Some(material_detail(
                    &data,
                    entry,
                    item,
                    character_page,
                    weapon_page,
                ));
            }
            Category::Domains => {
                let Some(item) = data.domain(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该秘境");
                };
                response.domain = Some(domain_detail(&data, item));
            }
            Category::Enemies => {
                let Some(item) = data.enemy(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该敌人");
                };
                response.enemy = Some(enemy_detail(&data, item));
            }
            Category::Achievements => {
                let Some(item) = data.achievement(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该成就");
                };
                response.achievement = Some(achievement_detail(&data, item));
            }
            Category::AchievementGroups => {
                let Some(item) = data.achievement_group(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该成就合辑",
                    );
                };
                response.achievement_group =
                    Some(achievement_group_detail(&data, entry, item, member_page));
            }
            Category::Foods => {
                let Some(item) = data.food(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该食物");
                };
                response.food = Some(food_detail(&data, item));
            }
            Category::Crafts => {
                let Some(item) = data.craft(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该合成配方",
                    );
                };
                response.craft = Some(craft_detail(&data, item));
            }
        }
        response
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DetailState {
    level: u8,
    phase: u8,
    rank: u8,
    talent_level: u8,
    member_page: u32,
    character_page: u32,
    weapon_page: u32,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Tab {
    Characters,
    Weapons,
    Artifacts,
    Materials,
    Domains,
    Enemies,
    Foods,
    Crafts,
    Achievements,
}

impl Tab {
    const ALL: [Self; 9] = [
        Self::Characters,
        Self::Weapons,
        Self::Artifacts,
        Self::Materials,
        Self::Domains,
        Self::Enemies,
        Self::Foods,
        Self::Crafts,
        Self::Achievements,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    const fn meta(self) -> TabMeta {
        TAB_META[self as usize]
    }

    const fn key(self) -> &'static str {
        self.meta().key
    }

    const fn label(self) -> &'static str {
        self.meta().label
    }

    const fn unit(self) -> &'static str {
        self.meta().unit
    }

    const fn category(self) -> Category {
        self.meta().category
    }
}

#[derive(Clone, Copy)]
struct TabMeta {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    category: Category,
}

const TAB_META: [TabMeta; 9] = [
    TabMeta {
        key: "characters",
        label: "角色",
        unit: "名角色",
        category: Category::Characters,
    },
    TabMeta {
        key: "weapons",
        label: "武器",
        unit: "把武器",
        category: Category::Weapons,
    },
    TabMeta {
        key: "artifacts",
        label: "圣遗物",
        unit: "套圣遗物",
        category: Category::ArtifactSets,
    },
    TabMeta {
        key: "materials",
        label: "材料",
        unit: "种材料",
        category: Category::Materials,
    },
    TabMeta {
        key: "domains",
        label: "秘境",
        unit: "处秘境",
        category: Category::Domains,
    },
    TabMeta {
        key: "enemies",
        label: "敌人",
        unit: "种敌人",
        category: Category::Enemies,
    },
    TabMeta {
        key: "foods",
        label: "食物",
        unit: "道食物",
        category: Category::Foods,
    },
    TabMeta {
        key: "crafts",
        label: "合成",
        unit: "份合成",
        category: Category::Crafts,
    },
    TabMeta {
        key: "achievements",
        label: "成就",
        unit: "项成就",
        category: Category::Achievements,
    },
];

fn source_key(source: Source) -> &'static str {
    match source {
        Source::Downloaded => "downloaded",
        Source::Cache => "cache",
        Source::Bundled => "bundled",
        Source::Local => "local",
    }
}

fn format_unix(seconds: Option<u64>) -> Option<String> {
    let seconds = i64::try_from(seconds?).ok()?;
    let time = chrono::DateTime::from_timestamp(seconds, 0)?;
    Some(time.format("%Y-%m-%d %H:%M").to_string())
}

fn status_projection(
    data: &Data,
    encyclopedia: Option<&Encyclopedia>,
) -> EncyclopediaStatusResponse {
    let status = encyclopedia.map(Encyclopedia::status);
    let source = status
        .as_ref()
        .map_or(Source::Bundled, |status| status.source);
    EncyclopediaStatusResponse {
        available: true,
        error: None,
        game_version: data.game_version().to_owned(),
        generated_at: Some(data.generated_at().to_owned()),
        tabs: tabs_projection(),
        source: Some(source_key(source).to_owned()),
        source_label: Some(source.label().to_owned()),
        checked_at: status
            .as_ref()
            .and_then(|status| format_unix(status.checked_at)),
        fetched_at: status
            .as_ref()
            .and_then(|status| format_unix(status.fetched_at)),
        warning: status.as_ref().and_then(|status| status.warning.clone()),
        updating: status.as_ref().is_some_and(|status| status.updating),
    }
}

fn tabs_projection() -> Vec<EncyclopediaTabMeta> {
    Tab::ALL
        .into_iter()
        .map(|tab| EncyclopediaTabMeta {
            key: tab.key().to_owned(),
            label: tab.label().to_owned(),
            unit: tab.unit().to_owned(),
            category: tab.category().key().to_owned(),
        })
        .collect()
}
fn tab_from_key(key: &str) -> Option<Tab> {
    match key {
        "characters" => Some(Tab::Characters),
        "weapons" => Some(Tab::Weapons),
        "artifacts" => Some(Tab::Artifacts),
        "materials" => Some(Tab::Materials),
        "domains" => Some(Tab::Domains),
        "enemies" => Some(Tab::Enemies),
        "foods" => Some(Tab::Foods),
        "crafts" => Some(Tab::Crafts),
        "achievements" => Some(Tab::Achievements),
        _ => None,
    }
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

const fn tab_for_category(category: Category) -> Tab {
    match category {
        Category::Characters => Tab::Characters,
        Category::Weapons => Tab::Weapons,
        Category::ArtifactSets => Tab::Artifacts,
        Category::Materials => Tab::Materials,
        Category::Domains => Tab::Domains,
        Category::Enemies => Tab::Enemies,
        Category::Foods => Tab::Foods,
        Category::Crafts => Tab::Crafts,
        Category::Achievements | Category::AchievementGroups => Tab::Achievements,
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct OwnedCharacter {
    level: u8,
    constellation: u8,
}

#[derive(Clone, Debug, Default)]
struct Ownership {
    uid: Option<String>,
    characters: HashMap<String, OwnedCharacter>,
    weapons: HashMap<String, u32>,
    artifact_sets: HashMap<String, u32>,
    materials: BTreeMap<String, u32>,
    completed: HashSet<u32>,
}

impl Ownership {
    fn has_uid(&self) -> bool {
        self.uid.is_some()
    }

    fn is_owned(&self, data: &Data, entry: EntryRef) -> bool {
        match entry.category() {
            Category::Characters => data
                .character(entry)
                .is_some_and(|character| self.characters.contains_key(character.key.as_str())),
            Category::Weapons => data.weapon(entry).is_some_and(|weapon| {
                self.weapons
                    .get(weapon.key.as_str())
                    .is_some_and(|count| *count > 0)
            }),
            Category::ArtifactSets => data.artifact_set(entry).is_some_and(|set| {
                self.artifact_sets
                    .get(set.key.as_str())
                    .is_some_and(|count| *count > 0)
            }),
            Category::Materials => data.material(entry).is_some_and(|material| {
                self.materials
                    .get(material.key.as_str())
                    .is_some_and(|quantity| *quantity > 0)
            }),
            _ => false,
        }
    }

    fn is_completed(&self, data: &Data, entry: EntryRef) -> bool {
        match entry.category() {
            Category::Achievements => data
                .achievement(entry)
                .is_some_and(|achievement| self.completed.contains(&achievement.id.get())),
            Category::AchievementGroups => {
                let members = data.achievement_group_members(entry);
                !members.is_empty()
                    && members.iter().all(|&member| {
                        data.achievement(member).is_some_and(|achievement| {
                            self.completed.contains(&achievement.id.get())
                        })
                    })
            }
            _ => false,
        }
    }

    fn owned_label(&self, data: &Data, entry: EntryRef) -> Option<String> {
        match entry.category() {
            Category::Characters => {
                let character = data.character(entry)?;
                let owned = self.characters.get(character.key.as_str())?;
                Some(format!("Lv.{} · {}命", owned.level, owned.constellation))
            }
            Category::Weapons => {
                let weapon = data.weapon(entry)?;
                let count = self.weapons.get(weapon.key.as_str()).copied().unwrap_or(0);
                (count > 0).then(|| format!("持有 ×{count}"))
            }
            Category::ArtifactSets => {
                let set = data.artifact_set(entry)?;
                let count = self
                    .artifact_sets
                    .get(set.key.as_str())
                    .copied()
                    .unwrap_or(0);
                (count > 0).then(|| format!("持有 ×{count}"))
            }
            Category::Materials => {
                let material = data.material(entry)?;
                let quantity = self
                    .materials
                    .get(material.key.as_str())
                    .copied()
                    .unwrap_or(0);
                (quantity > 0).then(|| format!("持有 ×{quantity}"))
            }
            Category::Achievements => self.is_completed(data, entry).then(|| "已完成".to_owned()),
            Category::AchievementGroups => {
                let members = data.achievement_group_members(entry);
                let done = members
                    .iter()
                    .filter(|&&member| {
                        data.achievement(member).is_some_and(|achievement| {
                            self.completed.contains(&achievement.id.get())
                        })
                    })
                    .count();
                (done > 0 && done == members.len()).then(|| "已完成".to_owned())
            }
            _ => None,
        }
    }
}

fn load_ownership(db: Option<&LocalDb>, uid: Option<&str>) -> Ownership {
    let Some(uid) = uid else {
        return Ownership::default();
    };
    let mut ownership = Ownership {
        uid: Some(uid.to_owned()),
        ..Ownership::default()
    };
    let Some(db) = db else {
        return ownership;
    };
    if let Ok(Some(roster)) = genshin_go_core::roster::load(db, uid) {
        for character in roster.characters {
            ownership.characters.insert(
                character.key,
                OwnedCharacter {
                    level: character.level,
                    constellation: character.constellation,
                },
            );
        }
    }
    if let Ok(headers) = genshin_go_core::inventory::store::list(db, uid)
        && let Some(header) = headers.first()
        && let Ok(inventory) = genshin_go_core::inventory::store::read(db, uid, header.id)
    {
        for weapon in inventory.weapons {
            *ownership.weapons.entry(weapon.key).or_default() += 1;
        }
        for artifact in inventory.artifacts {
            *ownership.artifact_sets.entry(artifact.set_key).or_default() += 1;
        }
        ownership.materials = inventory.materials;
    }
    if let Ok(records) = genshin_go_core::achievements::store::records(db, uid) {
        for record in records {
            if record.completed() {
                ownership.completed.insert(record.id());
            }
        }
    }
    ownership
}

fn ownership_projection(
    data: &Data,
    entry: EntryRef,
    ownership: &Ownership,
) -> EncyclopediaOwnershipProjection {
    let owned = ownership.is_owned(data, entry);
    let completed = ownership.is_completed(data, entry);
    let label = ownership.owned_label(data, entry);
    let mut projection = EncyclopediaOwnershipProjection {
        owned,
        owned_label: label,
        completed,
        ..EncyclopediaOwnershipProjection::default()
    };
    match entry.category() {
        Category::Characters => {
            if let Some(character) = data.character(entry)
                && let Some(record) = ownership.characters.get(character.key.as_str())
            {
                projection.level = Some(u32::from(record.level));
                projection.constellation = Some(u32::from(record.constellation));
            }
        }
        Category::Weapons => {
            if let Some(weapon) = data.weapon(entry)
                && let Some(count) = ownership.weapons.get(weapon.key.as_str())
            {
                projection.count = Some(*count);
            }
        }
        Category::ArtifactSets => {
            if let Some(set) = data.artifact_set(entry)
                && let Some(count) = ownership.artifact_sets.get(set.key.as_str())
            {
                projection.count = Some(*count);
            }
        }
        Category::Materials => {
            if let Some(material) = data.material(entry)
                && let Some(quantity) = ownership.materials.get(material.key.as_str())
            {
                projection.quantity = Some(*quantity);
            }
        }
        Category::AchievementGroups => {
            let members = data.achievement_group_members(entry);
            let done = members
                .iter()
                .filter(|&&member| {
                    data.achievement(member).is_some_and(|achievement| {
                        ownership.completed.contains(&achievement.id.get())
                    })
                })
                .count();
            projection.completed_count = Some(done);
            projection.member_count = Some(members.len());
        }
        _ => {}
    }
    projection
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SortOrder {
    Rarity,
    Owned,
    Name,
}

impl SortOrder {
    fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("owned") => Self::Owned,
            Some("name") => Self::Name,
            _ => Self::Rarity,
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Rarity => "rarity",
            Self::Owned => "owned",
            Self::Name => "name",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
enum Field {
    Element,
    Weapon,
    Rarity,
    Kind,
    Set,
    Purpose,
    OpenDay,
    Group,
}

impl Field {
    const ALL: [Self; 8] = [
        Self::Element,
        Self::Weapon,
        Self::Rarity,
        Self::Kind,
        Self::Set,
        Self::Purpose,
        Self::OpenDay,
        Self::Group,
    ];

    const fn key(self) -> &'static str {
        match self {
            Self::Element => "element",
            Self::Weapon => "weapon",
            Self::Rarity => "rarity",
            Self::Kind => "kind",
            Self::Set => "set",
            Self::Purpose => "purpose",
            Self::OpenDay => "openDay",
            Self::Group => "group",
        }
    }
}

#[derive(Clone, Default)]
struct Filters {
    values: [Option<String>; 8],
    owned_only: bool,
    completed_only: bool,
}

impl Filters {
    fn get(&self, field: Field) -> Option<&str> {
        self.values[field as usize].as_deref()
    }

    fn set(&mut self, field: Field, value: Option<String>) {
        self.values[field as usize] = value;
    }

    fn is_active(&self) -> bool {
        self.values.iter().any(Option::is_some) || self.owned_only || self.completed_only
    }
}

struct FilterOption {
    value: String,
    label: String,
}

struct FilterGroup {
    field: Field,
    label: &'static str,
    test_id: &'static str,
    options: Vec<FilterOption>,
}

fn parse_filters(input: &EncyclopediaFilters) -> Filters {
    let mut filters = Filters::default();
    for field in Field::ALL {
        let value = match field {
            Field::Element => input.element.as_ref(),
            Field::Weapon => input.weapon.as_ref(),
            Field::Rarity => input.rarity.as_ref(),
            Field::Kind => input.kind.as_ref(),
            Field::Set => input.set.as_ref(),
            Field::Purpose => input.purpose.as_ref(),
            Field::OpenDay => input.open_day.as_ref(),
            Field::Group => input.group.as_ref(),
        }
        .filter(|value| !value.is_empty())
        .cloned();
        filters.set(field, value);
    }
    filters.owned_only = input.owned == Some(true);
    filters.completed_only = input.completed == Some(true);
    filters
}

fn detail_error(category: Option<Category>, slug: &str, error: &str) -> EncyclopediaDetailResponse {
    EncyclopediaDetailResponse {
        available: true,
        ok: false,
        category: category.map_or("", Category::key).to_owned(),
        category_label: category.map_or("资料", Category::label).to_owned(),
        slug: slug.to_owned(),
        plain_name: String::new(),
        error: Some(error.to_owned()),
        ..EncyclopediaDetailResponse::default()
    }
}

fn card_projection(data: &Data, entry: EntryRef, ownership: &Ownership) -> EncyclopediaCard {
    let full = player_blurb(&blurb(data, entry));
    let excerpt = excerpt(&full, 52);
    let owned = ownership.is_owned(data, entry);
    let completed = ownership.is_completed(data, entry);
    EncyclopediaCard {
        category: entry.category().key().to_owned(),
        category_label: entry.category().label().to_owned(),
        slug: data.slug(entry).clone(),
        name: display_name(data, entry),
        plain_name: data.name(entry).to_owned(),
        facts: entry_facts(data, entry),
        rarity: max_rarity(data, entry).map(u32::from),
        blurb: excerpt,
        blurb_full: full,
        owned,
        completed,
        owned_label: ownership.owned_label(data, entry),
    }
}

fn search_entry_projection(data: &Data, entry: EntryRef) -> EncyclopediaSearchEntry {
    EncyclopediaSearchEntry {
        category: entry.category().key().to_owned(),
        category_label: entry.category().label().to_owned(),
        slug: data.slug(entry).clone(),
        name: display_name(data, entry),
        plain_name: data.name(entry).to_owned(),
        facts: entry_facts(data, entry),
        rarity: max_rarity(data, entry).map(u32::from),
    }
}

fn archive_projection(
    data: &Data,
    entry: EntryRef,
    ownership: &Ownership,
) -> EncyclopediaArchiveProjection {
    EncyclopediaArchiveProjection {
        name: display_name(data, entry),
        rarity: max_rarity(data, entry).map(u32::from),
        facts: entry_facts(data, entry),
        blurb: player_blurb(&blurb(data, entry)),
        category: entry.category().key().to_owned(),
        slug: data.slug(entry).clone(),
        owned_label: ownership.owned_label(data, entry),
        completed: ownership.is_completed(data, entry),
    }
}
fn max_rarity(data: &Data, entry: EntryRef) -> Option<u8> {
    if entry.category() == Category::Crafts {
        return data
            .craft(entry)
            .and_then(|craft| data.craft_product(craft))
            .and_then(|product| max_rarity(data, product));
    }
    entry_rarities(data, entry).into_iter().max()
}

fn filtered_entries(
    data: &Data,
    tab: Tab,
    filters: &Filters,
    ownership: &Ownership,
    sort: SortOrder,
) -> Vec<EntryRef> {
    let mut entries = data
        .entries(tab.category())
        .iter()
        .copied()
        .filter(|&entry| entry_matches(data, entry, tab, filters, ownership))
        .collect::<Vec<_>>();
    sort_entries(data, &mut entries, sort, ownership);
    entries
}

fn sort_entries(data: &Data, entries: &mut [EntryRef], sort: SortOrder, ownership: &Ownership) {
    entries.sort_by(|&a, &b| {
        let rarity = |entry: EntryRef| max_rarity(data, entry).unwrap_or(0);
        let owned = |entry: EntryRef| {
            ownership.is_owned(data, entry) || ownership.is_completed(data, entry)
        };
        let primary = match sort {
            SortOrder::Rarity => rarity(b).cmp(&rarity(a)),
            SortOrder::Owned => owned(b)
                .cmp(&owned(a))
                .then_with(|| rarity(b).cmp(&rarity(a))),
            SortOrder::Name => data.name(a).cmp(data.name(b)),
        };
        primary
            .then_with(|| data.name(a).cmp(data.name(b)))
            .then_with(|| data.slug(a).cmp(&data.slug(b)))
    });
}

fn entry_matches(
    data: &Data,
    entry: EntryRef,
    tab: Tab,
    filters: &Filters,
    ownership: &Ownership,
) -> bool {
    let rarity = || rarity_matches(data, entry, filters.get(Field::Rarity));
    let owned_ok = || !filters.owned_only || ownership.is_owned(data, entry);
    let completed_ok = || !filters.completed_only || ownership.is_completed(data, entry);
    match tab {
        Tab::Characters => data.character(entry).is_some_and(|character| {
            element_matches(character, filters.get(Field::Element))
                && weapon_matches(character.weapon_type, filters.get(Field::Weapon))
                && rarity()
                && owned_ok()
        }),
        Tab::Weapons => data.weapon(entry).is_some_and(|weapon| {
            weapon_matches(weapon.weapon_type, filters.get(Field::Weapon)) && rarity() && owned_ok()
        }),
        Tab::Artifacts => data.artifact_set(entry).is_some_and(|_| {
            rarity() && owned_ok() && artifact_set_matches(data, entry, filters.get(Field::Set))
        }),
        Tab::Materials => data.material(entry).is_some_and(|material| {
            rarity() && owned_ok() && purpose_matches(material, filters.get(Field::Purpose))
        }),
        Tab::Domains => data.domain(entry).is_some_and(|domain| {
            text_matches(
                Some(domain_type_label(domain.domain_type)),
                filters.get(Field::Kind),
            ) && open_day_matches(domain, filters.get(Field::OpenDay))
        }),
        Tab::Enemies => data.enemy(entry).is_some_and(|enemy| {
            text_matches(Some(enemy.category.as_str()), filters.get(Field::Kind))
        }),
        Tab::Foods => data.food(entry).is_some_and(|food| {
            rarity() && text_matches(Some(food.filter_text.as_str()), filters.get(Field::Kind))
        }),
        Tab::Crafts => data.craft(entry).is_some_and(|craft| {
            text_matches(Some(craft.filter.as_str()), filters.get(Field::Kind))
        }),
        Tab::Achievements => data.achievement(entry).is_some_and(|achievement| {
            group_matches(achievement.group.get(), filters.get(Field::Group)) && completed_ok()
        }),
    }
}

fn artifact_set_matches(data: &Data, entry: EntryRef, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| {
        data.slug(entry) == wanted
            || data
                .artifact_set(entry)
                .is_some_and(|set| set.key.as_str() == wanted)
    })
}

fn open_day_matches(domain: &super::entities::Domain, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| {
        if wanted == "全天" {
            domain.days_of_week.is_empty()
        } else {
            domain.days_of_week.join("/") == wanted
        }
    })
}

fn group_matches(group_id: u32, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| group_id.to_string() == wanted)
}

fn purpose_matches(material: &super::entities::Material, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| material_purpose_group(material) == wanted)
}

const MATERIAL_PURPOSE_GROUPS: [&str; 9] = [
    "角色培养",
    "武器与圣遗物",
    "天赋素材",
    "食材与料理",
    "区域特产",
    "锻造与摆设",
    "消耗品与药剂",
    "任务与贵重",
    "其他素材",
];

fn material_purpose_group(material: &super::entities::Material) -> &'static str {
    let text = material.category_text.trim();
    if text.is_empty() {
        return "其他素材";
    }
    if text.contains("区域特产") || matches!(text, "雪山材料" | "海灯节材料") {
        return "区域特产";
    }
    if text == "角色天赋素材" {
        return "天赋素材";
    }
    if matches!(text, "食材" | "食物" | "食谱" | "鱼" | "鱼饵") {
        return "食材与料理";
    }
    if matches!(
        text,
        "角色突破素材"
            | "角色培养素材"
            | "角色与武器培养素材"
            | "命之座激活"
            | "角色解锁"
            | "角色成长"
            | "角色经验素材"
            | "角色装扮"
            | "好感成长"
    ) {
        return "角色培养";
    }
    if matches!(
        text,
        "武器突破素材"
            | "武器强化素材"
            | "圣遗物突破素材"
            | "圣遗物强化素材"
            | "圣物匣"
            | "精炼材料"
            | "碎果裂片"
            | "碎果细屑"
            | "碎果残块"
    ) {
        return "武器与圣遗物";
    }
    if matches!(
        text,
        "锻造图纸"
            | "锻造用矿石"
            | "摆设图纸"
            | "摆设套装图纸"
            | "枪械配件蓝图"
            | "鱼饵图纸"
            | "合成图纸"
            | "合成产物"
            | "摆设制作材料"
            | "鱼竿"
    ) {
        return "锻造与摆设";
    }
    if matches!(
        text,
        "药剂" | "消耗品" | "冒险道具" | "小道具" | "烟花" | "头像框" | "头像" | "角色成长"
    ) {
        return "消耗品与药剂";
    }
    if matches!(
        text,
        "任务道具"
            | "任务物品"
            | "宝箱"
            | "稀有货币"
            | "通用货币"
            | "祈愿道具"
            | "限定祈愿道具"
            | "纪行经验"
            | "礼包"
            | "高级兑换券"
            | "普通兑换券"
            | "七国徽印"
            | "徽印"
            | "探索资源"
            | "获取燃素"
            | "奇域经验"
            | "功能开启凭证"
            | "系统开放"
            | "传说任务解锁道具"
            | "挑战结算道具"
            | "龙血BUFF"
            | "测试包"
            | "未知武器"
            | "臻冰造物外观"
    ) {
        return "任务与贵重";
    }
    "其他素材"
}

fn element_matches(character: &Character, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| {
        character
            .element
            .map(element_label)
            .is_some_and(|label| label == wanted)
    })
}

fn weapon_matches(weapon_type: super::entities::WeaponType, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| weapon_type_label(weapon_type) == wanted)
}

fn text_matches(actual: Option<&str>, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| actual == Some(wanted))
}

fn rarity_matches(data: &Data, entry: EntryRef, wanted: Option<&str>) -> bool {
    let wanted = wanted.and_then(|value| value.parse::<u8>().ok());
    wanted.is_none_or(|wanted| entry_rarities(data, entry).contains(&wanted))
}

fn grouped_search(data: &Data, query: &str) -> [Vec<EntryRef>; 9] {
    let mut groups: [Vec<EntryRef>; 9] = std::array::from_fn(|_| Vec::new());
    for entry in data.search(query) {
        groups[tab_for_category(entry.category()).index()].push(entry);
    }
    groups
}

fn selected_filter_summary(data: &Data, tab: Tab, selected: &Filters) -> Vec<String> {
    let mut summary = filter_groups(data, tab)
        .into_iter()
        .filter_map(|group| {
            let value = selected.get(group.field)?;
            let label = group
                .options
                .iter()
                .find(|option| option.value == value)
                .map_or(value, |option| option.label.as_str());
            Some(format!("{} · {}", group.label, label))
        })
        .collect::<Vec<_>>();
    if selected.owned_only && tab_has_owned_filter(tab) {
        summary.push("仅看已拥有".to_owned());
    }
    if selected.completed_only && tab == Tab::Achievements {
        summary.push("仅看已完成".to_owned());
    }
    summary
}

const fn tab_has_owned_filter(tab: Tab) -> bool {
    matches!(
        tab,
        Tab::Characters | Tab::Weapons | Tab::Artifacts | Tab::Materials
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive filter table keeps every category's filter groups visible together"
)]
fn filter_groups(data: &Data, tab: Tab) -> Vec<FilterGroup> {
    match tab {
        Tab::Characters => vec![
            text_group(
                Field::Element,
                "元素",
                "encyclopedia-filter-element",
                ordered(
                    data.catalog()
                        .characters
                        .iter()
                        .filter_map(|character| character.element.map(element_label))
                        .map(str::to_owned)
                        .collect(),
                    &ELEMENT_ORDER,
                ),
            ),
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    data.catalog()
                        .characters
                        .iter()
                        .map(|character| weapon_type_label(character.weapon_type).to_owned())
                        .collect(),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Weapons => vec![
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    data.catalog()
                        .weapons
                        .iter()
                        .map(|weapon| weapon_type_label(weapon.weapon_type).to_owned())
                        .collect(),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Artifacts => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            FilterGroup {
                field: Field::Set,
                label: "套装",
                test_id: "encyclopedia-filter-set",
                options: {
                    let mut sets = data
                        .catalog()
                        .artifact_sets
                        .iter()
                        .enumerate()
                        .map(|(index, set)| {
                            let entry = EntryRef {
                                category: Category::ArtifactSets,
                                index,
                            };
                            FilterOption {
                                value: data.slug(entry),
                                label: set.name.clone(),
                            }
                        })
                        .collect::<Vec<_>>();
                    sets.sort_by(|left, right| left.label.cmp(&right.label));
                    sets
                },
            },
        ],
        Tab::Materials => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            FilterGroup {
                field: Field::Purpose,
                label: "用途",
                test_id: "encyclopedia-filter-purpose",
                options: MATERIAL_PURPOSE_GROUPS
                    .iter()
                    .filter(|group| {
                        data.catalog()
                            .materials
                            .iter()
                            .any(|material| material_purpose_group(material) == **group)
                    })
                    .map(|group| FilterOption {
                        value: (*group).to_owned(),
                        label: (*group).to_owned(),
                    })
                    .collect(),
            },
        ],
        Tab::Domains => vec![
            text_group(
                Field::Kind,
                "类型",
                "encyclopedia-filter-kind",
                ["圣遗物秘境", "天赋秘境", "武器突破秘境"]
                    .into_iter()
                    .map(str::to_owned),
            ),
            FilterGroup {
                field: Field::OpenDay,
                label: "开放日",
                test_id: "encyclopedia-filter-open-day",
                options: ["周一/周四/周日", "周二/周五/周日", "周三/周六/周日", "全天"]
                    .into_iter()
                    .map(|value| FilterOption {
                        value: value.to_owned(),
                        label: value.to_owned(),
                    })
                    .collect(),
            },
        ],
        Tab::Enemies => vec![text_group(
            Field::Kind,
            "分类",
            "encyclopedia-filter-kind",
            data.catalog()
                .enemies
                .iter()
                .map(|enemy| enemy.category.clone())
                .collect::<Vec<_>>(),
        )],
        Tab::Foods => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            text_group(
                Field::Kind,
                "类型",
                "encyclopedia-filter-kind",
                data.catalog()
                    .foods
                    .iter()
                    .map(|food| food.filter_text.clone())
                    .collect::<Vec<_>>(),
            ),
        ],
        Tab::Crafts => vec![text_group(
            Field::Kind,
            "合成类型",
            "encyclopedia-filter-kind",
            data.catalog()
                .crafts
                .iter()
                .map(|craft| craft.filter.trim().to_owned())
                .filter(|filter| !filter.is_empty())
                .collect::<Vec<_>>(),
        )],
        Tab::Achievements => vec![FilterGroup {
            field: Field::Group,
            label: "合辑",
            test_id: "encyclopedia-filter-group",
            options: {
                let mut groups = data
                    .catalog()
                    .achievement_groups
                    .iter()
                    .map(|group| FilterOption {
                        value: group.id.get().to_string(),
                        label: group.name.clone(),
                    })
                    .collect::<Vec<_>>();
                groups.sort_by(|left, right| left.label.cmp(&right.label));
                groups
            },
        }],
    }
}

fn text_group(
    field: Field,
    label: &'static str,
    test_id: &'static str,
    values: impl IntoIterator<Item = String>,
) -> FilterGroup {
    let mut seen = BTreeSet::new();
    let mut options = Vec::new();
    for value in values {
        if value.trim().is_empty() || !seen.insert(value.clone()) {
            continue;
        }
        options.push(FilterOption {
            label: value.clone(),
            value,
        });
    }
    FilterGroup {
        field,
        label,
        test_id,
        options,
    }
}

fn rarity_group(data: &Data, category: Category, test_id: &'static str) -> FilterGroup {
    FilterGroup {
        field: Field::Rarity,
        label: "星级",
        test_id,
        options: unique_rarities(data, category)
            .into_iter()
            .map(|rarity| FilterOption {
                value: rarity.to_string(),
                label: format!("{rarity} 星"),
            })
            .collect(),
    }
}

fn ordered(values: BTreeSet<String>, order: &[&str]) -> Vec<String> {
    let mut values = values;
    let mut result = Vec::new();
    for value in order {
        if values.remove(*value) {
            result.push((*value).to_owned());
        }
    }
    result.extend(values);
    result
}

fn unique_rarities(data: &Data, category: Category) -> Vec<u8> {
    let mut rarities = BTreeSet::new();
    for entry in data.entries(category) {
        rarities.extend(entry_rarities(data, *entry));
    }
    rarities.into_iter().rev().collect()
}

fn entry_rarities(data: &Data, entry: EntryRef) -> Vec<u8> {
    match entry.category() {
        Category::ArtifactSets => data
            .artifact_set(entry)
            .map_or_default(|set| set.rarities.iter().map(|rarity| rarity.value()).collect()),
        _ => data
            .rarity(entry)
            .map_or_default(|rarity| vec![rarity.value()]),
    }
}

fn display_name(data: &Data, entry: EntryRef) -> String {
    let name = data.name(entry);
    let title = data
        .character(entry)
        .map_or_default(|character| character.title.trim());
    if title.is_empty() || title == name {
        name.to_owned()
    } else {
        format!("{name} · {title}")
    }
}

fn entry_facts(data: &Data, entry: EntryRef) -> String {
    let mut parts = Vec::new();
    match entry.category() {
        Category::Characters => {
            if let Some(character) = data.character(entry) {
                push_rarity(&mut parts, &[character.rarity.value()]);
                if let Some(element) = character.element {
                    parts.push(element_label(element).to_owned());
                }
                parts.push(weapon_type_label(character.weapon_type).to_owned());
                push_readable(&mut parts, character.region.as_str());
            }
        }
        Category::Weapons => {
            if let Some(weapon) = data.weapon(entry) {
                push_rarity(&mut parts, &[weapon.rarity.value()]);
                parts.push(weapon_type_label(weapon.weapon_type).to_owned());
                if let Some(stat) = weapon.secondary_stat {
                    let value = weapon.secondary_stat_text.as_deref().unwrap_or_default();
                    if readable(value) {
                        parts.push(format!("{} {value}", stat_label(stat)));
                    } else {
                        parts.push(stat_label(stat).to_owned());
                    }
                }
            }
        }
        Category::ArtifactSets => {
            if let Some(set) = data.artifact_set(entry) {
                push_rarity(
                    &mut parts,
                    &set.rarities
                        .iter()
                        .map(|rarity| rarity.value())
                        .collect::<Vec<_>>(),
                );
            }
            parts.push("圣遗物套装".into());
        }
        Category::Materials => {
            if let Some(material) = data.material(entry) {
                push_rarity(&mut parts, &[material.rarity.value()]);
                push_readable(&mut parts, material.category_text.as_str());
            }
        }
        Category::Domains => {
            if let Some(domain) = data.domain(entry) {
                push_readable(&mut parts, domain.region.as_str());
                parts.push(domain_type_label(domain.domain_type).to_owned());
                parts.push(format!("推荐等级 {}", domain.recommended_level));
            }
        }
        Category::Enemies => {
            if let Some(enemy) = data.enemy(entry) {
                push_readable(&mut parts, enemy.category.as_str());
                parts.push(enemy_type_label(enemy.enemy_type).to_owned());
            }
        }
        Category::Foods => {
            if let Some(food) = data.food(entry) {
                push_rarity(&mut parts, &[food.rarity.value()]);
                push_readable(&mut parts, food.filter_text.as_str());
            }
        }
        Category::Crafts => {
            if let Some(craft) = data.craft(entry) {
                push_readable(&mut parts, craft.filter.as_str());
                parts.push(format!("消耗 {} 摩拉", craft.mora_cost));
            }
        }
        Category::Achievements => {
            if let Some(achievement) = data.achievement(entry) {
                if let Some(group) = data.by_internal_id(
                    Category::AchievementGroups,
                    i64::from(achievement.group.get()),
                ) {
                    parts.push(data.name(group).to_owned());
                }
                parts.push(format!("{} 原石", achievement.reward));
                if achievement.hidden {
                    parts.push("隐藏成就".into());
                }
                push_readable(&mut parts, achievement.version.as_str());
            }
        }
        Category::AchievementGroups => {
            if let Some(group) = data.achievement_group(entry) {
                parts.push("成就合辑".into());
                if let Some(reward) = &group.reward {
                    parts.push(format!("奖励 {}", reward.name));
                }
            }
        }
    }
    parts.join(" · ")
}

fn push_readable(parts: &mut Vec<String>, value: &str) {
    if readable(value) {
        parts.push(value.to_owned());
    }
}

fn readable(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !matches!(
            value.to_ascii_lowercase().as_str(),
            "nan" | "inf" | "-inf" | "infinity" | "-infinity" | "null"
        )
}

fn push_rarity(parts: &mut Vec<String>, rarities: &[u8]) {
    if rarities.is_empty() {
        return;
    }
    let values = rarities
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(" / ");
    parts.push(format!("{values} 星"));
}

fn blurb(data: &Data, entry: EntryRef) -> String {
    match entry.category() {
        Category::Characters => data
            .character(entry)
            .map_or_default(|character| character.description.clone()),
        Category::Weapons => data.weapon(entry).map_or_else(String::new, |weapon| {
            weapon.refinements.first().map_or_else(
                || weapon.description.clone(),
                |passive| passive.description.clone(),
            )
        }),
        Category::ArtifactSets => data.artifact_set(entry).map_or_else(String::new, |set| {
            set.two_piece_effect
                .clone()
                .or_else(|| set.four_piece_effect.clone())
                .unwrap_or_default()
        }),
        Category::Materials => data
            .material(entry)
            .map_or_default(|material| material.description.clone()),
        Category::Domains => data
            .domain(entry)
            .map_or_default(|domain| domain.description.clone()),
        Category::Enemies => data
            .enemy(entry)
            .map_or_default(|enemy| enemy.description.clone()),
        Category::Achievements => data
            .achievement(entry)
            .map_or_default(|achievement| achievement.description.clone()),
        Category::AchievementGroups => data
            .achievement_group(entry)
            .and_then(|group| group.reward.as_ref().map(|reward| reward.name.clone()))
            .unwrap_or_default(),
        Category::Foods => data.food(entry).map_or_else(String::new, |food| {
            if food.effect.trim().is_empty() {
                food.description.clone()
            } else {
                food.effect.clone()
            }
        }),
        Category::Crafts => data.craft(entry).map_or_default(recipe_text),
    }
}

fn recipe_text(craft: &Craft) -> String {
    let names = craft
        .recipe
        .iter()
        .map(|item| format!("{} ×{}", item.item.name, item.quantity))
        .collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("配方：{}", names.join("、"))
    }
}

fn player_blurb(text: &str) -> String {
    if text.contains('{') || text.contains('}') || text.contains("NaN") || text.contains("null") {
        return String::new();
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        output.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        rest = &rest[start + end + 1..];
    }
    output.push_str(rest);
    output.replace("\\n", " ")
}

fn excerpt(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = flat.chars().take(limit).collect::<String>();
    if flat.chars().count() > limit {
        result.push('…');
    }
    result
}

fn link_json(
    data: &Data,
    entry: EntryRef,
    label: Option<String>,
    test_id: impl Into<String>,
) -> EncyclopediaLinkRef {
    EncyclopediaLinkRef {
        category: entry.category().key().to_owned(),
        slug: data.slug(entry).clone(),
        name: label.unwrap_or_else(|| data.name(entry).to_owned()),
        trail_name: Some(data.name(entry).to_owned()),
        test_id: Some(test_id.into()),
    }
}

fn plain_chip_json(label: impl Into<String>) -> EncyclopediaChipRef {
    EncyclopediaChipRef {
        label: label.into(),
        test_id: None,
        target: None,
        rarity: None,
    }
}

fn link_chip_json(
    data: &Data,
    entry: EntryRef,
    label: impl Into<String>,
    test_id: impl Into<String>,
) -> EncyclopediaChipRef {
    EncyclopediaChipRef {
        label: label.into(),
        test_id: Some(test_id.into()),
        target: Some(EncyclopediaLinkRef {
            category: entry.category().key().to_owned(),
            slug: data.slug(entry).clone(),
            name: data.name(entry).to_owned(),
            trail_name: None,
            test_id: None,
        }),
        rarity: max_rarity(data, entry).map(u32::from),
    }
}

fn item_chip_json(
    data: &Data,
    item: &super::entities::ItemRef,
    quantity: Option<u32>,
    explicit_rarity: Option<u8>,
    prefix: &str,
) -> EncyclopediaChipRef {
    let name = if item.name.trim().is_empty() {
        "未知物品".to_owned()
    } else {
        item.name.clone()
    };
    let label = quantity.map_or_else(|| name.clone(), |quantity| format!("{name} ×{quantity}"));
    let mut chip =
        if let Some(target) = data.find_linked(Some(i64::from(item.id.get())), &item.name) {
            link_chip_json(
                data,
                target,
                label,
                format!("{prefix}-{}", data.slug(target)),
            )
        } else {
            plain_chip_json(label)
        };
    if let Some(rarity) = explicit_rarity {
        chip.rarity = Some(u32::from(rarity));
    }
    chip
}

fn named_item_chip_json(
    data: &Data,
    id: u32,
    name: &str,
    quantity: Option<u32>,
    prefix: &str,
) -> EncyclopediaChipRef {
    let item = super::entities::ItemRef::new(super::keys::InternalId::new(id), name.to_owned());
    item_chip_json(data, &item, quantity, None, prefix)
}

fn stack_chips_json(
    data: &Data,
    stacks: &[super::entities::ItemStack],
    prefix: &str,
) -> Vec<EncyclopediaChipRef> {
    stacks
        .iter()
        .map(|stack| item_chip_json(data, &stack.item, Some(stack.quantity), None, prefix))
        .collect()
}

fn cost_groups_json(
    data: &Data,
    groups: &[super::entities::AscensionCost],
    prefix: &str,
) -> Option<Vec<EncyclopediaAscensionGroup>> {
    if groups.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for step in groups {
        if step.materials.is_empty() {
            continue;
        }
        let chips = step
            .materials
            .iter()
            .map(|cost| {
                let target = data.by_good_key(cost.material.as_str());
                let name = target.map_or_else(
                    || "未知材料".to_owned(),
                    |entry| data.name(entry).to_owned(),
                );
                let label = format!("{name} ×{}", cost.quantity);
                if let Some(target) = target {
                    link_chip_json(
                        data,
                        target,
                        label,
                        format!("{prefix}{}-{}", step.phase, data.slug(target)),
                    )
                } else {
                    plain_chip_json(label)
                }
            })
            .collect::<Vec<_>>();
        out.push(EncyclopediaAscensionGroup {
            phase: u32::from(step.phase),
            label: format!("{} 阶突破", step.phase),
            chips,
        });
    }
    Some(out)
}

fn talent_cost_groups_json(data: &Data, costs: &[TalentCost]) -> Vec<EncyclopediaTalentCostGroup> {
    costs
        .iter()
        .filter(|cost| !cost.materials.is_empty())
        .map(|cost| {
            let chips = cost
                .materials
                .iter()
                .map(|material| {
                    let target = data.by_good_key(material.material.as_str());
                    let name = target.map_or_else(
                        || "未知材料".to_owned(),
                        |entry| data.name(entry).to_owned(),
                    );
                    let label = format!("{name} ×{}", material.quantity);
                    if let Some(target) = target {
                        link_chip_json(
                            data,
                            target,
                            label,
                            format!(
                                "encyclopedia-material-link-talent{}-{}",
                                cost.level,
                                data.slug(target)
                            ),
                        )
                    } else {
                        plain_chip_json(label)
                    }
                })
                .collect::<Vec<_>>();
            EncyclopediaTalentCostGroup {
                phase: u32::from(cost.level),
                label: format!("{} 级", cost.level),
                chips,
            }
        })
        .collect()
}

fn talent_cost_summary_json(data: &Data, costs: &[TalentCost]) -> Vec<EncyclopediaChipRef> {
    struct Totals {
        name: String,
        target: Option<EntryRef>,
        quantity: u32,
    }
    let mut totals: BTreeMap<String, Totals> = BTreeMap::new();
    for cost in costs {
        for material in &cost.materials {
            let target = data.by_good_key(material.material.as_str());
            let name = target.map_or_else(
                || "未知材料".to_owned(),
                |entry| data.name(entry).to_owned(),
            );
            let key = target.map_or_else(
                || format!("missing:{}", material.material.as_str()),
                |entry| format!("entry:{}", data.slug(entry)),
            );
            let entry = totals.entry(key).or_insert(Totals {
                name,
                target,
                quantity: 0,
            });
            entry.quantity = entry.quantity.saturating_add(material.quantity);
        }
    }
    totals
        .into_values()
        .map(|total| {
            let label = format!("{} ×{}", total.name, total.quantity);
            if let Some(target) = total.target {
                link_chip_json(
                    data,
                    target,
                    label,
                    format!(
                        "encyclopedia-material-link-talent-total-{}",
                        data.slug(target)
                    ),
                )
            } else {
                plain_chip_json(label)
            }
        })
        .collect()
}

fn text_section_values(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| readable(value) && !value.contains('{') && !value.contains("占位"))
        .map(str::to_owned)
        .collect()
}

#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "one projection builder keeps the character trial, talents, costs and constellations together"
)]
fn character_detail(
    data: &Data,
    character: &Character,
    state: DetailState,
    traveler_element: Option<&str>,
) -> EncyclopediaCharacterProjection {
    let caps = data
        .character_level_caps(character)
        .into_iter()
        .map(u32::from)
        .collect::<Vec<_>>();
    let stats = if let Some(growth) = data.growth() {
        match calc::character_stats(
            character,
            growth,
            calc::CharacterTrial::new(state.level, state.phase),
        ) {
            Ok(stats) => {
                let specialized = stats.specialized.map_or_else(
                    || "—".to_owned(),
                    |specialized| {
                        format!(
                            "{} {}",
                            stat_label(specialized.stat),
                            value_text(specialized.value, is_percentage(specialized.stat))
                        )
                    },
                );
                EncyclopediaStatProjection {
                    ok: true,
                    hp: Some(format!("{:.1}", stats.hp)),
                    attack: Some(format!("{:.1}", stats.attack)),
                    defense: Some(format!("{:.1}", stats.defense)),
                    crit_rate: Some(value_text(stats.crit_rate, true)),
                    crit_damage: Some(value_text(stats.crit_damage, true)),
                    specialized: Some(specialized),
                    ..EncyclopediaStatProjection::default()
                }
            }
            Err(error) => EncyclopediaStatProjection {
                ok: false,
                error: Some(error.to_string()),
                ..EncyclopediaStatProjection::default()
            },
        }
    } else {
        EncyclopediaStatProjection {
            ok: false,
            error: Some("游戏资料包缺少成长表".to_owned()),
            ..EncyclopediaStatProjection::default()
        }
    };
    let mut elements = Vec::new();
    let mut selected_element = None;
    let depot = match &character.skill_depots {
        CharacterDepots::Single(single) => Some(single.as_ref()),
        CharacterDepots::Traveler(traveler) => {
            let requested = traveler_element.unwrap_or_default();
            let chosen = traveler
                .skill_depots
                .iter()
                .find(|depot| depot.element.as_key() == requested)
                .unwrap_or(&traveler.skill_depots[0]);
            selected_element = Some(chosen.element.as_key().to_owned());
            elements = traveler
                .skill_depots
                .iter()
                .map(|depot| EncyclopediaTravelerElementOption {
                    key: depot.element.as_key().to_owned(),
                    label: element_label(depot.element).to_owned(),
                    selected: depot.element == chosen.element,
                })
                .collect::<Vec<_>>();
            Some(&chosen.skills)
        }
    };
    let Some(depot) = depot else {
        return EncyclopediaCharacterProjection {
            level_caps: caps,
            level: u32::from(state.level),
            phase: u32::from(state.phase),
            stats,
            elements,
            selected_element,
            talents: EncyclopediaTalentsProjection {
                level: u32::from(state.talent_level),
                empty: true,
                groups: Vec::new(),
                passives: Vec::new(),
            },
            ascension: cost_groups_json(
                data,
                &character.ascension_costs,
                "encyclopedia-material-link-ascend",
            ),
            talent_costs: Vec::new(),
            talent_cost_summary: Vec::new(),
            constellations: Vec::new(),
        };
    };
    let groups = calc::CombatTalent::ALL
        .iter()
        .map(|talent| {
            let skill = talent.skill(depot);
            let (rows, error) = match data.talent_rows(depot, *talent, state.talent_level) {
                Ok(rows) => (
                    rows.iter()
                        .map(|row| EncyclopediaTalentRow {
                            label: row.label.clone(),
                            value: row.value.clone(),
                        })
                        .collect::<Vec<_>>(),
                    None,
                ),
                Err(error) => (Vec::new(), Some(error)),
            };
            EncyclopediaTalentGroup {
                name: skill.name.clone(),
                icon_name: skill.icon_name.clone(),
                description: player_blurb(&skill.description),
                rows,
                error,
            }
        })
        .collect::<Vec<_>>();
    let passives = depot
        .passives
        .iter()
        .map(|passive| EncyclopediaPassiveProjection {
            name: passive.name.clone(),
            icon_name: passive.icon_name.clone(),
            description: player_blurb(&passive.description),
        })
        .collect::<Vec<_>>();
    let constellations = depot
        .constellations
        .iter()
        .map(|constellation| EncyclopediaConstellationProjection {
            level: u32::from(constellation.level),
            title: format!("{} 命 · {}", constellation.level, constellation.name),
            description: player_blurb(&constellation.description),
            icon_name: constellation.icon_name.clone(),
        })
        .collect::<Vec<_>>();
    EncyclopediaCharacterProjection {
        level_caps: caps,
        level: u32::from(state.level),
        phase: u32::from(state.phase),
        stats,
        elements,
        selected_element,
        talents: EncyclopediaTalentsProjection {
            level: u32::from(state.talent_level),
            empty: false,
            groups,
            passives,
        },
        ascension: cost_groups_json(
            data,
            &character.ascension_costs,
            "encyclopedia-material-link-ascend",
        ),
        talent_costs: talent_cost_groups_json(data, &depot.talent_costs),
        talent_cost_summary: talent_cost_summary_json(data, &depot.talent_costs),
        constellations,
    }
}

#[expect(
    clippy::similar_names,
    reason = "detail state and computed trial stats intentionally use concise names"
)]
fn weapon_detail(
    data: &Data,
    weapon: &super::entities::Weapon,
    state: DetailState,
) -> EncyclopediaWeaponProjection {
    let caps = data
        .weapon_level_caps(weapon)
        .into_iter()
        .map(u32::from)
        .collect::<Vec<_>>();
    let stats = if let Some(growth) = data.growth() {
        match calc::weapon_stats(
            weapon,
            growth,
            calc::WeaponTrial::new(state.level, state.phase, state.rank),
        ) {
            Ok(stats) => {
                let secondary = stats.secondary.map_or_else(
                    || "—".to_owned(),
                    |secondary| {
                        format!(
                            "{} {}",
                            stat_label(secondary.stat),
                            value_text(secondary.value, is_percentage(secondary.stat))
                        )
                    },
                );
                EncyclopediaStatProjection {
                    ok: true,
                    attack: Some(format!("{:.1}", stats.attack)),
                    secondary: Some(secondary),
                    ..EncyclopediaStatProjection::default()
                }
            }
            Err(error) => EncyclopediaStatProjection {
                ok: false,
                error: Some(error.to_string()),
                ..EncyclopediaStatProjection::default()
            },
        }
    } else {
        EncyclopediaStatProjection {
            ok: false,
            error: Some("游戏资料包缺少成长表".to_owned()),
            ..EncyclopediaStatProjection::default()
        }
    };
    let refinement = match data.weapon_refinement(weapon, state.rank) {
        Ok(passive) => EncyclopediaRefinementProjection {
            ok: true,
            error: None,
            description: Some(player_blurb(&passive.description)),
            values: Some(passive.values.clone()),
        },
        Err(error) => EncyclopediaRefinementProjection {
            ok: false,
            error: Some(error),
            description: None,
            values: None,
        },
    };
    EncyclopediaWeaponProjection {
        level_caps: caps,
        level: u32::from(state.level),
        phase: u32::from(state.phase),
        rank: u32::from(state.rank),
        stats,
        refinement,
        ascension: cost_groups_json(
            data,
            &weapon.ascension_costs,
            "encyclopedia-material-link-ascend",
        ),
    }
}

fn artifact_detail(
    data: &Data,
    entry: EntryRef,
    item: &super::entities::ArtifactSet,
) -> EncyclopediaArtifactProjection {
    let mut effects = Vec::new();
    for (label, value) in [
        ("1 件套", item.one_piece_effect.as_deref()),
        ("2 件套", item.two_piece_effect.as_deref()),
        ("4 件套", item.four_piece_effect.as_deref()),
    ] {
        if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
            effects.push(EncyclopediaArtifactEffect {
                label: label.to_owned(),
                value: value.to_owned(),
            });
        }
    }
    let pieces = [
        ("flower", SlotKey::Flower.label(), &item.pieces.flower),
        ("plume", SlotKey::Plume.label(), &item.pieces.plume),
        ("sands", SlotKey::Sands.label(), &item.pieces.sands),
        ("goblet", SlotKey::Goblet.label(), &item.pieces.goblet),
        ("circlet", SlotKey::Circlet.label(), &item.pieces.circlet),
    ]
    .into_iter()
    .filter(|(_, _, piece)| !piece.name.trim().is_empty())
    .map(|(slot, label, piece)| EncyclopediaArtifactPieceProjection {
        slot: slot.to_owned(),
        title: format!("{label} · {}", piece.name),
        description: player_blurb(&piece.description),
    })
    .collect::<Vec<_>>();
    let mut domains = data.artifact_domains(entry);
    domains.dedup();
    let domains = domains
        .into_iter()
        .map(|target| {
            link_json(
                data,
                target,
                None,
                format!("encyclopedia-link-domains-{}", data.slug(target)),
            )
        })
        .collect::<Vec<_>>();
    EncyclopediaArtifactProjection {
        effects,
        pieces,
        domains,
    }
}

fn paged_links_json(
    data: &Data,
    entries: &[EntryRef],
    prefix: &str,
    page: u32,
) -> EncyclopediaPagedLinks {
    let total = entries.len();
    let page_count = total.div_ceil(LINK_PAGE_SIZE);
    let current = if page_count == 0 {
        0
    } else {
        usize::try_from(page).unwrap_or(0).min(page_count - 1)
    };
    let start = current.saturating_mul(LINK_PAGE_SIZE);
    let end = (start + LINK_PAGE_SIZE).min(total);
    let links = entries
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .map(|&target| {
            link_json(
                data,
                target,
                None,
                format!("encyclopedia-link-{prefix}-{}", data.slug(target)),
            )
        })
        .collect::<Vec<_>>();
    EncyclopediaPagedLinks {
        total,
        page: u32::try_from(current).unwrap_or(0),
        page_size: LINK_PAGE_SIZE,
        page_count,
        entries: links,
    }
}

fn material_detail(
    data: &Data,
    entry: EntryRef,
    item: &super::entities::Material,
    character_page: u32,
    weapon_page: u32,
) -> EncyclopediaMaterialProjection {
    let sources = text_section_values(&item.sources);
    let domain = match &item.drop_domain {
        Some(domain) => {
            let target = data
                .by_internal_id(Category::Domains, i64::from(domain.id.get()))
                .or_else(|| data.find_name(Category::Domains, &domain.name));
            let days = if item.days_of_week.is_empty() {
                None
            } else {
                Some(format!("开放日：{}", item.days_of_week.join(" · ")))
            };
            match target {
                Some(target) => EncyclopediaMaterialDomain {
                    has: true,
                    link: Some(link_json(
                        data,
                        target,
                        None,
                        format!("encyclopedia-link-domains-{}", data.slug(target)),
                    )),
                    name: Some(target_name(data, target)),
                    days,
                },
                None => EncyclopediaMaterialDomain {
                    has: true,
                    link: None,
                    name: Some(domain.name.clone()),
                    days,
                },
            }
        }
        None => EncyclopediaMaterialDomain::default(),
    };
    let recipe = data
        .catalog()
        .crafts
        .iter()
        .position(|craft| craft.name == item.name)
        .and_then(|index| {
            data.craft(EntryRef {
                category: Category::Crafts,
                index,
            })
        })
        .map_or_else(EncyclopediaMaterialRecipe::default, |craft| {
            EncyclopediaMaterialRecipe {
                has: true,
                mora_line: Some(format!("消耗 {} 摩拉", craft.mora_cost)),
                mora_chip: Some(named_item_chip_json(
                    data,
                    202,
                    "摩拉",
                    Some(craft.mora_cost),
                    "encyclopedia-craft-mora",
                )),
                chips: Some(stack_chips_json(
                    data,
                    &craft.recipe,
                    "encyclopedia-craft-recipe",
                )),
            }
        });
    let users = data.material_users(entry);
    EncyclopediaMaterialProjection {
        sources,
        domain,
        recipe,
        users: EncyclopediaMaterialUsers {
            empty: users.characters.is_empty() && users.weapons.is_empty(),
            characters: paged_links_json(data, &users.characters, "characters", character_page),
            weapons: paged_links_json(data, &users.weapons, "weapons", weapon_page),
        },
    }
}

fn target_name(data: &Data, entry: EntryRef) -> String {
    data.name(entry).to_owned()
}

fn domain_detail(data: &Data, item: &super::entities::Domain) -> EncyclopediaDomainProjection {
    let open_days = if item.days_of_week.is_empty() {
        None
    } else {
        Some(format!("开放日：{}", item.days_of_week.join(" · ")))
    };
    let recommended = if item.recommended_elements.is_empty() {
        None
    } else {
        let elements = item
            .recommended_elements
            .iter()
            .map(|element| element_label(*element))
            .collect::<Vec<_>>()
            .join(" · ");
        Some(format!("推荐元素：{elements}"))
    };
    let meta_line = format!(
        "{} · 推荐等级 {} · 解锁等级 {} · 入口 {}",
        domain_type_label(item.domain_type),
        item.recommended_level,
        item.unlock_rank,
        item.entrance
    );
    let rewards = item
        .rewards
        .iter()
        .map(|reward| {
            item_chip_json(
                data,
                &reward.item,
                None,
                reward.rarity.map(super::entities::Rarity::value),
                "encyclopedia-detail-drops",
            )
        })
        .collect::<Vec<_>>();
    let monsters = item
        .monsters
        .iter()
        .map(|monster| {
            if let Some(target) = data.find_name(Category::Enemies, &monster.name) {
                link_chip_json(
                    data,
                    target,
                    monster.name.clone(),
                    format!("encyclopedia-link-enemies-{}", data.slug(target)),
                )
            } else {
                plain_chip_json(monster.name.clone())
            }
        })
        .collect::<Vec<_>>();
    EncyclopediaDomainProjection {
        open_days,
        recommended,
        meta_line,
        rewards,
        monsters,
        disorder: text_section_values(&item.disorder),
    }
}

fn enemy_detail(data: &Data, item: &super::entities::Enemy) -> EncyclopediaEnemyProjection {
    let special_names = text_section_values(&item.special_names);
    let investigation = text_section_values(std::slice::from_ref(&item.investigation));
    let rewards = item
        .rewards
        .iter()
        .map(|reward| {
            item_chip_json(
                data,
                &reward.item,
                None,
                reward.rarity.map(super::entities::Rarity::value),
                "encyclopedia-detail-drops",
            )
        })
        .collect::<Vec<_>>();
    EncyclopediaEnemyProjection {
        type_label: enemy_type_label(item.enemy_type).to_owned(),
        category_line: format!("分类：{}", item.category),
        special_names,
        investigation,
        rewards,
    }
}

fn food_detail(data: &Data, item: &super::entities::Food) -> EncyclopediaFoodProjection {
    let variants = item.variants.as_ref().map(|variants| {
        [
            ("奇怪的品质", &variants.suspicious),
            ("普通的品质", &variants.normal),
            ("美味的品质", &variants.delicious),
        ]
        .into_iter()
        .map(|(label, variant)| EncyclopediaFoodVariant {
            label: label.to_owned(),
            effect: variant.effect.clone(),
            description: player_blurb(&variant.description),
        })
        .collect::<Vec<_>>()
    });
    let base_dish = item
        .base_dish
        .as_ref()
        .map(|base| format!("基础料理：{}", base.name));
    let special_character = item
        .character
        .as_ref()
        .map(|character| format!("特色料理：{}", character.name));
    EncyclopediaFoodProjection {
        effect: item.effect.clone(),
        variants,
        base_dish,
        special_character,
        ingredients: stack_chips_json(data, &item.ingredients, "encyclopedia-food-ingredient"),
    }
}

fn craft_detail(data: &Data, item: &Craft) -> EncyclopediaCraftProjection {
    let alternatives = item
        .alternative_recipes
        .iter()
        .enumerate()
        .map(|(index, alternative)| EncyclopediaCraftAlternative {
            title: format!("替代配方 {}", index + 1),
            chips: stack_chips_json(
                data,
                alternative,
                &format!("encyclopedia-craft-alternative-{index}"),
            ),
        })
        .collect::<Vec<_>>();
    let product = data.craft_product(item).map(|target| {
        link_json(
            data,
            target,
            None,
            format!(
                "encyclopedia-link-{}-{}",
                target.category().key(),
                data.slug(target)
            ),
        )
    });
    EncyclopediaCraftProjection {
        result_count_line: format!("产出数量：{}", item.result_count),
        mora_line: format!("消耗 {} 摩拉", item.mora_cost),
        mora_chip: Some(named_item_chip_json(
            data,
            202,
            "摩拉",
            Some(item.mora_cost),
            "encyclopedia-craft-mora",
        )),
        chips: stack_chips_json(data, &item.recipe, "encyclopedia-craft-recipe"),
        alternatives,
        product,
    }
}

fn achievement_detail(
    data: &Data,
    item: &super::entities::Achievement,
) -> EncyclopediaAchievementProjection {
    let group = data
        .by_internal_id(Category::AchievementGroups, i64::from(item.group.get()))
        .map(|group| {
            link_json(
                data,
                group,
                None,
                format!("encyclopedia-link-achievement-groups-{}", data.slug(group)),
            )
        });
    EncyclopediaAchievementProjection {
        group,
        reward_line: format!("完成奖励：{} 原石", item.reward),
        hidden: item.hidden,
        stage_line: format!(
            "阶段 {} · 目标 {} · {} 版本",
            item.stage.number, item.stage.target, item.version
        ),
    }
}

fn achievement_group_detail(
    data: &Data,
    entry: EntryRef,
    item: &super::entities::AchievementGroup,
    member_page: u32,
) -> EncyclopediaAchievementGroupProjection {
    let members = data.achievement_group_members(entry);
    let members = paged_links_json(data, &members, "achievements", member_page);
    let reward = item
        .reward
        .as_ref()
        .map(|reward| format!("合辑奖励：{}", reward.name));
    EncyclopediaAchievementGroupProjection {
        members,
        reward_line: reward,
    }
}

fn value_text(value: f64, percent: bool) -> String {
    if percent {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.1}")
    }
}

const fn is_percentage(stat: StatKey) -> bool {
    !matches!(
        stat,
        StatKey::Hp | StatKey::Atk | StatKey::Def | StatKey::ElementalMastery
    )
}

const fn element_label(element: super::entities::Element) -> &'static str {
    match element {
        super::entities::Element::Pyro => "火",
        super::entities::Element::Hydro => "水",
        super::entities::Element::Anemo => "风",
        super::entities::Element::Electro => "雷",
        super::entities::Element::Dendro => "草",
        super::entities::Element::Cryo => "冰",
        super::entities::Element::Geo => "岩",
    }
}

const fn weapon_type_label(weapon_type: super::entities::WeaponType) -> &'static str {
    match weapon_type {
        super::entities::WeaponType::Sword => "单手剑",
        super::entities::WeaponType::Claymore => "双手剑",
        super::entities::WeaponType::Polearm => "长柄武器",
        super::entities::WeaponType::Bow => "弓",
        super::entities::WeaponType::Catalyst => "法器",
    }
}

const fn domain_type_label(domain_type: super::entities::DomainType) -> &'static str {
    match domain_type {
        super::entities::DomainType::Artifact => "圣遗物秘境",
        super::entities::DomainType::CharacterTalent => "天赋秘境",
        super::entities::DomainType::WeaponAscension => "武器突破秘境",
    }
}

const fn enemy_type_label(enemy_type: super::entities::EnemyType) -> &'static str {
    match enemy_type {
        super::entities::EnemyType::Common => "普通",
        super::entities::EnemyType::Elite => "精英",
        super::entities::EnemyType::Boss => "首领",
    }
}

const fn stat_label(stat: StatKey) -> &'static str {
    stat.summary_label()
}

#[expect(
    dead_code,
    reason = "keeps the bridge filter surface symmetrical with the legacy view"
)]
fn filters_are_active(filters: &Filters) -> bool {
    filters.is_active()
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "bridge unit tests fail fast with explicit context"
)]
mod tests {
    use super::*;
    use crate::encyclopedia::{bundled_bytes, entities::MaterialCost};
    use serde_json::Value;

    fn to_value<T: nsh_core::element::JsValue>(value: &T) -> Value {
        nsh_core::element::to_json(value).expect("typed json")
    }

    fn data() -> Arc<Data> {
        let bytes = bundled_bytes().expect("bundled encyclopedia pack");
        Arc::new(Data::parse(&bytes).expect("parse bundled encyclopedia pack"))
    }

    fn entry(data: &Data, category: Category, slug: &str) -> EntryRef {
        data.by_slug(category, slug)
            .unwrap_or_else(|| panic!("missing {category:?}/{slug}"))
    }

    #[test]
    fn pagination_default_stays_in_wide_sweep_range() {
        assert!((18..=24).contains(&PAGE_SIZE_DEFAULT));
    }

    #[test]
    fn browse_sorting_replaces_slug_order_with_rarity_owned_and_name() {
        let data = data();
        let mut ownership = Ownership {
            uid: Some("123456789".to_owned()),
            ..Ownership::default()
        };
        ownership.characters.insert(
            "HuTao".to_owned(),
            OwnedCharacter {
                level: 90,
                constellation: 2,
            },
        );
        let filters = Filters::default();

        let by_rarity = filtered_entries(
            &data,
            Tab::Characters,
            &filters,
            &ownership,
            SortOrder::Rarity,
        );
        assert_ne!(by_rarity.len(), 0);
        assert_eq!(max_rarity(&data, by_rarity[0]), Some(5));
        for pair in by_rarity.windows(2) {
            let left = max_rarity(&data, pair[0]).unwrap_or(0);
            let right = max_rarity(&data, pair[1]).unwrap_or(0);
            assert!(left >= right, "rarity sort must be descending");
        }

        let by_name = filtered_entries(
            &data,
            Tab::Characters,
            &filters,
            &ownership,
            SortOrder::Name,
        );
        for pair in by_name.windows(2) {
            assert!(
                data.name(pair[0]) <= data.name(pair[1]),
                "name sort must be ascending"
            );
        }

        let by_owned = filtered_entries(
            &data,
            Tab::Characters,
            &filters,
            &ownership,
            SortOrder::Owned,
        );
        let hutao = entry(&data, Category::Characters, "hutao");
        assert_eq!(by_owned[0], hutao, "owned character must lead");
        let card = to_value(&card_projection(&data, hutao, &ownership));
        assert_eq!(card["owned"], true);
        assert_eq!(card["ownedLabel"], "Lv.90 · 2命");
    }

    #[test]
    fn filters_cover_elements_sets_purpose_groups_and_category_specific_groups() {
        let data = data();
        let ownership = Ownership::default();
        let mut filters = Filters::default();
        filters.set(Field::Element, Some("火".to_owned()));
        let fire = filtered_entries(
            &data,
            Tab::Characters,
            &filters,
            &ownership,
            SortOrder::Rarity,
        );
        assert_ne!(fire.len(), 0);
        for &entry in &fire {
            assert_eq!(
                element_label(
                    data.character(entry)
                        .expect("character")
                        .element
                        .expect("element")
                ),
                "火"
            );
        }

        let element_field = Field::Element.key();
        for tab in [Tab::Weapons, Tab::Artifacts] {
            let groups = filter_groups(&data, tab);
            assert!(
                groups
                    .iter()
                    .all(|group| group.field.key() != element_field),
                "{tab:?} must not expose an element filter"
            );
        }
        let artifact_groups = filter_groups(&data, Tab::Artifacts);
        let set_group = artifact_groups
            .iter()
            .find(|group| group.field == Field::Set)
            .expect("artifact set filter");
        assert!(set_group.options.len() >= 60, "all artifact sets offered");
        assert!(
            artifact_groups
                .iter()
                .all(|group| !group.options.is_empty())
        );

        let material_groups = filter_groups(&data, Tab::Materials);
        let purpose = material_groups
            .iter()
            .find(|group| group.field == Field::Purpose)
            .expect("material purpose filter");
        assert!(
            (8..=10).contains(&purpose.options.len()),
            "material purpose groups: {}",
            purpose.options.len()
        );
        filters = Filters::default();
        filters.set(Field::Purpose, Some("角色培养".to_owned()));
        let focused = filtered_entries(
            &data,
            Tab::Materials,
            &filters,
            &ownership,
            SortOrder::Rarity,
        );
        assert_ne!(focused.len(), 0);
        for &entry in &focused {
            assert_eq!(
                material_purpose_group(data.material(entry).expect("material")),
                "角色培养"
            );
        }

        filters = Filters::default();
        filters.set(Field::Set, Some("blizzardstrayer".to_owned()));
        let sets = filtered_entries(&data, Tab::Artifacts, &filters, &ownership, SortOrder::Name);
        assert_eq!(
            sets,
            vec![entry(&data, Category::ArtifactSets, "blizzardstrayer")]
        );

        let domain_groups = filter_groups(&data, Tab::Domains);
        assert!(
            domain_groups
                .iter()
                .any(|group| group.field == Field::OpenDay)
        );
        let craft_groups = filter_groups(&data, Tab::Crafts);
        let craft_kind = craft_groups
            .iter()
            .find(|group| group.field == Field::Kind)
            .expect("craft type filter");
        assert!(craft_kind.options.len() >= 5);

        let achievement_groups = filter_groups(&data, Tab::Achievements);
        let group_filter = achievement_groups
            .iter()
            .find(|group| group.field == Field::Group)
            .expect("achievement group filter");
        assert!(group_filter.options.len() >= 70);
    }

    #[test]
    fn ownership_filters_and_achievement_completion_adapt_without_uid() {
        let data = data();
        let empty = Ownership::default();
        let filters = Filters {
            owned_only: true,
            ..Filters::default()
        };
        assert!(
            filtered_entries(&data, Tab::Characters, &filters, &empty, SortOrder::Rarity)
                .is_empty(),
            "no UID keeps the owned filter empty"
        );

        let achievement = data.catalog().achievements[0].id.get();
        let mut ownership = Ownership {
            uid: Some("123456789".to_owned()),
            ..Ownership::default()
        };
        ownership.completed.insert(achievement);
        let filters = Filters {
            completed_only: true,
            ..Filters::default()
        };
        let completed = filtered_entries(
            &data,
            Tab::Achievements,
            &filters,
            &ownership,
            SortOrder::Name,
        );
        assert_eq!(completed.len(), 1);
        assert_eq!(
            data.achievement(completed[0])
                .expect("achievement")
                .id
                .get(),
            achievement
        );
        let entry = completed[0];
        assert_eq!(
            to_value(&ownership_projection(&data, entry, &ownership))["completed"],
            true
        );
    }

    #[test]
    fn traveler_detail_selects_one_depot_with_six_constellations_and_talent_costs() {
        let data = data();
        let traveler = entry(&data, Category::Characters, "aether");
        let character = data.character(traveler).expect("traveler");
        assert!(character.is_traveler());
        let state = DetailState {
            level: 80,
            phase: 5,
            rank: 1,
            talent_level: 8,
            member_page: 0,
            character_page: 0,
            weapon_page: 0,
        };
        let pyro = to_value(&character_detail(&data, character, state, Some("Pyro")));
        assert_eq!(pyro["selectedElement"], "Pyro");
        assert_eq!(pyro["elements"].as_array().expect("elements").len(), 7);
        assert_eq!(
            pyro["talents"]["groups"].as_array().expect("groups").len(),
            3
        );
        assert_eq!(
            pyro["constellations"]
                .as_array()
                .expect("constellations")
                .len(),
            6,
            "traveler must project only the selected element's six constellations"
        );
        for item in pyro["constellations"].as_array().expect("constellations") {
            assert!(item["title"].as_str().unwrap_or_default().contains("命"));
            assert_ne!(item["iconName"].as_str().unwrap_or_default(), "");
        }
        for group in pyro["talents"]["groups"].as_array().expect("groups") {
            assert_ne!(group["iconName"].as_str().unwrap_or_default(), "");
        }
        assert!(
            pyro["talentCosts"].as_array().expect("talentCosts").len() <= 9,
            "traveler talent cost projection stays bounded"
        );
        assert!(
            pyro["talentCostSummary"]
                .as_array()
                .expect("talentCostSummary")
                .len()
                <= 40
        );

        let anemo = to_value(&character_detail(&data, character, state, Some("Anemo")));
        assert_eq!(anemo["selectedElement"], "Anemo");
        assert_ne!(
            pyro["talents"]["groups"][0]["name"],
            anemo["talents"]["groups"][0]["name"]
        );
        let fallback = to_value(&character_detail(&data, character, state, None));
        assert_eq!(fallback["selectedElement"], "Anemo");
        assert_eq!(
            fallback["constellations"]
                .as_array()
                .expect("constellations")
                .len(),
            6
        );
    }

    #[test]
    fn talent_cost_projection_aggregates_and_stages_material_stacks() {
        let data = data();
        let material = data
            .catalog()
            .materials
            .iter()
            .find(|material| data.by_good_key(material.key.as_str()).is_some())
            .expect("resolvable material");
        let costs = vec![
            TalentCost::new(2, vec![MaterialCost::new(material.key.clone(), 3)]),
            TalentCost::new(3, vec![MaterialCost::new(material.key.clone(), 5)]),
        ];
        let staged = to_value(&talent_cost_groups_json(&data, &costs));
        assert_eq!(staged.as_array().expect("staged").len(), 2);
        assert_eq!(staged[0]["label"], "2 级");
        assert_eq!(
            staged[0]["chips"][0]["label"],
            format!("{} ×3", material.name)
        );
        let summary = to_value(&talent_cost_summary_json(&data, &costs));
        assert_eq!(summary.as_array().expect("summary").len(), 1);
        assert_eq!(summary[0]["label"], format!("{} ×8", material.name));
    }

    #[test]
    fn artifact_detail_omits_missing_effects_and_projects_slot_pieces() {
        let data = data();
        let entry = entry(&data, Category::ArtifactSets, "blizzardstrayer");
        let set = data.artifact_set(entry).expect("set");
        let detail = to_value(&artifact_detail(&data, entry, set));
        let effects = detail["effects"].as_array().expect("effects");
        assert!(
            effects.iter().all(|effect| effect["label"] != "1 件套"),
            "sets without a one-piece effect hide that row"
        );
        assert!(effects.iter().all(|effect| {
            !effect["value"]
                .as_str()
                .unwrap_or_default()
                .contains("还圣奥迹获得")
        }));
        let pieces = detail["pieces"].as_array().expect("pieces");
        assert_eq!(pieces.len(), 5);
        let slots = pieces
            .iter()
            .map(|piece| piece["slot"].as_str().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(slots, ["flower", "plume", "sands", "goblet", "circlet"]);
    }

    #[test]
    fn character_detail_ability_and_gacha_icons_resolve_official_urls() {
        let data = data();
        let state = DetailState {
            level: 90,
            phase: 6,
            rank: 1,
            talent_level: 10,
            member_page: 0,
            character_page: 0,
            weapon_page: 0,
        };
        let nahida_entry = data.by_good_key("Nahida").expect("Nahida entry");
        let character = data.character(nahida_entry).expect("Nahida character");
        let detail = to_value(&character_detail(&data, character, state, Some("Dendro")));
        let mut checked = 0_usize;
        for (section, key, element) in [
            ("talents", "groups", Some("Dendro")),
            ("talents", "passives", Some("Dendro")),
            ("constellations", "", Some("Dendro")),
        ] {
            let rows = if key.is_empty() {
                detail[section].as_array().expect("constellations")
            } else {
                detail[section][key].as_array().expect("talent rows")
            };
            for row in rows {
                let icon_name = row["iconName"].as_str().expect("iconName");
                let url = crate::item_icon::ability_icon_url_for_name(
                    &data,
                    nahida_entry,
                    icon_name,
                    Some("10000073"),
                    element,
                )
                .expect("ability icon URL");
                let parsed = url::Url::parse(&url).expect("valid URL");
                assert_eq!(parsed.scheme(), "https");
                assert!(
                    crate::image_cache::is_trusted_host(parsed.host_str().expect("trusted host")),
                    "{icon_name} => {url}"
                );
                assert!(!url.contains("/equip/"));
                checked += 1;
            }
        }
        assert_eq!(checked, 12, "3 skills + 3 passives + 6 constellations");
        let gacha = crate::item_icon::gacha_icon_url(&data, nahida_entry, Some("10000073"))
            .expect("Nahida gacha icon");
        let avatar = crate::item_icon::character_icon_url(&data, nahida_entry, Some("10000073"))
            .expect("Nahida avatar icon");
        assert_ne!(gacha, avatar);
        assert!(
            crate::item_icon::trusted_https_url(&gacha).is_some(),
            "{gacha}"
        );
        assert!(!gacha.contains("/character_icon/"));
        assert!(!gacha.contains("UI_AvatarIcon_"));
        assert!(!gacha.contains("UI_Gacha_AvatarImg_"));

        let traveler = entry(&data, Category::Characters, "aether");
        let traveler_character = data.character(traveler).expect("Traveler character");
        let pyro = to_value(&character_detail(
            &data,
            traveler_character,
            state,
            Some("Pyro"),
        ));
        let icon_name = pyro["talents"]["groups"][0]["iconName"]
            .as_str()
            .expect("Traveler skill iconName");
        let skill = crate::item_icon::ability_icon_url_for_name(
            &data,
            traveler,
            icon_name,
            Some("10000005"),
            Some("Pyro"),
        )
        .expect("Traveler Pyro skill URL");
        let anemo = crate::item_icon::ability_icon_url_for_name(
            &data,
            traveler,
            icon_name,
            Some("10000005"),
            Some("Anemo"),
        )
        .expect("Traveler Anemo skill URL");
        assert_ne!(
            skill, anemo,
            "Traveler ability overrides must be keyed by selected element"
        );
        assert!(
            std::path::Path::new(&skill)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        );
        assert!(!skill.contains("/equip/"));
        assert!(crate::item_icon::trusted_https_url(&skill).is_some());
    }
}
