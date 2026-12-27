//! Loading the three local upstream checkouts into source-neutral records.
//!
//! `AnimeGameData` is read from `ExcelBinOutput` plus the CHS/EN text maps,
//! `Snap.Metadata` from `Genshin/CHS` (with optional `Genshin/EN` cross-check),
//! and `genshin-db` from `src/data`. Every loader keeps the record's origin path
//! and source label so merge conflicts and key collisions can name both sides.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::collapsible_if,
    clippy::map_unwrap_or,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "upstream loaders mirror several large upstream files and keep readability over lint-driven splitting"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::GenError;
use crate::observation::ObservationSnapshot;

/// Core table keys loaded from `AnimeGameData`.
pub(crate) const CORE_AVATAR_CURVE: &str = "avatarCurve";
/// Weapon curve table.
pub(crate) const CORE_WEAPON_CURVE: &str = "weaponCurve";
/// Enemy curve table.
pub(crate) const CORE_ENEMY_CURVE: &str = "enemyCurve";
/// Character experience table.
pub(crate) const CORE_AVATAR_LEVEL: &str = "avatarLevel";
/// Weapon experience table.
pub(crate) const CORE_WEAPON_LEVEL: &str = "weaponLevel";
/// Extra level cost table.
pub(crate) const CORE_AVATAR_EXTRA_LEVEL: &str = "avatarExtraLevel";
/// Artifact main-stat table.
pub(crate) const CORE_RELIQUARY_LEVEL: &str = "reliquaryLevel";
/// Artifact sub-stat table.
pub(crate) const CORE_RELIQUARY_AFFIX: &str = "reliquaryAffix";

/// One in-scope domain of the generated repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Domain {
    /// Playable characters.
    Characters,
    /// Weapons.
    Weapons,
    /// Artifact sets.
    ArtifactSets,
    /// Materials.
    Materials,
    /// Domains.
    Domains,
    /// Enemies.
    Enemies,
    /// Achievements, one record per stage.
    Achievements,
    /// Achievement groups.
    AchievementGroups,
    /// Foods.
    Foods,
    /// Crafting recipes.
    Crafts,
}

impl Domain {
    /// Every domain in output order.
    pub(crate) const ALL: &'static [Self] = &[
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

    /// Returns the stable repository domain name.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Characters => "characters",
            Self::Weapons => "weapons",
            Self::ArtifactSets => "artifact-sets",
            Self::Materials => "materials",
            Self::Domains => "domains",
            Self::Enemies => "enemies",
            Self::Achievements => "achievements",
            Self::AchievementGroups => "achievement-groups",
            Self::Foods => "foods",
            Self::Crafts => "crafts",
        }
    }
}

/// One upstream source in fixed priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SourceName {
    /// `DimbreathBot/AnimeGameData`.
    AnimeGameData,
    /// `SnapHutaoRemasteringProject/Snap.Metadata`.
    SnapMetadata,
    /// `theBowja/genshin-db`.
    GenshinDb,
}

impl SourceName {
    /// Every source in merge priority order.
    pub(crate) const ALL: &'static [Self] =
        &[Self::AnimeGameData, Self::SnapMetadata, Self::GenshinDb];

    /// Returns the manifest key.
    pub(crate) const fn manifest_key(self) -> &'static str {
        match self {
            Self::AnimeGameData => "animeGameData",
            Self::SnapMetadata => "snapMetadata",
            Self::GenshinDb => "genshinDb",
        }
    }

    /// Returns the report label used in conflicts and collisions.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::AnimeGameData => "AnimeGameData",
            Self::SnapMetadata => "Snap.Metadata",
            Self::GenshinDb => "genshin-db",
        }
    }
}

/// Provenance recorded for one upstream checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceRef {
    /// Git commit SHA when available.
    pub revision: String,
    /// Checkout directory identifier, always recorded.
    pub identifier: String,
    /// Commit timestamp used for the deterministic manifest timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_time: Option<String>,
}

/// One scalar or JSON field extracted from an upstream record.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    dead_code,
    reason = "numeric and boolean variants keep the merge report typed for future upstream fields"
)]
pub(crate) enum FieldValue {
    /// Localized text.
    Text(String),
    /// Signed integer.
    Integer(i64),
    /// Floating-point number.
    Number(f64),
    /// Boolean.
    Boolean(bool),
    /// Structured JSON used by converters.
    Json(Value),
}

impl FieldValue {
    /// Returns whether the value carries no information.
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.trim().is_empty(),
            Self::Integer(_) | Self::Number(_) | Self::Boolean(_) | Self::Json(_) => false,
        }
    }

    /// Returns the text when this is a text field.
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Returns the number when this is numeric or numeric text.
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Integer(value) => Some(*value as f64),
            Self::Number(value) => Some(*value),
            Self::Text(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    /// Returns the unsigned integer when this is a non-negative integer.
    pub(crate) fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Integer(value) => u32::try_from(*value).ok(),
            Self::Number(value) if value.is_finite() && value.fract() == 0.0 => {
                u32::try_from(*value as i64).ok()
            }
            Self::Text(text) => text.trim().parse::<u32>().ok(),
            _ => None,
        }
    }

    /// Returns the boolean when this is a boolean or boolean text field.
    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(value) => Some(*value),
            Self::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// Returns the structured JSON when this field holds an object or array.
    pub(crate) fn as_json(&self) -> Option<&Value> {
        match self {
            Self::Json(value) => Some(value),
            _ => None,
        }
    }

    /// Renders the value for the conflict report.
    pub(crate) fn report_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Integer(value) => value.to_string(),
            Self::Number(value) => value.to_string(),
            Self::Boolean(value) => value.to_string(),
            Self::Json(value) => value.to_string(),
        }
    }
}

/// One upstream record before merging and strong typing.
#[derive(Clone, Debug)]
pub(crate) struct RawRecord {
    /// Stable internal ID.
    pub id: u32,
    /// Source that produced the record.
    pub source: SourceName,
    /// Source file that produced the record.
    pub origin: String,
    /// Extracted fields.
    pub fields: BTreeMap<String, FieldValue>,
}

impl RawRecord {
    /// Creates an empty record.
    pub(crate) fn new(id: u32, source: SourceName, origin: impl Into<String>) -> Self {
        Self {
            id,
            source,
            origin: origin.into(),
            fields: BTreeMap::new(),
        }
    }

    /// Inserts a field when the value is present and non-empty.
    pub(crate) fn set(&mut self, name: &str, value: impl Into<Option<FieldValue>>) {
        if let Some(value) = value.into() {
            if !value.is_empty() {
                self.fields.insert(name.to_owned(), value);
            }
        }
    }

    /// Inserts a text field when the value is present and non-empty.
    pub(crate) fn set_text(&mut self, name: &str, value: Option<String>) {
        self.set(name, value.map(FieldValue::Text));
    }

    /// Inserts a JSON field when the value is present.
    pub(crate) fn set_json(&mut self, name: &str, value: Option<&Value>) {
        self.set(name, value.cloned().map(FieldValue::Json));
    }

    /// Inserts a JSON array field, cloning the array into a document value.
    pub(crate) fn set_json_array(&mut self, name: &str, value: Option<&Vec<Value>>) {
        if let Some(items) = value {
            self.set(name, Some(FieldValue::Json(Value::Array(items.clone()))));
        }
    }
}

/// All records one source contributes, plus its raw core tables.
#[derive(Clone, Debug)]
pub(crate) struct SourceData {
    /// Source identity.
    pub name: SourceName,
    /// Domain records by domain.
    pub domains: BTreeMap<Domain, Vec<RawRecord>>,
    /// Raw core tables from `AnimeGameData`.
    pub core: BTreeMap<&'static str, Vec<Value>>,
    /// Gacha events from `Snap.Metadata`.
    pub gacha: Vec<RawGachaEvent>,
}

impl SourceData {
    /// Creates an empty source.
    pub(crate) fn new(name: SourceName) -> Self {
        Self {
            name,
            domains: BTreeMap::new(),
            core: BTreeMap::new(),
            gacha: Vec::new(),
        }
    }

    /// Appends one domain record.
    pub(crate) fn push(&mut self, domain: Domain, record: RawRecord) {
        self.domains.entry(domain).or_default().push(record);
    }

    /// Returns every record of one domain.
    pub(crate) fn records(&self, domain: Domain) -> &[RawRecord] {
        self.domains.get(&domain).map_or(&[], Vec::as_slice)
    }
}

/// One wish event parsed from `Snap.Metadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawGachaEvent {
    /// Wish pool type: 301, 302, 400, or 500.
    pub kind: u16,
    /// Game version.
    pub version: String,
    /// Order inside the version.
    pub order: u16,
    /// Localized pool name.
    pub name: String,
    /// RFC 3339 start.
    pub start: String,
    /// RFC 3339 end.
    pub end: String,
    /// Featured five-star IDs.
    pub up_five_stars: Vec<u32>,
    /// Featured four-star IDs.
    pub up_four_stars: Vec<u32>,
}

/// Coverage warning emitted while reading or converting a field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CoverageWarning {
    /// Domain name.
    pub domain: String,
    /// Internal ID when the warning belongs to one record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    /// Missing field or table.
    pub field: String,
    /// Human-readable reason.
    pub reason: String,
}

impl CoverageWarning {
    /// Creates one warning.
    pub(crate) fn new(
        domain: impl Into<String>,
        id: Option<u32>,
        field: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            domain: domain.into(),
            id,
            field: field.into(),
            reason: reason.into(),
        }
    }
}

/// The three loaded sources in merge priority order.
#[derive(Clone, Debug)]
pub(crate) struct SourceBundle {
    /// Per-source provenance.
    pub refs: BTreeMap<&'static str, SourceRef>,
    /// Loaded source data in priority order.
    pub data: Vec<SourceData>,
    /// Warnings raised while loading.
    pub warnings: Vec<CoverageWarning>,
    /// Optional offline 观测枢 icon snapshot.
    pub observation: Option<ObservationSnapshot>,
}

/// Options controlling one offline build.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// Root of a local `AnimeGameData` checkout.
    pub anime_game_data: PathBuf,
    /// Root of a local `Snap.Metadata` checkout.
    pub snap_metadata: PathBuf,
    /// Root of a local `genshin-db` checkout.
    pub genshin_db: PathBuf,
    /// Optional offline 观测枢 `channel_id=189` icon snapshot file.
    pub observation_snapshot: Option<PathBuf>,
    /// Destination data repository directory.
    pub output: PathBuf,
    /// Game version recorded in the manifest.
    pub game_version: String,
    /// Optional fixed RFC 3339 generation timestamp.
    pub generated_at: Option<String>,
    /// Whether an existing non-empty output directory may be replaced.
    pub overwrite: bool,
}

/// Loads all three checkouts and derives their provenance.
pub(crate) fn load_sources(options: &BuildOptions) -> Result<SourceBundle, GenError> {
    require_dir("AnimeGameData", &options.anime_game_data)?;
    require_dir("Snap.Metadata", &options.snap_metadata)?;
    require_dir("genshin-db", &options.genshin_db)?;

    let mut refs = BTreeMap::new();
    refs.insert(
        SourceName::AnimeGameData.manifest_key(),
        source_ref(&options.anime_game_data),
    );
    refs.insert(
        SourceName::SnapMetadata.manifest_key(),
        source_ref(&options.snap_metadata),
    );
    refs.insert(
        SourceName::GenshinDb.manifest_key(),
        source_ref(&options.genshin_db),
    );

    let mut warnings = Vec::new();
    let observation = options
        .observation_snapshot
        .as_deref()
        .map(ObservationSnapshot::load)
        .transpose()?;
    let anime = load_anime(&options.anime_game_data, &mut warnings)?;
    let snap = load_snap(&options.snap_metadata, &mut warnings)?;
    let genshin = load_genshin_db(&options.genshin_db, &mut warnings)?;

    Ok(SourceBundle {
        refs,
        data: vec![anime, snap, genshin],
        warnings,
        observation,
    })
}

/// Returns the deterministic generation timestamp for the manifest.
pub(crate) fn generated_at(
    explicit: Option<&str>,
    refs: &BTreeMap<&'static str, SourceRef>,
) -> String {
    if let Some(explicit) = explicit.filter(|value| !value.trim().is_empty()) {
        return explicit.trim().to_owned();
    }
    refs.values()
        .filter_map(|source| source.commit_time.clone())
        .max()
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_owned())
}

fn require_dir(kind: &'static str, path: &Path) -> Result<(), GenError> {
    if path.is_dir() {
        Ok(())
    } else {
        Err(GenError::MissingInput {
            kind,
            path: path.to_path_buf(),
        })
    }
}

fn source_ref(root: &Path) -> SourceRef {
    let identifier = root.file_name().map_or_else(
        || root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let own_git = owns_git_worktree(root);
    let revision = if own_git {
        git_output(root, &["rev-parse", "HEAD"]).unwrap_or_else(|| format!("dir:{identifier}"))
    } else {
        format!("dir:{identifier}")
    };
    let commit_time = if own_git {
        git_output(root, &["log", "-1", "--format=%cI"])
    } else {
        None
    };
    SourceRef {
        revision,
        identifier,
        commit_time,
    }
}

/// Returns whether `root` is itself the top level of a Git worktree.
///
/// A fixture nested inside this repository must not inherit the launcher's
/// revision, so an ancestor checkout is treated as "no git" and recorded as a
/// directory identifier instead.
fn owns_git_worktree(root: &Path) -> bool {
    let Some(top) = git_output(root, &["rev-parse", "--show-toplevel"]) else {
        return false;
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return false;
    };
    let Ok(top) = std::fs::canonicalize(top) else {
        return false;
    };
    root == top
}

fn git_output(root: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

fn read_json(path: &Path) -> Result<Value, GenError> {
    let bytes = std::fs::read(path).map_err(|source| GenError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| GenError::Json {
        path: path.to_path_buf(),
        source,
    })
}

fn read_optional_json(path: &Path) -> Option<Value> {
    if path.is_file() {
        read_json(path).ok()
    } else {
        None
    }
}

fn read_array(path: &Path, warnings: &mut Vec<CoverageWarning>, label: &str) -> Vec<Value> {
    match read_optional_json(path) {
        Some(Value::Array(items)) => items,
        Some(_) => {
            warnings.push(CoverageWarning::new(
                label,
                None,
                "source",
                format!("{} 不是 JSON 数组", path.display()),
            ));
            Vec::new()
        }
        None => {
            warnings.push(CoverageWarning::new(
                label,
                None,
                "source",
                format!("缺少上游文件 {}", path.display()),
            ));
            Vec::new()
        }
    }
}

/// Loads one language text map, preferring the extraction whose hash keys match
/// `ExcelBinOutput`.
///
/// `TextMap_Medium<LANG>.json` is keyed by the hashes that `ExcelConfigData`
/// stores in `*TextMapHash` fields. `TextMap<LANG>.json` is a separate, larger
/// dialogue-oriented extraction whose keys do not match those fields (for
/// example it contains no entry for `MaterialExcelConfigData` ID 101). Reading
/// only the latter leaves every material without an English name. Both files
/// are merged with the Medium extraction taking precedence, so a future
/// upstream that splits content between them still resolves every hash and no
/// existing entry is silently lost.
fn language_text_map(directory: &Path, language: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for name in [
        format!("TextMap_Medium{language}.json"),
        format!("TextMap{language}.json"),
    ] {
        if let Some(Value::Object(object)) = read_optional_json(&directory.join(name)) {
            for (key, value) in object {
                if let Some(text) = value.as_str() {
                    map.entry(key).or_insert_with(|| text.to_owned());
                }
            }
        }
    }
    map
}

fn hash_text(map: &BTreeMap<String, String>, hash: Option<i64>) -> Option<String> {
    let hash = hash?;
    map.get(&hash.to_string()).cloned()
}

/// Reliquary text hashes can point at an acquisition note rather than the set
/// effect in newer upstream text maps; keep the effect field empty so the
/// lower-priority `genshin-db` effect text fills it during merge.
fn is_artifact_acquisition_note(text: &str) -> bool {
    text.trim() == "还圣奥迹获得"
}

fn string_at(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(ToOwned::to_owned)
}

fn number_at(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn integer_at(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

fn u32_at(value: &Value, key: &str) -> Option<u32> {
    integer_at(value, key).and_then(|raw| u32::try_from(raw).ok())
}

fn bool_at(value: &Value, key: &str) -> Option<bool> {
    value.get(key).and_then(Value::as_bool)
}

fn object_at<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|inner| inner.is_object())
}

fn array_at<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|inner| inner.is_array())
}

fn text_at(value: &Value, key: &str, map: &BTreeMap<String, String>) -> Option<String> {
    hash_text(map, integer_at(value, key))
}

fn english_name(value: &Value, key: &str, map: &BTreeMap<String, String>) -> Option<String> {
    hash_text(map, integer_at(value, key))
}

fn media_icon(value: &Value) -> Option<String> {
    for key in [
        "iconName",
        "icon",
        "Icon",
        "iconPath",
        "entryPicPath",
        "setIcon",
    ] {
        if let Some(text) = string_at(value, key) {
            return Some(text);
        }
    }
    None
}

fn media_url(value: &Value) -> Option<String> {
    let images = value.get("images")?;
    for key in [
        "mihoyo_icon",
        "mihoyoIcon",
        "iconUrl",
        "icon_url",
        "filename_icon",
    ] {
        if let Some(text) = images.get(key).and_then(Value::as_str) {
            if text.starts_with("https://") {
                return Some(text.to_owned());
            }
        }
    }
    None
}

fn load_anime(root: &Path, warnings: &mut Vec<CoverageWarning>) -> Result<SourceData, GenError> {
    let excel = if root.join("ExcelBinOutput").is_dir() {
        root.join("ExcelBinOutput")
    } else {
        root.to_path_buf()
    };
    require_dir("AnimeGameData.ExcelBinOutput", &excel)?;
    let chs = language_text_map(&root.join("TextMap"), "CHS");
    let en = language_text_map(&root.join("TextMap"), "EN");
    let mut data = SourceData::new(SourceName::AnimeGameData);

    let promotes = array_at_by_id(
        &excel.join("AvatarPromoteExcelConfigData.json"),
        "avatarPromoteId",
        warnings,
        "characters",
    );
    let weapon_promotes = array_at_by_id(
        &excel.join("WeaponPromoteExcelConfigData.json"),
        "weaponPromoteId",
        warnings,
        "weapons",
    );

    for value in read_array(
        &excel.join("AvatarExcelConfigData.json"),
        warnings,
        "characters",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "AvatarExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text("description", text_at(&value, "descTextMapHash", &chs));
        record.set_text("rarity", string_at(&value, "qualityType"));
        record.set_text("element", string_at(&value, "elementType"));
        record.set_text("weaponType", string_at(&value, "weaponType"));
        record.set_text("iconName", media_icon(&value));
        record.set_text("sideIconName", string_at(&value, "sideIconName"));
        record.set_text(
            "gachaIconName",
            string_at(&value, "gachaIcon").or_else(|| string_at(&value, "gachaIconName")),
        );
        if let Some(promote_id) = u32_at(&value, "avatarPromoteId") {
            if let Some(rows) = promotes.get(&promote_id) {
                record.set_json_array("animePromote", Some(rows));
            }
        }
        let stats = Map::from_iter([
            (
                "hp".to_owned(),
                number_at(&value, "hpBase").map_or(Value::Null, Value::from),
            ),
            (
                "attack".to_owned(),
                number_at(&value, "attackBase").map_or(Value::Null, Value::from),
            ),
            (
                "defense".to_owned(),
                number_at(&value, "defenseBase").map_or(Value::Null, Value::from),
            ),
            (
                "critRate".to_owned(),
                number_at(&value, "critical").map_or(Value::Null, Value::from),
            ),
            (
                "critDamage".to_owned(),
                number_at(&value, "criticalHurt").map_or(Value::Null, Value::from),
            ),
        ]);
        record.set_json("animeStats", Some(&Value::Object(stats)));
        data.push(Domain::Characters, record);
    }

    for value in read_array(
        &excel.join("WeaponExcelConfigData.json"),
        warnings,
        "weapons",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "WeaponExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text("description", text_at(&value, "descTextMapHash", &chs));
        record.set_text(
            "rarity",
            integer_at(&value, "rankLevel").map(|raw| raw.to_string()),
        );
        record.set_text("weaponType", string_at(&value, "weaponType"));
        record.set_text("iconName", media_icon(&value));
        record.set_text("ascensionIconName", string_at(&value, "awakenIcon"));
        if let Some(props) = array_at(&value, "weaponProp").and_then(Value::as_array) {
            if let Some(primary) = props.first() {
                record.set_text(
                    "baseAttack",
                    number_at(primary, "initValue").map(|raw| raw.to_string()),
                );
                record.set_text("attackCurve", string_at(primary, "type"));
            }
            if let Some(secondary) = props.get(1) {
                record.set_text("secondaryStat", string_at(secondary, "propType"));
                record.set_text(
                    "baseSecondaryStat",
                    number_at(secondary, "initValue").map(|raw| raw.to_string()),
                );
                record.set_text("secondaryCurve", string_at(secondary, "type"));
            }
        }
        if let Some(promote_id) = u32_at(&value, "weaponPromoteId") {
            if let Some(rows) = weapon_promotes.get(&promote_id) {
                record.set_json_array("animePromote", Some(rows));
            }
        }
        data.push(Domain::Weapons, record);
    }

    for value in read_array(
        &excel.join("ReliquarySetExcelConfigData.json"),
        warnings,
        "artifact-sets",
    ) {
        let Some(id) = u32_at(&value, "setId") else {
            continue;
        };
        let mut record =
            RawRecord::new(id, SourceName::AnimeGameData, "ReliquarySetExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text("iconName", string_at(&value, "setIcon"));
        if let Some(texts) = array_at(&value, "textList").and_then(Value::as_array) {
            for (index, hash) in texts.iter().enumerate() {
                let text = hash
                    .as_i64()
                    .and_then(|hash| hash_text(&chs, Some(hash)))
                    .filter(|text| !is_artifact_acquisition_note(text));
                record.set_text(
                    match index {
                        0 => "twoPieceEffect",
                        1 => "fourPieceEffect",
                        _ => "extraEffect",
                    },
                    text,
                );
            }
        }
        record.set_json("rarities", array_at(&value, "rarityList"));
        record.set_json("containsList", array_at(&value, "containsList"));
        data.push(Domain::ArtifactSets, record);
    }

    for value in read_array(
        &excel.join("MaterialExcelConfigData.json"),
        warnings,
        "materials",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "MaterialExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text("description", text_at(&value, "descTextMapHash", &chs));
        record.set_text("categoryText", text_at(&value, "typeDescTextMapHash", &chs));
        record.set_text(
            "rarity",
            integer_at(&value, "rankLevel").map(|raw| raw.to_string()),
        );
        record.set_text(
            "category",
            string_at(&value, "materialType").or_else(|| string_at(&value, "itemType")),
        );
        record.set_text("iconName", media_icon(&value));
        data.push(Domain::Materials, record);
    }

    for value in read_array(
        &excel.join("AchievementExcelConfigData.json"),
        warnings,
        "achievements",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record =
            RawRecord::new(id, SourceName::AnimeGameData, "AchievementExcelConfigData");
        record.set_text("name", text_at(&value, "titleTextMapHash", &chs));
        record.set_text("title", text_at(&value, "titleTextMapHash", &chs));
        record.set_text("description", text_at(&value, "descTextMapHash", &chs));
        record.set_text(
            "group",
            integer_at(&value, "goalId").map(|raw| raw.to_string()),
        );
        record.set_text(
            "sortOrder",
            integer_at(&value, "orderId").map(|raw| raw.to_string()),
        );
        record.set_text(
            "target",
            integer_at(&value, "progress").map(|raw| raw.to_string()),
        );
        record.set_text(
            "hidden",
            bool_at(&value, "isHidden").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", media_icon(&value));
        data.push(Domain::Achievements, record);
    }

    for value in read_array(
        &excel.join("AchievementGoalExcelConfigData.json"),
        warnings,
        "achievement-groups",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(
            id,
            SourceName::AnimeGameData,
            "AchievementGoalExcelConfigData",
        );
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text(
            "sortOrder",
            integer_at(&value, "orderId").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "iconPath"));
        data.push(Domain::AchievementGroups, record);
    }

    for value in read_array(
        &excel.join("DungeonExcelConfigData.json"),
        warnings,
        "domains",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "DungeonExcelConfigData");
        record.set_text(
            "name",
            text_at(&value, "displayNameTextMapHash", &chs)
                .or_else(|| text_at(&value, "nameTextMapHash", &chs)),
        );
        record.set_text(
            "englishName",
            english_name(&value, "displayNameTextMapHash", &en)
                .or_else(|| english_name(&value, "nameTextMapHash", &en)),
        );
        record.set_text("description", text_at(&value, "descTextMapHash", &chs));
        // `cityID` is numeric and `type` is a dungeon state rather than the
        // reward family; leave both to genshin-db's localized fields.
        record.set_text(
            "cityId",
            integer_at(&value, "cityID").map(|raw| raw.to_string()),
        );
        record.set_text(
            "recommendedLevel",
            integer_at(&value, "limitLevel").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", media_icon(&value));
        record.set_json(
            "recommendedElements",
            array_at(&value, "recommendElementTypes"),
        );
        record.set_json("monsters", array_at(&value, "previewMonsterList"));
        data.push(Domain::Domains, record);
    }

    for value in read_array(
        &excel.join("MonsterExcelConfigData.json"),
        warnings,
        "enemies",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "MonsterExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text("monsterType", string_at(&value, "type"));
        record.set_text("monsterId", Some(id.to_string()));
        record.set_text("iconName", media_icon(&value));
        data.push(Domain::Enemies, record);
    }

    for value in read_array(
        &excel.join("CookRecipeExcelConfigData.json"),
        warnings,
        "foods",
    ) {
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "CookRecipeExcelConfigData");
        record.set_text("name", text_at(&value, "nameTextMapHash", &chs));
        record.set_text("englishName", english_name(&value, "nameTextMapHash", &en));
        record.set_text(
            "rarity",
            integer_at(&value, "rankLevel").map(|raw| raw.to_string()),
        );
        record.set_text("foodType", string_at(&value, "foodType"));
        record.set_text("iconName", media_icon(&value));
        record.set_json("ingredients", array_at(&value, "inputVec"));
        record.set_json("qualityOutput", array_at(&value, "qualityOutputVec"));
        data.push(Domain::Foods, record);
    }

    for value in read_array(
        &excel.join("CombineExcelConfigData.json"),
        warnings,
        "crafts",
    ) {
        let Some(id) = integer_at(&value, "combineId").and_then(|raw| u32::try_from(raw).ok())
        else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::AnimeGameData, "CombineExcelConfigData");
        record.set_text(
            "resultItemId",
            integer_at(&value, "resultItemId").map(|raw| raw.to_string()),
        );
        record.set_text(
            "resultCount",
            integer_at(&value, "resultItemCount").map(|raw| raw.to_string()),
        );
        record.set_text(
            "moraCost",
            integer_at(&value, "scoinCost").map(|raw| raw.to_string()),
        );
        record.set_text(
            "unlockRank",
            integer_at(&value, "playerLevel").map(|raw| raw.to_string()),
        );
        record.set_json("recipe", array_at(&value, "materialItems"));
        data.push(Domain::Crafts, record);
    }

    data.core.insert(
        CORE_AVATAR_CURVE,
        read_array(
            &excel.join("AvatarCurveExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_WEAPON_CURVE,
        read_array(
            &excel.join("WeaponCurveExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_ENEMY_CURVE,
        read_array(
            &excel.join("MonsterCurveExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_AVATAR_LEVEL,
        read_array(
            &excel.join("AvatarLevelExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_WEAPON_LEVEL,
        read_array(
            &excel.join("WeaponLevelExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_AVATAR_EXTRA_LEVEL,
        read_array(
            &excel.join("AvatarExtraLevelExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_RELIQUARY_LEVEL,
        read_array(
            &excel.join("ReliquaryLevelExcelConfigData.json"),
            warnings,
            "core",
        ),
    );
    data.core.insert(
        CORE_RELIQUARY_AFFIX,
        read_array(
            &excel.join("ReliquaryAffixExcelConfigData.json"),
            warnings,
            "core",
        ),
    );

    Ok(data)
}

fn array_at_by_id(
    path: &Path,
    key: &str,
    warnings: &mut Vec<CoverageWarning>,
    domain: &str,
) -> BTreeMap<u32, Vec<Value>> {
    let mut map: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    for value in read_array(path, warnings, domain) {
        if let Some(id) = u32_at(&value, key) {
            map.entry(id).or_default().push(value);
        }
    }
    map
}

fn load_snap(root: &Path, warnings: &mut Vec<CoverageWarning>) -> Result<SourceData, GenError> {
    let chs = root.join("Genshin/CHS");
    require_dir("Snap.Metadata.Genshin.CHS", &chs)?;
    let en = root.join("Genshin/EN");
    let mut data = SourceData::new(SourceName::SnapMetadata);

    let english_avatars = avatar_english(&en);
    let avatar_promotes = array_at_by_id(
        &chs.join("AvatarPromote.json"),
        "Id",
        warnings,
        "characters",
    );
    for entry in std::fs::read_dir(chs.join("Avatar")).map_err(|source| GenError::Io {
        path: chs.join("Avatar"),
        source,
    })? {
        let entry = entry.map_err(|source| GenError::Io {
            path: chs.join("Avatar"),
            source,
        })?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::SnapMetadata, path.display().to_string());
        record.set_text("name", string_at(&value, "Name"));
        record.set_text("englishName", english_avatars.get(&id).cloned());
        record.set_text("description", string_at(&value, "Description"));
        record.set_text(
            "rarity",
            integer_at(&value, "Quality").map(|raw| raw.to_string()),
        );
        record.set_text(
            "weaponType",
            integer_at(&value, "Weapon").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        record.set_text("sideIconName", string_at(&value, "SideIcon"));
        record.set_text(
            "gachaIconName",
            string_at(&value, "GachaIcon").or_else(|| string_at(&value, "GachaIconPath")),
        );
        record.set_json("snapStats", object_at(&value, "BaseValue"));
        record.set_json("snapGrowCurves", array_at(&value, "GrowCurves"));
        record.set_json("snapSkillDepot", object_at(&value, "SkillDepot"));
        record.set_json("snapCultivationItems", array_at(&value, "CultivationItems"));
        if let Some(promote_id) = u32_at(&value, "PromoteId") {
            if let Some(rows) = avatar_promotes.get(&promote_id) {
                record.set_json("snapPromote", Some(&Value::Array(rows.clone())));
            }
        }
        data.push(Domain::Characters, record);
    }

    let english_weapons = array_english_by_id(&en.join("Weapon.json"));
    let english_artifact_sets = array_english_by_field(&en.join("ReliquarySet.json"), "SetId");
    let weapon_promotes =
        array_at_by_id(&chs.join("WeaponPromote.json"), "Id", warnings, "weapons");
    for value in read_array(&chs.join("Weapon.json"), warnings, "weapons") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/Weapon.json");
        record.set_text("name", string_at(&value, "Name"));
        record.set_text("englishName", english_weapons.get(&id).cloned());
        record.set_text("description", string_at(&value, "Description"));
        record.set_text(
            "rarity",
            integer_at(&value, "RankLevel").map(|raw| raw.to_string()),
        );
        record.set_text(
            "weaponType",
            integer_at(&value, "WeaponType").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        record.set_text("ascensionIconName", string_at(&value, "AwakenIcon"));
        if let Some(curves) = array_at(&value, "GrowCurves").and_then(Value::as_array) {
            if let Some(primary) = curves.first() {
                record.set_text(
                    "baseAttack",
                    number_at(primary, "InitValue").map(|raw| raw.to_string()),
                );
            }
            if let Some(secondary) = curves.get(1) {
                record.set_text(
                    "secondaryStat",
                    string_at(secondary, "propType")
                        .or_else(|| integer_at(secondary, "Type").map(|raw| raw.to_string())),
                );
                record.set_text(
                    "baseSecondaryStat",
                    number_at(secondary, "InitValue").map(|raw| raw.to_string()),
                );
            }
        }
        if let Some(promote_id) = u32_at(&value, "PromoteId") {
            if let Some(rows) = weapon_promotes.get(&promote_id) {
                record.set_json("snapPromote", Some(&Value::Array(rows.clone())));
            }
        }
        data.push(Domain::Weapons, record);
    }

    for value in read_array(&chs.join("ReliquarySet.json"), warnings, "artifact-sets") {
        let Some(id) = u32_at(&value, "SetId") else {
            continue;
        };
        let mut record = RawRecord::new(
            id,
            SourceName::SnapMetadata,
            "Genshin/CHS/ReliquarySet.json",
        );
        record.set_text("name", string_at(&value, "Name"));
        record.set_text("englishName", english_artifact_sets.get(&id).cloned());
        record.set_text("iconName", string_at(&value, "Icon"));
        if let Some(descriptions) = array_at(&value, "Descriptions").and_then(Value::as_array) {
            record.set_text(
                "twoPieceEffect",
                descriptions
                    .first()
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
            );
            record.set_text(
                "fourPieceEffect",
                descriptions
                    .get(1)
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
            );
        }
        data.push(Domain::ArtifactSets, record);
    }

    for value in read_array(&chs.join("Material.json"), warnings, "materials") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/Material.json");
        record.set_text("name", string_at(&value, "Name"));
        record.set_text("description", string_at(&value, "Description"));
        record.set_text("categoryText", string_at(&value, "TypeDescription"));
        record.set_text(
            "rarity",
            integer_at(&value, "RankLevel").map(|raw| raw.to_string()),
        );
        record.set_text(
            "category",
            integer_at(&value, "MaterialType").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        data.push(Domain::Materials, record);
    }

    for value in read_array(&chs.join("Achievement.json"), warnings, "achievements") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record =
            RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/Achievement.json");
        record.set_text("name", string_at(&value, "Title"));
        record.set_text("title", string_at(&value, "Title"));
        record.set_text("description", string_at(&value, "Description"));
        record.set_text(
            "group",
            integer_at(&value, "Goal").map(|raw| raw.to_string()),
        );
        record.set_text(
            "sortOrder",
            integer_at(&value, "Order").map(|raw| raw.to_string()),
        );
        record.set_text(
            "target",
            integer_at(&value, "Progress").map(|raw| raw.to_string()),
        );
        record.set_text("version", string_at(&value, "Version"));
        record.set_text(
            "hidden",
            bool_at(&value, "IsHidden").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        if let Some(reward) = object_at(&value, "FinishReward") {
            if integer_at(reward, "Id") == Some(201) {
                record.set_text(
                    "reward",
                    integer_at(reward, "Count").map(|raw| raw.to_string()),
                );
            }
        }
        data.push(Domain::Achievements, record);
    }

    for value in read_array(
        &chs.join("AchievementGoal.json"),
        warnings,
        "achievement-groups",
    ) {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record = RawRecord::new(
            id,
            SourceName::SnapMetadata,
            "Genshin/CHS/AchievementGoal.json",
        );
        record.set_text("name", string_at(&value, "Name"));
        record.set_text(
            "sortOrder",
            integer_at(&value, "Order").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        if let Some(reward) = object_at(&value, "FinishReward") {
            record.set_json("reward", Some(reward));
        }
        data.push(Domain::AchievementGroups, record);
    }

    for value in read_array(&chs.join("Monster.json"), warnings, "enemies") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        if id == 0 {
            continue;
        }
        let mut record = RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/Monster.json");
        record.set_text("name", string_at(&value, "Name"));
        record.set_text(
            "monsterType",
            integer_at(&value, "Type").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        record.set_text("monsterId", Some(id.to_string()));
        data.push(Domain::Enemies, record);
    }

    for value in read_array(&chs.join("CookRecipe.json"), warnings, "foods") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record =
            RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/CookRecipe.json");
        record.set_text("name", string_at(&value, "Name"));
        record.set_text("description", string_at(&value, "Description"));
        record.set_text(
            "rarity",
            integer_at(&value, "RankLevel").map(|raw| raw.to_string()),
        );
        record.set_text(
            "foodType",
            integer_at(&value, "FoodType").map(|raw| raw.to_string()),
        );
        record.set_text("iconName", string_at(&value, "Icon"));
        record.set_json("ingredients", array_at(&value, "Input"));
        record.set_json("qualityOutput", array_at(&value, "QualityOutput"));
        data.push(Domain::Foods, record);
    }

    for value in read_array(&chs.join("Combine.json"), warnings, "crafts") {
        let Some(id) = u32_at(&value, "Id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::SnapMetadata, "Genshin/CHS/Combine.json");
        record.set_text(
            "moraCost",
            integer_at(&value, "Cost").map(|raw| raw.to_string()),
        );
        record.set_json("recipe", array_at(&value, "Materials"));
        record.set_json("result", object_at(&value, "Result"));
        data.push(Domain::Crafts, record);
    }

    data.gacha = read_gacha(&chs.join("GachaEvent.json"), warnings);
    data.core.insert(
        "snapReliquary",
        read_array(&chs.join("Reliquary.json"), warnings, "core"),
    );
    data.core.insert(
        "snapReliquaryMainAffix",
        read_array(&chs.join("ReliquaryMainAffix.json"), warnings, "core"),
    );
    data.core.insert(
        "snapReliquaryMainAffixLevel",
        read_array(&chs.join("ReliquaryMainAffixLevel.json"), warnings, "core"),
    );
    data.core.insert(
        "snapReliquarySubAffix",
        read_array(&chs.join("ReliquarySubAffix.json"), warnings, "core"),
    );
    Ok(data)
}

fn avatar_english(root: &Path) -> BTreeMap<u32, String> {
    let mut names = BTreeMap::new();
    let directory = root.join("Avatar");
    let Ok(entries) = std::fs::read_dir(directory) else {
        return names;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        if let Some(value) = read_optional_json(&path) {
            if let (Some(id), Some(name)) = (u32_at(&value, "Id"), string_at(&value, "Name")) {
                names.insert(id, name);
            }
        }
    }
    names
}

fn array_english_by_id(path: &Path) -> BTreeMap<u32, String> {
    array_english_by_field(path, "Id")
}

fn array_english_by_field(path: &Path, field: &str) -> BTreeMap<u32, String> {
    let mut names = BTreeMap::new();
    if let Some(Value::Array(items)) = read_optional_json(path) {
        for value in items {
            if let (Some(id), Some(name)) = (u32_at(&value, field), string_at(&value, "Name")) {
                names.insert(id, name);
            }
        }
    }
    names
}

fn read_gacha(path: &Path, warnings: &mut Vec<CoverageWarning>) -> Vec<RawGachaEvent> {
    let allowed: BTreeSet<u16> = [301, 302, 400, 500].into_iter().collect();
    let mut events = Vec::new();
    for value in read_array(path, warnings, "gacha") {
        let Some(kind) = integer_at(&value, "Type").and_then(|raw| u16::try_from(raw).ok()) else {
            continue;
        };
        if !allowed.contains(&kind) {
            continue;
        }
        let Some(start) = string_at(&value, "From") else {
            warnings.push(CoverageWarning::new(
                "gacha",
                integer_at(&value, "Type").and_then(|raw| u32::try_from(raw).ok()),
                "from",
                "卡池缺少开始时间，已跳过",
            ));
            continue;
        };
        let Some(end) = string_at(&value, "To") else {
            warnings.push(CoverageWarning::new(
                "gacha",
                integer_at(&value, "Type").and_then(|raw| u32::try_from(raw).ok()),
                "to",
                "卡池缺少结束时间，已跳过",
            ));
            continue;
        };
        let Some(name) = string_at(&value, "Name") else {
            continue;
        };
        let Some(version) = string_at(&value, "Version") else {
            continue;
        };
        let order = integer_at(&value, "Order")
            .and_then(|raw| u16::try_from(raw).ok())
            .unwrap_or(0);
        let up_five_stars = id_array(&value, "UpOrangeList");
        if up_five_stars.is_empty() {
            warnings.push(CoverageWarning::new(
                "gacha",
                Some(u32::from(kind)),
                "upFiveStars",
                format!("{version} 第 {order} 期卡池缺少 UP 五星，已跳过"),
            ));
            continue;
        }
        events.push(RawGachaEvent {
            kind,
            version,
            order,
            name,
            start,
            end,
            up_five_stars,
            up_four_stars: id_array(&value, "UpPurpleList"),
        });
    }
    events
}

fn id_array(value: &Value, key: &str) -> Vec<u32> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_i64)
                .filter_map(|raw| u32::try_from(raw).ok())
                .collect()
        })
}

fn load_genshin_db(
    root: &Path,
    warnings: &mut Vec<CoverageWarning>,
) -> Result<SourceData, GenError> {
    let data_root = root.join("src/data");
    let chinese = data_root.join("ChineseSimplified");
    require_dir("genshin-db.src.data.ChineseSimplified", &chinese)?;
    let mut data = SourceData::new(SourceName::GenshinDb);

    let stats = read_optional_json(&data_root.join("stats/characters.json"));
    let weapon_stats = read_optional_json(&data_root.join("stats/weapons.json"));
    let talent_stats = read_optional_json(&data_root.join("stats/talents.json"));
    let enemy_stats = read_optional_json(&data_root.join("stats/enemies.json"));
    let version = |category: &str| {
        read_optional_json(&data_root.join("version").join(format!("{category}.json")))
    };

    load_genshin_characters(
        &chinese,
        &data_root,
        stats.as_ref(),
        talent_stats.as_ref(),
        version("characters"),
        version("talents"),
        version("constellations"),
        warnings,
        &mut data,
    );
    load_genshin_weapons(
        &chinese,
        &data_root,
        weapon_stats.as_ref(),
        version("weapons"),
        warnings,
        &mut data,
    );
    load_genshin_artifacts(
        &chinese,
        &data_root,
        version("artifacts"),
        warnings,
        &mut data,
    );
    load_genshin_materials(
        &chinese,
        &data_root,
        version("materials"),
        warnings,
        &mut data,
    );
    load_genshin_domains(
        &chinese,
        &data_root,
        version("domains"),
        warnings,
        &mut data,
    );
    load_genshin_enemies(
        &chinese,
        &data_root,
        enemy_stats.as_ref(),
        version("enemies"),
        warnings,
        &mut data,
    );
    load_genshin_achievements(&chinese, version("achievements"), warnings, &mut data);
    load_genshin_achievement_groups(&chinese, version("achievementgroups"), warnings, &mut data);
    load_genshin_foods(&chinese, &data_root, version("foods"), warnings, &mut data);
    load_genshin_crafts(&chinese, &data_root, version("crafts"), warnings, &mut data);

    Ok(data)
}

fn category_files(root: &Path, category: &str) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(root.join(category)) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let slug = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        files.push((slug, path));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    files
}

fn english_for(data_root: &Path, category: &str, slug: &str) -> Option<String> {
    let path = data_root
        .join("English")
        .join(category)
        .join(format!("{slug}.json"));
    read_optional_json(&path).and_then(|value| string_at(&value, "name"))
}

fn version_for(map: Option<&Value>, slug: &str) -> Option<String> {
    map.and_then(|value| value.get(slug))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the loader threads the six genshin-db tables it needs without a state struct"
)]
fn load_genshin_characters(
    chinese: &Path,
    data_root: &Path,
    stats: Option<&Value>,
    talent_stats: Option<&Value>,
    versions: Option<Value>,
    talent_versions: Option<Value>,
    constellation_versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    let talents = data_root.join("ChineseSimplified/talents");
    let constellations = data_root.join("ChineseSimplified/constellations");
    for (slug, path) in category_files(chinese, "characters") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "characters", &slug));
        record.set_text("title", string_at(&value, "title"));
        record.set_text("description", string_at(&value, "description"));
        record.set_text(
            "rarity",
            integer_at(&value, "rarity").map(|raw| raw.to_string()),
        );
        record.set_text("element", string_at(&value, "elementType"));
        record.set_text("weaponType", string_at(&value, "weaponType"));
        record.set_text("birthday", string_at(&value, "birthday"));
        record.set_text("affiliation", string_at(&value, "affiliation"));
        record.set_text("region", string_at(&value, "region"));
        record.set_text("constellation", string_at(&value, "constellation"));
        record.set_text("specializedStat", string_at(&value, "substatType"));
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_json("costs", object_at(&value, "costs"));
        record.set_json("genshinStats", stats.and_then(|table| table.get(&slug)));
        if let Some(talent) = read_optional_json(&talents.join(format!("{slug}.json"))) {
            record.set_json("talents", Some(&talent));
            record.set_text(
                "talentVersion",
                version_for(talent_versions.as_ref(), &slug),
            );
        }
        record.set_json(
            "talentStats",
            talent_stats.and_then(|table| table.get(&slug)),
        );
        if let Some(constellation) =
            read_optional_json(&constellations.join(format!("{slug}.json")))
        {
            record.set_json("constellations", Some(&constellation));
            record.set_text(
                "constellationVersion",
                version_for(constellation_versions.as_ref(), &slug),
            );
        }
        if slug == "aether" || slug == "lumine" {
            let mut depots = Map::new();
            for element in ["Anemo", "Geo", "Electro", "Hydro", "Pyro", "Cryo", "Dendro"] {
                let talent_slug = format!("traveler{}", element.to_ascii_lowercase());
                let talents = read_optional_json(&talents.join(format!("{talent_slug}.json")));
                let constellations =
                    read_optional_json(&constellations.join(format!("{talent_slug}.json")));
                let stats = talent_stats.and_then(|table| table.get(&talent_slug));
                if let (Some(talents), Some(constellations)) = (talents, constellations) {
                    let mut depot = Map::new();
                    depot.insert("talents".to_owned(), talents);
                    depot.insert("constellations".to_owned(), constellations);
                    if let Some(stats) = stats {
                        depot.insert("talentStats".to_owned(), stats.clone());
                    }
                    depots.insert(element.to_owned(), Value::Object(depot));
                }
            }
            if !depots.is_empty() {
                record.set_json("travelerDepots", Some(&Value::Object(depots)));
            }
        }
        data.push(Domain::Characters, record);
    }
}

fn load_genshin_weapons(
    chinese: &Path,
    data_root: &Path,
    stats: Option<&Value>,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "weapons") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "weapons", &slug));
        record.set_text("description", string_at(&value, "description"));
        record.set_text(
            "rarity",
            integer_at(&value, "rarity").map(|raw| raw.to_string()),
        );
        record.set_text("weaponType", string_at(&value, "weaponType"));
        record.set_text("secondaryStat", string_at(&value, "mainStatType"));
        record.set_text("secondaryStatText", string_at(&value, "baseStatText"));
        record.set_text("passiveName", string_at(&value, "effectName"));
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        let refinements = refinement_values(&value);
        record.set_json("refinements", refinements.as_ref());
        record.set_json("costs", object_at(&value, "costs"));
        record.set_json("genshinStats", stats.and_then(|table| table.get(&slug)));
        data.push(Domain::Weapons, record);
    }
}

fn refinement_values(value: &Value) -> Option<Value> {
    let mut rows = Map::new();
    for rank in 1..=5 {
        if let Some(item) = object_at(value, &format!("r{rank}")) {
            rows.insert(format!("r{rank}"), item.clone());
        }
    }
    if rows.is_empty() {
        None
    } else {
        Some(Value::Object(rows))
    }
}

fn load_genshin_artifacts(
    chinese: &Path,
    data_root: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "artifacts") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "artifacts", &slug));
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_text("onePieceEffect", string_at(&value, "effect1Pc"));
        record.set_text("twoPieceEffect", string_at(&value, "effect2Pc"));
        record.set_text("fourPieceEffect", string_at(&value, "effect4Pc"));
        record.set_json("rarities", array_at(&value, "rarityList"));
        for slot in ["flower", "plume", "sands", "goblet", "circlet"] {
            if let Some(piece) = object_at(&value, slot) {
                record.set_json(&format!("piece_{slot}"), Some(piece));
            }
        }
        data.push(Domain::ArtifactSets, record);
    }
}

fn load_genshin_materials(
    chinese: &Path,
    data_root: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "materials") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "materials", &slug));
        record.set_text("description", string_at(&value, "description"));
        record.set_text("category", string_at(&value, "category"));
        record.set_text("categoryText", string_at(&value, "typeText"));
        record.set_text(
            "rarity",
            integer_at(&value, "rarity").map(|raw| raw.to_string()),
        );
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_text(
            "dropDomainId",
            integer_at(&value, "dropDomainId").map(|raw| raw.to_string()),
        );
        record.set_text("dropDomainName", string_at(&value, "dropDomainName"));
        record.set_json("sources", array_at(&value, "sources"));
        record.set_json("daysOfWeek", array_at(&value, "daysOfWeek"));
        data.push(Domain::Materials, record);
    }
}

fn load_genshin_domains(
    chinese: &Path,
    _data_root: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "domains") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("description", string_at(&value, "description"));
        record.set_text("domainType", string_at(&value, "domainType"));
        record.set_text("region", string_at(&value, "regionName"));
        record.set_text("entrance", string_at(&value, "entranceName"));
        record.set_text(
            "recommendedLevel",
            integer_at(&value, "recommendedLevel").map(|raw| raw.to_string()),
        );
        record.set_text(
            "unlockRank",
            integer_at(&value, "unlockRank").map(|raw| raw.to_string()),
        );
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_json(
            "recommendedElements",
            array_at(&value, "recommendedElements"),
        );
        record.set_json("daysOfWeek", array_at(&value, "daysOfWeek"));
        record.set_json("disorder", array_at(&value, "disorder"));
        record.set_json("rewards", array_at(&value, "rewardPreview"));
        record.set_json("monsters", array_at(&value, "monsterList"));
        data.push(Domain::Domains, record);
    }
}

fn load_genshin_enemies(
    chinese: &Path,
    data_root: &Path,
    stats: Option<&Value>,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "enemies") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "enemies", &slug));
        record.set_text(
            "monsterId",
            integer_at(&value, "monsterId").map(|raw| raw.to_string()),
        );
        record.set_text("monsterType", string_at(&value, "monsterType"));
        record.set_text("enemyType", string_at(&value, "enemyType"));
        record.set_text("category", string_at(&value, "categoryText"));
        record.set_text("description", string_at(&value, "description"));
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_json("specialNames", array_at(&value, "specialNames"));
        record.set_json("investigation", object_at(&value, "investigation"));
        record.set_json("rewards", array_at(&value, "rewardPreview"));
        record.set_json("genshinStats", stats.and_then(|table| table.get(&slug)));
        data.push(Domain::Enemies, record);
    }
}

fn load_genshin_achievements(
    chinese: &Path,
    versions: Option<Value>,
    warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "achievements") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(ids) = array_at(&value, "id").and_then(Value::as_array) else {
            continue;
        };
        let stage_count = integer_at(&value, "stages").unwrap_or(0);
        let stage_count = u32::try_from(stage_count).unwrap_or(0);
        if ids.is_empty() || ids.len() != stage_count as usize {
            warnings.push(CoverageWarning::new(
                "achievements",
                None,
                "stages",
                format!("成就 {slug} 的 ID 数与阶段数不一致，已跳过"),
            ));
            continue;
        }
        let version = version_for(versions.as_ref(), &slug);
        for stage_number in 1..=stage_count {
            let Some(stage) = object_at(&value, &format!("stage{stage_number}")) else {
                warnings.push(CoverageWarning::new(
                    "achievements",
                    None,
                    "stage",
                    format!("成就 {slug} 缺少第 {stage_number} 阶段，已跳过"),
                ));
                continue;
            };
            let Some(id) = ids
                .get((stage_number - 1) as usize)
                .and_then(Value::as_i64)
                .and_then(|raw| u32::try_from(raw).ok())
            else {
                continue;
            };
            let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
            record.set_text("name", string_at(&value, "name"));
            record.set_text("title", string_at(stage, "title"));
            record.set_text("description", string_at(stage, "description"));
            record.set_text(
                "group",
                integer_at(&value, "achievementGroupId").map(|raw| raw.to_string()),
            );
            record.set_text("groupName", string_at(&value, "achievementGroupName"));
            record.set_text(
                "sortOrder",
                integer_at(&value, "sortOrder").map(|raw| raw.to_string()),
            );
            record.set_text("version", version.clone());
            record.set_text(
                "hidden",
                bool_at(&value, "isHidden").map(|raw| raw.to_string()),
            );
            record.set_text(
                "target",
                integer_at(stage, "progress").map(|raw| raw.to_string()),
            );
            record.set_text("stageNumber", Some(stage_number.to_string()));
            record.set_text("stageCount", Some(stage_count.to_string()));
            record.set_json("stageIds", Some(&Value::Array(ids.clone())));
            record.set_text("iconName", media_icon(&value));
            if let Some(reward) = object_at(stage, "reward") {
                if integer_at(reward, "id") == Some(201) {
                    record.set_text(
                        "reward",
                        integer_at(reward, "count").map(|raw| raw.to_string()),
                    );
                }
            }
            data.push(Domain::Achievements, record);
        }
    }
}

fn load_genshin_achievement_groups(
    chinese: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "achievementgroups") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text(
            "sortOrder",
            integer_at(&value, "sortOrder").map(|raw| raw.to_string()),
        );
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_json("reward", object_at(&value, "reward"));
        data.push(Domain::AchievementGroups, record);
    }
}

fn load_genshin_foods(
    chinese: &Path,
    data_root: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "foods") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "foods", &slug));
        record.set_text("description", string_at(&value, "description"));
        record.set_text("effect", string_at(&value, "effect"));
        record.set_text(
            "rarity",
            integer_at(&value, "rarity").map(|raw| raw.to_string()),
        );
        record.set_text("foodType", string_at(&value, "foodtype"));
        record.set_text("filter", string_at(&value, "filterType"));
        record.set_text("filterText", string_at(&value, "filterText"));
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_json("suspicious", object_at(&value, "suspicious"));
        record.set_json("normal", object_at(&value, "normal"));
        record.set_json("delicious", object_at(&value, "delicious"));
        record.set_json("ingredients", array_at(&value, "ingredients"));
        record.set_json("baseDish", object_at(&value, "baseDish"));
        record.set_json("character", object_at(&value, "character"));
        data.push(Domain::Foods, record);
    }
}

fn load_genshin_crafts(
    chinese: &Path,
    data_root: &Path,
    versions: Option<Value>,
    _warnings: &mut Vec<CoverageWarning>,
    data: &mut SourceData,
) {
    for (slug, path) in category_files(chinese, "crafts") {
        let Some(value) = read_optional_json(&path) else {
            continue;
        };
        let Some(id) = u32_at(&value, "id") else {
            continue;
        };
        let mut record = RawRecord::new(id, SourceName::GenshinDb, path.display().to_string());
        record.set_text("name", string_at(&value, "name"));
        record.set_text("englishName", english_for(data_root, "crafts", &slug));
        record.set_text("filter", string_at(&value, "filterText"));
        record.set_text(
            "sortOrder",
            integer_at(&value, "sortOrder").map(|raw| raw.to_string()),
        );
        record.set_text(
            "unlockRank",
            integer_at(&value, "unlockRank").map(|raw| raw.to_string()),
        );
        record.set_text(
            "resultCount",
            integer_at(&value, "resultCount").map(|raw| raw.to_string()),
        );
        record.set_text(
            "moraCost",
            integer_at(&value, "moraCost").map(|raw| raw.to_string()),
        );
        record.set_text("version", version_for(versions.as_ref(), &slug));
        record.set_text("iconName", media_icon(&value));
        record.set_text("iconUrl", media_url(&value));
        record.set_json("recipe", array_at(&value, "recipe"));
        record.set_json("altRecipes", array_at(&value, "altrecipes"));
        data.push(Domain::Crafts, record);
    }
}

#[cfg(test)]
mod tests {
    use super::is_artifact_acquisition_note;

    #[test]
    fn artifact_acquisition_notes_do_not_override_two_piece_effects() {
        assert!(is_artifact_acquisition_note("还圣奥迹获得"));
        assert!(is_artifact_acquisition_note("  还圣奥迹获得  "));
        assert!(!is_artifact_acquisition_note("攻击力提高18%。"));
        assert!(!is_artifact_acquisition_note(""));
    }
}
