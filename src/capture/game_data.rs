//! Self-hosted game data tables used to translate captured game IDs.
//!
//! The launcher downloads a compact per-version subset generated from the
//! upstream capture catalog, validates it, and caches it with a TTL. A valid
//! cache is reused during the TTL window; failed or invalid downloads keep the
//! previous cache and never prevent the launcher from starting. A bundled copy
//! of the same subset backs the very first offline run.

use crate::local_db::{AppDataDir, atomic_write};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    future::Future,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const DATA_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/game-data/game-data.json";
const BUNDLED: &str = include_str!("../../assets/game-data.json");
const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_DOCUMENT_BYTES: u64 = 8 * 1024 * 1024;
const FORMAT: &str = "genshin-go-game-data";
const SCHEMA_VERSION: u32 = 1;
const MINIMUMS: Counts = Counts {
    weapons: 200,
    artifacts: 3_000,
    affixes: 200,
    characters: 100,
    skills: 100,
};

/// Loaded tables together with the source and any visible fallback warning.
pub(crate) struct Loaded {
    pub(crate) data: GameData,
    pub(crate) source: Source,
    pub(crate) warning: Option<String>,
}

/// Where the active game data tables came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Downloaded,
    Cache,
    Bundled,
    Local,
}

/// Compact per-version mapping tables for the built-in capture pipeline.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GameData {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) source_revision: String,
    pub(crate) game_version: String,
    pub(crate) counts: Counts,
    pub(crate) weapons: BTreeMap<u32, Weapon>,
    pub(crate) artifacts: BTreeMap<u32, Artifact>,
    pub(crate) affixes: BTreeMap<u32, Affix>,
    pub(crate) characters: BTreeMap<u32, Character>,
    pub(crate) skills: BTreeMap<u32, SkillType>,
}

/// Declared table sizes, checked against the actual catalog on load.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Counts {
    pub(crate) weapons: usize,
    pub(crate) artifacts: usize,
    pub(crate) affixes: usize,
    pub(crate) characters: usize,
    pub(crate) skills: usize,
}

/// One category's declared size, minimum size, and actual catalog size.
struct TableSpec {
    label: &'static str,
    declared: usize,
    actual: usize,
    minimum: usize,
}

impl TableSpec {
    const fn new(label: &'static str, minimum: usize, declared: usize, actual: usize) -> Self {
        Self {
            label,
            declared,
            actual,
            minimum,
        }
    }
}

/// One weapon mapping.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Weapon {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) rarity: u8,
}

/// One artifact item mapping.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    pub(crate) set: String,
    pub(crate) set_name: String,
    pub(crate) slot: Slot,
    pub(crate) rarity: u8,
}

/// GOOD artifact slot names.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Slot {
    Flower,
    Plume,
    Sands,
    Goblet,
    Circlet,
}

impl Slot {
    /// Returns the GOOD slot key.
    pub(crate) const fn good_name(self) -> &'static str {
        match self {
            Self::Flower => "flower",
            Self::Plume => "plume",
            Self::Sands => "sands",
            Self::Goblet => "goblet",
            Self::Circlet => "circlet",
        }
    }
}

/// One artifact substat affix mapping.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Affix {
    pub(crate) property: String,
    pub(crate) value: f64,
}

impl Affix {
    /// Reports whether the GOOD property is displayed as a percentage.
    #[cfg(test)]
    pub(crate) fn is_percentage(&self) -> bool {
        self.property.ends_with('_')
    }
}

/// One playable character mapping.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Character {
    pub(crate) key: String,
    pub(crate) name: String,
}

/// Talent category inferred from a skill ID.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SkillType {
    Auto,
    Skill,
    Burst,
}

impl GameData {
    /// Loads the tables, refreshing an expired cache and falling back at every step.
    pub(crate) async fn load(app_data: &AppDataDir) -> Loaded {
        if let Some(path) = local_override() {
            return load_local(&path);
        }
        load_with(
            &app_data.game_data_path(),
            data_url(),
            unix_now(),
            fetch_url,
        )
        .await
    }

    /// Returns a resolver that records missing IDs for visible warnings.
    pub(crate) fn resolver(&self) -> Resolver<'_> {
        Resolver {
            data: self,
            missing: Missing::default(),
        }
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let data: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("游戏数据表格式无效：{error}"))?;
        data.validate()?;
        Ok(data)
    }

    fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!("游戏数据表格式不受支持：{}", self.format));
        }
        if self.version != SCHEMA_VERSION {
            return Err(format!(
                "游戏数据表版本不受支持：{}（期望 {SCHEMA_VERSION}）",
                self.version
            ));
        }
        if self.source_revision.trim().is_empty() {
            return Err("游戏数据表缺少来源版本标记".into());
        }
        if self.game_version.trim().is_empty() {
            return Err("游戏数据表缺少游戏版本标记".into());
        }
        self.validate_counts()?;
        self.validate_minimums()?;
        for (id, weapon) in &self.weapons {
            if weapon.key.trim().is_empty() || weapon.name.trim().is_empty() {
                return Err(format!("游戏数据表武器映射无效：ID {id}"));
            }
            if !(1..=5).contains(&weapon.rarity) {
                return Err(format!("游戏数据表武器稀有度无效：ID {id}"));
            }
        }
        for (id, artifact) in &self.artifacts {
            if artifact.set.trim().is_empty() || artifact.set_name.trim().is_empty() {
                return Err(format!("游戏数据表圣遗物映射无效：ID {id}"));
            }
            if !(1..=5).contains(&artifact.rarity) {
                return Err(format!("游戏数据表圣遗物稀有度无效：ID {id}"));
            }
        }
        for (id, affix) in &self.affixes {
            if affix.property.trim().is_empty() || !affix.value.is_finite() {
                return Err(format!("游戏数据表词条映射无效：ID {id}"));
            }
        }
        for (id, character) in &self.characters {
            if character.key.trim().is_empty() || character.name.trim().is_empty() {
                return Err(format!("游戏数据表角色映射无效：ID {id}"));
            }
        }
        Ok(())
    }

    fn validate_counts(&self) -> Result<(), String> {
        for table in self.tables() {
            if table.declared != table.actual {
                return Err(format!(
                    "游戏数据表目录不完整：{}计数 {} 与实际 {} 不符",
                    table.label, table.declared, table.actual
                ));
            }
        }
        Ok(())
    }

    fn validate_minimums(&self) -> Result<(), String> {
        for table in self.tables() {
            if table.actual < table.minimum {
                return Err(format!(
                    "游戏数据表目录不完整：{}仅 {} 项，少于最低 {} 项",
                    table.label, table.actual, table.minimum
                ));
            }
        }
        Ok(())
    }

    fn tables(&self) -> [TableSpec; 5] {
        [
            TableSpec::new(
                "武器",
                MINIMUMS.weapons,
                self.counts.weapons,
                self.weapons.len(),
            ),
            TableSpec::new(
                "圣遗物",
                MINIMUMS.artifacts,
                self.counts.artifacts,
                self.artifacts.len(),
            ),
            TableSpec::new(
                "词条",
                MINIMUMS.affixes,
                self.counts.affixes,
                self.affixes.len(),
            ),
            TableSpec::new(
                "角色",
                MINIMUMS.characters,
                self.counts.characters,
                self.characters.len(),
            ),
            TableSpec::new(
                "技能",
                MINIMUMS.skills,
                self.counts.skills,
                self.skills.len(),
            ),
        ]
    }

    fn empty() -> Self {
        Self {
            format: FORMAT.into(),
            version: SCHEMA_VERSION,
            source_revision: "bundled-unavailable".into(),
            game_version: "bundled-unavailable".into(),
            counts: Counts {
                weapons: 0,
                artifacts: 0,
                affixes: 0,
                characters: 0,
                skills: 0,
            },
            weapons: BTreeMap::new(),
            artifacts: BTreeMap::new(),
            affixes: BTreeMap::new(),
            characters: BTreeMap::new(),
            skills: BTreeMap::new(),
        }
    }
}

/// Resolves captured IDs and records every missing mapping for visible warnings.
pub(crate) struct Resolver<'a> {
    data: &'a GameData,
    missing: Missing,
}

impl<'a> Resolver<'a> {
    pub(crate) fn weapon(&mut self, id: u32) -> Option<&'a Weapon> {
        lookup(&self.data.weapons, &mut self.missing.weapons, id)
    }

    pub(crate) fn artifact(&mut self, id: u32) -> Option<&'a Artifact> {
        lookup(&self.data.artifacts, &mut self.missing.artifacts, id)
    }

    pub(crate) fn affix(&mut self, id: u32) -> Option<&'a Affix> {
        lookup(&self.data.affixes, &mut self.missing.affixes, id)
    }

    pub(crate) fn character(&mut self, id: u32) -> Option<&'a Character> {
        lookup(&self.data.characters, &mut self.missing.characters, id)
    }

    pub(crate) fn skill(&mut self, id: u32) -> Option<&'a SkillType> {
        lookup(&self.data.skills, &mut self.missing.skills, id)
    }

    /// Returns one Chinese warning per category with missing IDs, deduplicated.
    pub(crate) fn warnings(&self) -> Vec<String> {
        [
            ("武器", &self.missing.weapons),
            ("圣遗物", &self.missing.artifacts),
            ("词条", &self.missing.affixes),
            ("角色", &self.missing.characters),
            ("技能", &self.missing.skills),
        ]
        .into_iter()
        .filter_map(|(label, ids)| warning(label, ids))
        .collect()
    }
}

#[derive(Debug, Default)]
struct Missing {
    weapons: BTreeSet<u32>,
    artifacts: BTreeSet<u32>,
    affixes: BTreeSet<u32>,
    characters: BTreeSet<u32>,
    skills: BTreeSet<u32>,
}

fn lookup<'a, T>(
    table: &'a BTreeMap<u32, T>,
    missing: &mut BTreeSet<u32>,
    id: u32,
) -> Option<&'a T> {
    let result = table.get(&id);
    if result.is_none() {
        missing.insert(id);
    }
    result
}

fn warning(label: &str, ids: &BTreeSet<u32>) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let shown = ids
        .iter()
        .take(10)
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join("、");
    let total = if ids.len() > 10 {
        format!("（共 {} 项）", ids.len())
    } else {
        String::new()
    };
    Some(format!(
        "游戏数据表缺少{label}映射：{shown}{total}。本次同步已跳过这些条目，请更新游戏数据表。"
    ))
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    fetched_at: u64,
    data: GameData,
}

async fn load_with<F, Fut>(cache_path: &Path, url: String, now: u64, fetch: F) -> Loaded
where
    F: FnOnce(String) -> Fut,
    Fut: Future<Output = Result<Vec<u8>, String>>,
{
    let cache_result = read_cache(cache_path);
    let cache_error = cache_result.as_ref().err().cloned();
    let cached = cache_result.ok().flatten();
    let mut fallback = None;
    if let Some(cached) = cached {
        let CacheFile { fetched_at, data } = cached;
        if now >= fetched_at && now - fetched_at < CACHE_TTL_SECS {
            return Loaded {
                data,
                source: Source::Cache,
                warning: None,
            };
        }
        fallback = Some(data);
    }

    match fetch(url).await.and_then(|bytes| GameData::parse(&bytes)) {
        Ok(data) => {
            let warning = write_cache(cache_path, now, &data)
                .err()
                .map(|error| format!("游戏数据表已更新，但写入本地缓存失败：{error}"));
            Loaded {
                data,
                source: Source::Downloaded,
                warning,
            }
        }
        Err(error) => {
            let message = match cache_error {
                Some(cache_error) => {
                    format!("无法更新游戏数据表：{error}；本地缓存不可用：{cache_error}")
                }
                None => format!("无法更新游戏数据表：{error}"),
            };
            fallback_or_bundled(fallback, &message)
        }
    }
}

fn load_local(path: &Path) -> Loaded {
    match fs::read(path)
        .map_err(|error| format!("读取游戏数据表失败：{error}"))
        .and_then(|bytes| GameData::parse(&bytes))
    {
        Ok(data) => Loaded {
            data,
            source: Source::Local,
            warning: None,
        },
        Err(error) => fallback_or_bundled(None, &format!("自定义游戏数据表不可用：{error}")),
    }
}

fn fallback_or_bundled(fallback: Option<GameData>, message: &str) -> Loaded {
    if let Some(data) = fallback {
        return Loaded {
            data,
            source: Source::Cache,
            warning: Some(format!("{message}；已继续使用本地缓存")),
        };
    }
    match GameData::parse(BUNDLED.as_bytes()) {
        Ok(data) => Loaded {
            data,
            source: Source::Bundled,
            warning: Some(format!("{message}；已使用内置基础映射")),
        },
        Err(error) => Loaded {
            data: GameData::empty(),
            source: Source::Bundled,
            warning: Some(format!("{message}；内置基础映射不可用：{error}")),
        },
    }
}

fn read_cache(path: &Path) -> Result<Option<CacheFile>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取本地游戏数据缓存失败：{error}")),
    };
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err("本地游戏数据缓存超过大小限制".into());
    }
    let cache: CacheFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("本地游戏数据缓存格式无效：{error}"))?;
    if cache.fetched_at == 0 {
        return Err("本地游戏数据缓存缺少下载时间".into());
    }
    cache
        .data
        .validate()
        .map_err(|error| format!("本地游戏数据缓存无效：{error}"))?;
    Ok(Some(cache))
}

fn write_cache(path: &Path, fetched_at: u64, data: &GameData) -> Result<(), String> {
    let cache = CacheFile {
        fetched_at,
        data: data.clone(),
    };
    let bytes =
        serde_json::to_vec(&cache).map_err(|error| format!("序列化游戏数据缓存失败：{error}"))?;
    atomic_write(path, &bytes)
}

fn data_url() -> String {
    std::env::var("GENSHIN_GO_GAME_DATA_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DATA_URL.to_owned())
}

fn local_override() -> Option<PathBuf> {
    std::env::var_os("GENSHIN_GO_GAME_DATA").map(PathBuf::from)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(target_os = "windows")]
async fn fetch_url(url: String) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt as _;

    let client = reqwest::Client::builder()
        .user_agent("Genshin-Go")
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| format!("创建游戏数据下载客户端失败：{error}"))?;
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("下载游戏数据表失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("游戏数据表下载返回 {status}"));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_DOCUMENT_BYTES)
    {
        return Err("游戏数据表超过大小限制".into());
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("读取游戏数据表失败：{error}"))?;
        if bytes.len() as u64 + chunk.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err("游戏数据表超过大小限制".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(not(target_os = "windows"))]
async fn fetch_url(_url: String) -> Result<Vec<u8>, String> {
    Err("当前平台不支持下载游戏数据表".into())
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
