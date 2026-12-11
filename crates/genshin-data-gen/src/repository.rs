//! Writing and verifying the split data repository.
//!
//! Every domain lives in its own pretty JSON file so a game-version update
//! produces a readable diff. `manifest.json` seals the directory with a SHA-256
//! per file; verification rebuilds the strong typed catalog from those files and
//! re-runs the schema, key, reference, and count gates.

#![expect(
    clippy::collapsible_if,
    clippy::format_push_string,
    clippy::too_many_lines,
    reason = "writer, reader and integrity gates stay in one module so the manifest contract is visible end to end"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use genshin_data::container::GameDataTables;
use genshin_data::entities::{
    Achievement, AchievementGroup, ArtifactSet, Character, Craft, Domain, Enemy, EntityCatalog,
    Food, Material, Weapon,
};
use genshin_data::growth::{
    ArtifactMainStatTable, ArtifactSubStatTable, CharacterCurve, CharacterExperience, EnemyCurve,
    ExtraLevelCostTable, GachaTable, GrowthTable, WeaponCurve, WeaponExperience,
};
use genshin_data::keys::InternalId;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::convert::{Converted, GrowthRulesDocument};
use crate::error::GenError;
use crate::input::{BuildOptions, CoverageWarning, SourceBundle, SourceRef, generated_at};
use crate::merge::Conflict;
use crate::observation::SnapshotProvenance;

/// Format tag of a data repository manifest.
pub(crate) const REPOSITORY_FORMAT: &str = "genshin-go-data-repository";

/// Format version understood by this crate.
pub(crate) const REPOSITORY_VERSION: u32 = 1;

/// One file sealed by the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileEntry {
    /// Repository-relative path with `/` separators.
    path: String,
    /// Lowercase SHA-256 of the file bytes.
    sha256: String,
    /// File size in bytes.
    bytes: usize,
}

/// Root repository manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    /// Format tag.
    format: String,
    /// Format version.
    version: u32,
    /// Game version recorded by the build.
    game_version: String,
    /// Deterministic generation timestamp.
    generated_at: String,
    /// Three upstream sources.
    sources: BTreeMap<String, SourceRef>,
    /// Category and core table counts.
    counts: BTreeMap<String, usize>,
    /// Optional offline observation snapshot provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observation: Option<SnapshotProvenance>,
    /// Every output file except the manifest itself.
    files: Vec<FileEntry>,
}

/// One domain file body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DomainDocument<T> {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Ordered entries.
    entries: Vec<T>,
}

/// `core/curves.json` body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurvesDocument {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Character levels one to one hundred.
    character_curve: CharacterCurve,
    /// Weapon levels one to ninety.
    weapon_curve: WeaponCurve,
    /// Enemy levels one to two hundred.
    enemy_curve: EnemyCurve,
}

/// `core/experience.json` body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExperienceDocument {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Character experience.
    character_experience: CharacterExperience,
    /// Weapon experience per rarity.
    weapon_experience: WeaponExperience,
    /// 95/100 level costs.
    extra_level_costs: ExtraLevelCostTable,
}

/// `core/artifact-tiers.json` body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArtifactTiersDocument {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Main-stat values.
    artifact_main_stats: ArtifactMainStatTable,
    /// Sub-stat roll tiers.
    artifact_sub_stats: ArtifactSubStatTable,
}

/// `core/gacha.json` body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GachaDocument {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Wish pool history.
    gacha_events: GachaTable,
    /// Standard five-star roster.
    standard_five_stars: Vec<InternalId>,
}

/// `core/capture-protocol.json` body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptureDocument {
    /// File schema version.
    schema_version: u32,
    /// Stable domain name.
    domain: String,
    /// Capture mapping tables.
    tables: GameDataTables,
}

/// `reports/conflicts.json` body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConflictsDocument {
    /// Every rejected field value.
    conflicts: Vec<Conflict>,
}

/// `reports/coverage.json` body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoverageDocument {
    /// Every missing field or table warning.
    warnings: Vec<CoverageWarning>,
}

/// Result of one successful build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildReport {
    /// Destination directory.
    pub output: PathBuf,
    /// Game version recorded in the manifest.
    pub game_version: String,
    /// Deterministic generation timestamp.
    pub generated_at: String,
    /// Category and core table counts.
    pub counts: BTreeMap<String, usize>,
    /// Number of rejected field values.
    pub conflicts: usize,
    /// Number of coverage warnings.
    pub warnings: usize,
    /// Number of sealed files.
    pub files: usize,
    /// Icons filled from the observation snapshot.
    pub icons: BTreeMap<String, usize>,
    /// Offline observation snapshot provenance, when one was supplied.
    pub observation: Option<SnapshotProvenance>,
}

/// Result of one successful verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    /// Verified directory.
    pub repository: PathBuf,
    /// Game version recorded in the manifest.
    pub game_version: String,
    /// Category and core table counts.
    pub counts: BTreeMap<String, usize>,
    /// Number of verified files.
    pub files: usize,
}

/// Writes one converted repository and its manifest.
pub(crate) fn write_repository(
    converted: &Converted,
    options: &BuildOptions,
    bundle: &SourceBundle,
) -> Result<BuildReport, GenError> {
    let generated_at = generated_at(options.generated_at.as_deref(), &bundle.refs);
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for domain in crate::input::Domain::ALL {
        let document = match *domain {
            crate::input::Domain::Characters => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.characters.clone(),
            ))?,
            crate::input::Domain::Weapons => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.weapons.clone(),
            ))?,
            crate::input::Domain::ArtifactSets => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.artifact_sets.clone(),
            ))?,
            crate::input::Domain::Materials => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.materials.clone(),
            ))?,
            crate::input::Domain::Domains => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.domains.clone(),
            ))?,
            crate::input::Domain::Enemies => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.enemies.clone(),
            ))?,
            crate::input::Domain::Achievements => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.achievements.clone(),
            ))?,
            crate::input::Domain::AchievementGroups => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.achievement_groups.clone(),
            ))?,
            crate::input::Domain::Foods => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.foods.clone(),
            ))?,
            crate::input::Domain::Crafts => to_bytes(&DomainDocument::new(
                domain.as_str(),
                converted.catalog.crafts.clone(),
            ))?,
        };
        files.insert(format!("locales/zh-CN/{}.json", domain.as_str()), document);
    }

    let growth = &converted.growth;
    files.insert(
        "core/curves.json".to_owned(),
        to_bytes(&CurvesDocument {
            schema_version: 1,
            domain: "curves".to_owned(),
            character_curve: growth.character_curve.clone(),
            weapon_curve: growth.weapon_curve.clone(),
            enemy_curve: growth.enemy_curve.clone(),
        })?,
    );
    files.insert(
        "core/experience.json".to_owned(),
        to_bytes(&ExperienceDocument {
            schema_version: 1,
            domain: "experience".to_owned(),
            character_experience: growth.character_experience.clone(),
            weapon_experience: growth.weapon_experience.clone(),
            extra_level_costs: growth.extra_level_costs.clone(),
        })?,
    );
    files.insert(
        "core/artifact-tiers.json".to_owned(),
        to_bytes(&ArtifactTiersDocument {
            schema_version: 1,
            domain: "artifact-tiers".to_owned(),
            artifact_main_stats: growth.artifact_main_stats.clone(),
            artifact_sub_stats: growth.artifact_sub_stats.clone(),
        })?,
    );
    files.insert(
        "core/gacha.json".to_owned(),
        to_bytes(&GachaDocument {
            schema_version: 1,
            domain: "gacha".to_owned(),
            gacha_events: growth.gacha_events.clone(),
            standard_five_stars: growth.standard_five_stars.clone(),
        })?,
    );
    files.insert(
        "core/growth-rules.json".to_owned(),
        to_bytes(&converted.growth_rules)?,
    );
    files.insert(
        "core/capture-protocol.json".to_owned(),
        to_bytes(&CaptureDocument {
            schema_version: 1,
            domain: "capture-protocol".to_owned(),
            tables: converted.capture.clone(),
        })?,
    );
    files.insert(
        "reports/conflicts.json".to_owned(),
        to_bytes(&ConflictsDocument {
            conflicts: converted.conflicts.clone(),
        })?,
    );
    files.insert(
        "reports/coverage.json".to_owned(),
        to_bytes(&CoverageDocument {
            warnings: converted.warnings.clone(),
        })?,
    );

    let mut counts = BTreeMap::new();
    for domain in crate::input::Domain::ALL {
        counts.insert(
            domain.as_str().to_owned(),
            domain_count(&converted.catalog, *domain),
        );
    }
    counts.insert("gachaEvents".to_owned(), growth.gacha_events.events().len());
    counts.insert(
        "characterCurve".to_owned(),
        growth.character_curve.points().len(),
    );
    counts.insert("weaponCurve".to_owned(), growth.weapon_curve.points().len());
    counts.insert("enemyCurve".to_owned(), growth.enemy_curve.points().len());
    counts.insert(
        "artifactMainStats".to_owned(),
        growth.artifact_main_stats.rows().len(),
    );
    counts.insert(
        "artifactSubStats".to_owned(),
        growth.artifact_sub_stats.rows().len(),
    );
    counts.insert(
        "captureArtifacts".to_owned(),
        converted.capture.artifacts.len(),
    );
    counts.insert("captureSkills".to_owned(), converted.capture.skills.len());

    let mut entries = Vec::with_capacity(files.len());
    for (path, bytes) in &files {
        entries.push(FileEntry {
            path: path.clone(),
            sha256: sha256_hex(bytes),
            bytes: bytes.len(),
        });
    }
    let manifest = Manifest {
        format: REPOSITORY_FORMAT.to_owned(),
        version: REPOSITORY_VERSION,
        game_version: options.game_version.clone(),
        generated_at: generated_at.clone(),
        sources: bundle
            .refs
            .iter()
            .map(|(source, reference)| ((*source).to_owned(), reference.clone()))
            .collect(),
        counts: counts.clone(),
        observation: bundle
            .observation
            .as_ref()
            .map(|snapshot| snapshot.provenance().clone()),
        files: entries,
    };

    prepare_output(&options.output, options.overwrite)?;
    for (path, bytes) in &files {
        write_relative(&options.output, path, bytes)?;
    }
    write_relative(&options.output, "manifest.json", &to_bytes(&manifest)?)?;

    Ok(BuildReport {
        output: options.output.clone(),
        game_version: options.game_version.clone(),
        generated_at,
        counts,
        conflicts: converted.conflicts.len(),
        warnings: converted.warnings.len(),
        files: manifest.files.len(),
        icons: converted.icons.clone(),
        observation: bundle
            .observation
            .as_ref()
            .map(|snapshot| snapshot.provenance().clone()),
    })
}

impl<T> DomainDocument<T> {
    fn new(domain: &str, entries: Vec<T>) -> Self {
        Self {
            schema_version: 1,
            domain: domain.to_owned(),
            entries,
        }
    }
}

fn domain_count(catalog: &EntityCatalog, domain: crate::input::Domain) -> usize {
    match domain {
        crate::input::Domain::Characters => catalog.characters.len(),
        crate::input::Domain::Weapons => catalog.weapons.len(),
        crate::input::Domain::ArtifactSets => catalog.artifact_sets.len(),
        crate::input::Domain::Materials => catalog.materials.len(),
        crate::input::Domain::Domains => catalog.domains.len(),
        crate::input::Domain::Enemies => catalog.enemies.len(),
        crate::input::Domain::Achievements => catalog.achievements.len(),
        crate::input::Domain::AchievementGroups => catalog.achievement_groups.len(),
        crate::input::Domain::Foods => catalog.foods.len(),
        crate::input::Domain::Crafts => catalog.crafts.len(),
    }
}

pub(crate) fn prepare_output(path: &Path, overwrite: bool) -> Result<(), GenError> {
    if path.exists() {
        let empty = std::fs::read_dir(path)
            .map_err(|source| GenError::Io {
                path: path.to_path_buf(),
                source,
            })?
            .next()
            .is_none();
        if !empty {
            if !overwrite {
                return Err(GenError::OutputNotEmpty(path.to_path_buf()));
            }
            std::fs::remove_dir_all(path).map_err(|source| GenError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        }
    }
    std::fs::create_dir_all(path).map_err(|source| GenError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn write_relative(root: &Path, relative: &str, bytes: &[u8]) -> Result<(), GenError> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| GenError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(&path, bytes).map_err(|source| GenError::Io { path, source })
}

fn to_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, GenError> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| GenError::Invalid(format!("无法序列化输出文件：{error}")))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

/// One fully validated repository, shared by `verify` and `pack`.
pub(crate) struct LoadedRepository {
    /// Game version recorded by the manifest.
    pub game_version: String,
    /// Deterministic generation timestamp.
    pub generated_at: String,
    /// Stable joined upstream revisions, used as the pack `sourceRevision`.
    pub source_revision: String,
    /// Strong typed catalog rebuilt from the domain files.
    pub catalog: EntityCatalog,
    /// Capture mapping tables rebuilt from `core/capture-protocol.json`.
    pub capture: GameDataTables,
    /// Verified category and core table counts.
    pub counts: BTreeMap<String, usize>,
    /// Number of sealed files.
    pub files: usize,
}

/// Reads and verifies one data repository.
pub(crate) fn verify_repository(repository: &Path) -> Result<VerifyReport, GenError> {
    let loaded = load_repository(repository)?;
    Ok(VerifyReport {
        repository: repository.to_path_buf(),
        game_version: loaded.game_version,
        counts: loaded.counts,
        files: loaded.files,
    })
}

/// Reads one data repository and rebuilds every typed structure.
pub(crate) fn load_repository(repository: &Path) -> Result<LoadedRepository, GenError> {
    let manifest_path = repository.join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path).map_err(|source| GenError::Io {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| GenError::Manifest(format!("无法解析 manifest.json：{error}")))?;
    if manifest.format != REPOSITORY_FORMAT {
        return Err(GenError::Manifest(format!(
            "格式应为 `{REPOSITORY_FORMAT}`，实际 `{}`",
            manifest.format
        )));
    }
    if manifest.version != REPOSITORY_VERSION {
        return Err(GenError::Manifest(format!(
            "版本应为 {REPOSITORY_VERSION}，实际 {}",
            manifest.version
        )));
    }
    if let Some(observation) = &manifest.observation {
        if observation.fetched_at.trim().is_empty() {
            return Err(GenError::Manifest(
                "observation.fetchedAt 不能为空".to_owned(),
            ));
        }
        if observation.sha256.len() != 64
            || !observation
                .sha256
                .chars()
                .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
        {
            return Err(GenError::Manifest(
                "observation.sha256 必须是小写十六进制 SHA-256".to_owned(),
            ));
        }
    }

    let actual_files = collect_files(repository)?;
    let expected: BTreeSet<String> = manifest
        .files
        .iter()
        .map(|file| file.path.clone())
        .collect();
    for path in &actual_files {
        if !expected.contains(path) {
            return Err(GenError::UnexpectedFile(path.clone()));
        }
    }
    for file in &manifest.files {
        if !is_safe_relative(&file.path) {
            return Err(GenError::Invalid(format!(
                "manifest 包含非法路径 `{}`",
                file.path
            )));
        }
        let path = repository.join(&file.path);
        let bytes = std::fs::read(&path).map_err(|_| GenError::MissingFile(file.path.clone()))?;
        if bytes.len() != file.bytes {
            return Err(GenError::HashMismatch {
                path: file.path.clone(),
                expected: file.bytes.to_string(),
                actual: bytes.len().to_string(),
            });
        }
        let actual = sha256_hex(&bytes);
        if actual != file.sha256 {
            return Err(GenError::HashMismatch {
                path: file.path.clone(),
                expected: file.sha256.clone(),
                actual,
            });
        }
    }

    let characters: Vec<Character> = read_domain(repository, "characters")?;
    let weapons: Vec<Weapon> = read_domain(repository, "weapons")?;
    let artifact_sets: Vec<ArtifactSet> = read_domain(repository, "artifact-sets")?;
    let materials: Vec<Material> = read_domain(repository, "materials")?;
    let domains: Vec<Domain> = read_domain(repository, "domains")?;
    let enemies: Vec<Enemy> = read_domain(repository, "enemies")?;
    let achievements: Vec<Achievement> = read_domain(repository, "achievements")?;
    let achievement_groups: Vec<AchievementGroup> = read_domain(repository, "achievement-groups")?;
    let foods: Vec<Food> = read_domain(repository, "foods")?;
    let crafts: Vec<Craft> = read_domain(repository, "crafts")?;

    let curves: CurvesDocument = read_core(repository, "curves")?;
    let experience: ExperienceDocument = read_core(repository, "experience")?;
    let artifact_tiers: ArtifactTiersDocument = read_core(repository, "artifact-tiers")?;
    let gacha: GachaDocument = read_core(repository, "gacha")?;
    let _rules: GrowthRulesDocument = read_core(repository, "growth-rules")?;
    let capture: CaptureDocument = read_core(repository, "capture-protocol")?;

    let growth_value = serde_json::json!({
        "characterCurve": curves.character_curve,
        "weaponCurve": curves.weapon_curve,
        "enemyCurve": curves.enemy_curve,
        "characterExperience": experience.character_experience,
        "weaponExperience": experience.weapon_experience,
        "extraLevelCosts": experience.extra_level_costs,
        "artifactMainStats": artifact_tiers.artifact_main_stats,
        "artifactSubStats": artifact_tiers.artifact_sub_stats,
        "gachaEvents": gacha.gacha_events,
        "standardFiveStars": gacha.standard_five_stars,
    });
    let growth_text = serde_json::to_string(&growth_value)
        .map_err(|error| GenError::Invalid(format!("无法重建成长表：{error}")))?;
    let growth = GrowthTable::from_json(&growth_text)?;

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

    let mut counts = BTreeMap::new();
    counts.insert("characters".to_owned(), catalog.characters.len());
    counts.insert("weapons".to_owned(), catalog.weapons.len());
    counts.insert("artifact-sets".to_owned(), catalog.artifact_sets.len());
    counts.insert("materials".to_owned(), catalog.materials.len());
    counts.insert("domains".to_owned(), catalog.domains.len());
    counts.insert("enemies".to_owned(), catalog.enemies.len());
    counts.insert("achievements".to_owned(), catalog.achievements.len());
    counts.insert(
        "achievement-groups".to_owned(),
        catalog.achievement_groups.len(),
    );
    counts.insert("foods".to_owned(), catalog.foods.len());
    counts.insert("crafts".to_owned(), catalog.crafts.len());
    counts.insert("gachaEvents".to_owned(), growth.gacha_events.events().len());
    counts.insert(
        "characterCurve".to_owned(),
        growth.character_curve.points().len(),
    );
    counts.insert("weaponCurve".to_owned(), growth.weapon_curve.points().len());
    counts.insert("enemyCurve".to_owned(), growth.enemy_curve.points().len());
    counts.insert(
        "artifactMainStats".to_owned(),
        growth.artifact_main_stats.rows().len(),
    );
    counts.insert(
        "artifactSubStats".to_owned(),
        growth.artifact_sub_stats.rows().len(),
    );
    counts.insert(
        "captureArtifacts".to_owned(),
        capture.tables.artifacts.len(),
    );
    counts.insert("captureSkills".to_owned(), capture.tables.skills.len());

    for (domain, declared) in &manifest.counts {
        let actual = counts
            .get(domain)
            .copied()
            .ok_or_else(|| GenError::CountMismatch {
                domain: domain.clone(),
                declared: *declared,
                actual: 0,
            })?;
        if actual != *declared {
            return Err(GenError::CountMismatch {
                domain: domain.clone(),
                declared: *declared,
                actual,
            });
        }
    }
    validate_thresholds(&catalog, &growth)?;
    validate_required_fields(&catalog)?;
    validate_references(&catalog, &capture.tables)?;

    let source_revision = manifest
        .sources
        .iter()
        .map(|(source, reference)| format!("{source}@{}", reference.revision))
        .collect::<Vec<_>>()
        .join(";");

    Ok(LoadedRepository {
        game_version: manifest.game_version,
        generated_at: manifest.generated_at,
        source_revision,
        catalog,
        capture: capture.tables,
        counts,
        files: manifest.files.len(),
    })
}

fn read_domain<T: DeserializeOwned>(repository: &Path, domain: &str) -> Result<Vec<T>, GenError> {
    let path = format!("locales/zh-CN/{domain}.json");
    let document: DomainDocument<T> = read_json(repository, &path)?;
    if document.domain != domain {
        return Err(GenError::Invalid(format!(
            "{path} 的 domain 为 `{}`，期望 `{domain}`",
            document.domain
        )));
    }
    Ok(document.entries)
}

fn read_core<T: DeserializeOwned>(repository: &Path, name: &str) -> Result<T, GenError> {
    read_json(repository, &format!("core/{name}.json"))
}

fn read_json<T: DeserializeOwned>(repository: &Path, relative: &str) -> Result<T, GenError> {
    let path = repository.join(relative);
    let bytes = std::fs::read(&path).map_err(|source| GenError::Io {
        path: path.clone(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| GenError::Json { path, source })
}

fn collect_files(root: &Path) -> Result<BTreeSet<String>, GenError> {
    let mut files = BTreeSet::new();
    collect_files_in(root, root, &mut files)?;
    Ok(files)
}

fn collect_files_in(
    root: &Path,
    directory: &Path,
    files: &mut BTreeSet<String>,
) -> Result<(), GenError> {
    let entries = std::fs::read_dir(directory).map_err(|source| GenError::Io {
        path: directory.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| GenError::Io {
            path: directory.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_files_in(root, &path, files)?;
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| GenError::Invalid(format!("无法计算相对路径：{}", path.display())))?;
        let relative = relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        if relative == "manifest.json" {
            continue;
        }
        files.insert(relative);
    }
    Ok(())
}

fn is_safe_relative(path: &str) -> bool {
    let path = Path::new(path);
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn validate_thresholds(catalog: &EntityCatalog, growth: &GrowthTable) -> Result<(), GenError> {
    let checks = [
        ("characters", catalog.characters.len()),
        ("weapons", catalog.weapons.len()),
        ("artifact-sets", catalog.artifact_sets.len()),
        ("materials", catalog.materials.len()),
        ("domains", catalog.domains.len()),
        ("enemies", catalog.enemies.len()),
        ("achievements", catalog.achievements.len()),
        ("achievement-groups", catalog.achievement_groups.len()),
        ("foods", catalog.foods.len()),
        ("crafts", catalog.crafts.len()),
    ];
    for (domain, count) in checks {
        if count == 0 {
            return Err(GenError::Invalid(format!("{domain} 分类为空")));
        }
    }
    if growth.character_curve.points().len() != 100 {
        return Err(GenError::Invalid("角色曲线必须覆盖 1–100 级".to_owned()));
    }
    if growth.weapon_curve.points().len() != 90 {
        return Err(GenError::Invalid("武器曲线必须覆盖 1–90 级".to_owned()));
    }
    if growth.enemy_curve.points().len() != 200 {
        return Err(GenError::Invalid("敌人曲线必须覆盖 1–200 级".to_owned()));
    }
    if growth.character_experience.cumulative(100).is_err() {
        return Err(GenError::Invalid("角色经验表必须覆盖 1–100 级".to_owned()));
    }
    if growth
        .weapon_experience
        .curve(genshin_data::entities::Rarity::Five)
        .is_err()
    {
        return Err(GenError::Invalid("武器经验表必须覆盖五个星级".to_owned()));
    }
    if growth.artifact_main_stats.rows().is_empty() || growth.artifact_sub_stats.rows().is_empty() {
        return Err(GenError::Invalid("圣遗物主副词条档位表不能为空".to_owned()));
    }
    if growth.gacha_events.events().is_empty() {
        return Err(GenError::Invalid("祈愿卡池历史不能为空".to_owned()));
    }
    if growth.standard_five_stars.is_empty() {
        return Err(GenError::Invalid("常驻五星表不能为空".to_owned()));
    }
    Ok(())
}

fn validate_required_fields(catalog: &EntityCatalog) -> Result<(), GenError> {
    for character in &catalog.characters {
        require_non_empty("characters", character.id.get(), "name", &character.name)?;
        require_non_empty("characters", character.id.get(), "title", &character.title)?;
    }
    for weapon in &catalog.weapons {
        require_non_empty("weapons", weapon.id.get(), "name", &weapon.name)?;
    }
    for set in &catalog.artifact_sets {
        require_non_empty("artifact-sets", set.id.get(), "name", &set.name)?;
    }
    for material in &catalog.materials {
        require_non_empty("materials", material.id.get(), "name", &material.name)?;
    }
    for domain in &catalog.domains {
        require_non_empty("domains", domain.id.get(), "name", &domain.name)?;
    }
    for enemy in &catalog.enemies {
        require_non_empty("enemies", enemy.id.get(), "name", &enemy.name)?;
    }
    for achievement in &catalog.achievements {
        require_non_empty(
            "achievements",
            achievement.id.get(),
            "name",
            &achievement.name,
        )?;
    }
    for group in &catalog.achievement_groups {
        require_non_empty("achievement-groups", group.id.get(), "name", &group.name)?;
    }
    for food in &catalog.foods {
        require_non_empty("foods", food.id.get(), "name", &food.name)?;
    }
    for craft in &catalog.crafts {
        require_non_empty("crafts", craft.id.get(), "name", &craft.name)?;
    }
    Ok(())
}

fn require_non_empty(
    domain: &'static str,
    id: u32,
    field: &'static str,
    value: &str,
) -> Result<(), GenError> {
    if value.trim().is_empty() {
        Err(GenError::Invalid(format!(
            "{domain} ID {id} 的必填字段 `{field}` 为空"
        )))
    } else {
        Ok(())
    }
}

fn validate_references(catalog: &EntityCatalog, capture: &GameDataTables) -> Result<(), GenError> {
    let material_keys: BTreeSet<&str> = catalog
        .materials
        .iter()
        .map(|material| material.key.as_str())
        .collect();
    let character_ids: BTreeSet<u32> = catalog
        .characters
        .iter()
        .map(|character| character.id.get())
        .collect();
    let group_ids: BTreeSet<u32> = catalog
        .achievement_groups
        .iter()
        .map(|group| group.id.get())
        .collect();
    let enemy_ids: BTreeSet<u32> = catalog.enemies.iter().map(|enemy| enemy.id.get()).collect();
    let food_ids: BTreeSet<u32> = catalog.foods.iter().map(|food| food.id.get()).collect();
    let artifact_keys: BTreeSet<&str> = catalog
        .artifact_sets
        .iter()
        .map(|set| set.key.as_str())
        .collect();

    for character in &catalog.characters {
        for cost in &character.ascension_costs {
            for material in &cost.materials {
                if !material_keys.contains(material.material.as_str()) {
                    return Err(GenError::MissingReference {
                        domain: "characters",
                        id: character.id.get(),
                        field: "ascensionCosts.material",
                        referenced: material.material.as_str().to_owned(),
                    });
                }
            }
        }
        for depot in character.skill_depots() {
            for cost in &depot.talent_costs {
                for material in &cost.materials {
                    if !material_keys.contains(material.material.as_str()) {
                        return Err(GenError::MissingReference {
                            domain: "characters",
                            id: character.id.get(),
                            field: "talentCosts.material",
                            referenced: material.material.as_str().to_owned(),
                        });
                    }
                }
            }
        }
    }
    for weapon in &catalog.weapons {
        for cost in &weapon.ascension_costs {
            for material in &cost.materials {
                if !material_keys.contains(material.material.as_str()) {
                    return Err(GenError::MissingReference {
                        domain: "weapons",
                        id: weapon.id.get(),
                        field: "ascensionCosts.material",
                        referenced: material.material.as_str().to_owned(),
                    });
                }
            }
        }
    }
    for achievement in &catalog.achievements {
        if !group_ids.contains(&achievement.group.get()) {
            return Err(GenError::MissingReference {
                domain: "achievements",
                id: achievement.id.get(),
                field: "group",
                referenced: achievement.group.to_string(),
            });
        }
    }
    for domain in &catalog.domains {
        for monster in &domain.monsters {
            if !enemy_ids.contains(&monster.id.get()) {
                return Err(GenError::MissingReference {
                    domain: "domains",
                    id: domain.id.get(),
                    field: "monsters",
                    referenced: monster.id.to_string(),
                });
            }
        }
    }
    for food in &catalog.foods {
        if let Some(character) = &food.character {
            if !character_ids.contains(&character.id.get()) {
                return Err(GenError::MissingReference {
                    domain: "foods",
                    id: food.id.get(),
                    field: "character",
                    referenced: character.id.to_string(),
                });
            }
        }
        if let Some(base) = &food.base_dish {
            if !food_ids.contains(&base.id.get()) {
                return Err(GenError::MissingReference {
                    domain: "foods",
                    id: food.id.get(),
                    field: "baseDish",
                    referenced: base.id.to_string(),
                });
            }
        }
    }
    for row in capture.artifacts.values() {
        if !artifact_keys.contains(row.set.as_str()) {
            return Err(GenError::MissingReference {
                domain: "capture-protocol",
                id: 0,
                field: "artifacts.set",
                referenced: row.set.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_reject_traversal() {
        assert!(is_safe_relative("core/curves.json"));
        assert!(!is_safe_relative("../secret.json"));
        assert!(!is_safe_relative("C:/secret.json"));
        assert!(!is_safe_relative("/secret.json"));
    }

    #[test]
    fn hashes_are_lowercase_hex() {
        let hash = sha256_hex(b"abc");
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|character| character.is_ascii_hexdigit()));
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
