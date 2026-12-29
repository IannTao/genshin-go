//! Versioned client distribution artifacts derived from a verified repository.
//!
//! `pack` trims the repository down to the two client-facing documents and
//! reuses [`genshin_data::container`] for the compact JSON, trailing SHA-256,
//! and raw-deflate layout. `verify_pack` re-reads the four artifacts, proves a
//! byte-for-byte deflate round trip, parses both documents into their strong
//! types, and applies per-category minimum gates.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use genshin_data::container::{
    DocumentMeta, GameDataTable, GamePack, deflate_document, inflate_document,
};
use genshin_data::entities::EntityCatalog;
use genshin_data::error::DataError;

use crate::error::GenError;
use crate::repository::{load_repository, prepare_output, sha256_hex};

/// Published plain file name of the game resource pack.
pub(crate) const ENCYCLOPEDIA_FILE: &str = "encyclopedia-v3.json";
/// Published raw-deflate baseline of the game resource pack.
pub(crate) const ENCYCLOPEDIA_DEFLATE_FILE: &str = "encyclopedia-v3.json.deflate";
/// Published plain file name of the game data table.
pub(crate) const GAME_DATA_FILE: &str = "game-data-v2.json";
/// Published raw-deflate baseline of the game data table.
pub(crate) const GAME_DATA_DEFLATE_FILE: &str = "game-data-v2.json.deflate";

/// Options controlling one pack run.
#[derive(Clone, Debug)]
pub struct PackOptions {
    /// Verified data repository directory.
    pub repository: PathBuf,
    /// Destination directory for the four artifacts.
    pub output: PathBuf,
    /// Whether a non-empty destination may be replaced.
    pub overwrite: bool,
}

/// One written pack artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackArtifact {
    /// File size in bytes.
    pub bytes: usize,
    /// Lowercase SHA-256 of the written bytes.
    pub sha256: String,
}

/// Result of one successful pack run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackReport {
    /// Destination directory.
    pub output: PathBuf,
    /// Game version embedded in both documents.
    pub game_version: String,
    /// Written artifacts keyed by file name.
    pub files: BTreeMap<String, PackArtifact>,
}

/// Result of one successful artifact verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackVerifyReport {
    /// Verified directory.
    pub output: PathBuf,
    /// Game version read from both documents.
    pub game_version: String,
    /// Number of verified artifacts.
    pub files: usize,
    /// Category and mapping-table counts.
    pub counts: BTreeMap<String, usize>,
}

/// Minimum counts applied to a fixture-sized pack.
const MINIMUMS: &[(&str, usize)] = &[
    ("characters", 1),
    ("weapons", 1),
    ("artifact-sets", 1),
    ("materials", 1),
    ("domains", 1),
    ("enemies", 1),
    ("achievements", 1),
    ("achievement-groups", 1),
    ("foods", 1),
    ("crafts", 1),
];

/// Minimum counts applied with `--release-minimums`.
const RELEASE_MINIMUMS: &[(&str, usize)] = &[
    ("characters", 100),
    ("weapons", 200),
    ("artifact-sets", 50),
    ("materials", 700),
    ("domains", 200),
    ("enemies", 250),
    ("achievements", 1_200),
    ("achievement-groups", 50),
    ("foods", 300),
    ("crafts", 200),
];

/// Minimum game-data table counts applied to a fixture-sized pack.
const TABLE_MINIMUMS: &[(&str, usize)] = &[
    ("captureCharacters", 1),
    ("captureSkills", 1),
    ("captureWeapons", 1),
    ("artifacts", 1),
    ("mainProps", 1),
    ("subAffixes", 1),
    ("tableMaterials", 1),
];

/// Minimum game-data table counts applied with `--release-minimums`.
const RELEASE_TABLE_MINIMUMS: &[(&str, usize)] = &[
    ("captureCharacters", 100),
    // 7.2 has 123 released characters and 366 captured skill IDs (normal
    // attack, skill, burst per character, with shared Traveler rows). 500 was
    // a pre-7.2 estimate above the real release surface.
    ("captureSkills", 300),
    ("captureWeapons", 200),
    ("artifacts", 1_000),
    ("mainProps", 8),
    ("subAffixes", 10),
    ("tableMaterials", 700),
];

/// Packs one verified repository into the four client artifacts.
pub fn pack(options: &PackOptions) -> Result<PackReport, GenError> {
    let loaded = load_repository(&options.repository)?;
    let meta = DocumentMeta {
        game_version: loaded.game_version.clone(),
        source_revision: loaded.source_revision.clone(),
        generated_at: loaded.generated_at.clone(),
    };
    let encyclopedia = GamePack::new(meta.clone(), loaded.catalog)
        .to_bytes()
        .map_err(|error| encode_error(ENCYCLOPEDIA_FILE, &error))?;
    let table = GameDataTable::new(meta, loaded.capture)
        .to_bytes()
        .map_err(|error| encode_error(GAME_DATA_FILE, &error))?;
    let documents = [(ENCYCLOPEDIA_FILE, encyclopedia), (GAME_DATA_FILE, table)];

    prepare_output(&options.output, options.overwrite)?;
    let mut files = BTreeMap::new();
    for (name, plain) in documents {
        let deflated = deflate_document(&plain).map_err(|error| encode_error(name, &error))?;
        let deflate_name = format!("{name}.deflate");
        for (file, bytes) in [(name, &plain), (deflate_name.as_str(), &deflated)] {
            write_artifact(&options.output, file, bytes)?;
            files.insert(
                file.to_owned(),
                PackArtifact {
                    bytes: bytes.len(),
                    sha256: sha256_hex(bytes),
                },
            );
        }
    }

    verify_pack(&options.output, false)?;
    Ok(PackReport {
        output: options.output.clone(),
        game_version: loaded.game_version,
        files,
    })
}

/// Verifies the four client artifacts without reading the repository.
pub fn verify_pack(output: &Path, release_minimums: bool) -> Result<PackVerifyReport, GenError> {
    let encyclopedia = read_artifact(output, ENCYCLOPEDIA_FILE)?;
    let encyclopedia_deflate = read_artifact(output, ENCYCLOPEDIA_DEFLATE_FILE)?;
    let game_data = read_artifact(output, GAME_DATA_FILE)?;
    let game_data_deflate = read_artifact(output, GAME_DATA_DEFLATE_FILE)?;

    verify_round_trip(ENCYCLOPEDIA_FILE, &encyclopedia, &encyclopedia_deflate)?;
    verify_round_trip(GAME_DATA_FILE, &game_data, &game_data_deflate)?;

    let pack = GamePack::<EntityCatalog>::from_bytes(&encyclopedia)
        .map_err(|error| decode_error(ENCYCLOPEDIA_FILE, &error))?;
    GamePack::<EntityCatalog>::from_deflated_bytes(&encyclopedia_deflate)
        .map_err(|error| decode_error(ENCYCLOPEDIA_DEFLATE_FILE, &error))?;
    let table = GameDataTable::from_bytes(&game_data)
        .map_err(|error| decode_error(GAME_DATA_FILE, &error))?;
    GameDataTable::from_deflated_bytes(&game_data_deflate)
        .map_err(|error| decode_error(GAME_DATA_DEFLATE_FILE, &error))?;

    let catalog = pack.body();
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

    let tables = table.tables();
    counts.insert("captureCharacters".to_owned(), tables.characters.len());
    counts.insert("captureSkills".to_owned(), tables.skills.len());
    counts.insert("captureWeapons".to_owned(), tables.weapons.len());
    counts.insert("artifacts".to_owned(), tables.artifacts.len());
    counts.insert("mainProps".to_owned(), tables.main_props.len());
    counts.insert("subAffixes".to_owned(), tables.sub_affixes.len());
    counts.insert("tableMaterials".to_owned(), tables.materials.len());

    let (minimums, table_minimums) = if release_minimums {
        (RELEASE_MINIMUMS, RELEASE_TABLE_MINIMUMS)
    } else {
        (MINIMUMS, TABLE_MINIMUMS)
    };
    for (key, minimum) in minimums.iter().chain(table_minimums.iter()) {
        let actual = counts.get(*key).copied().unwrap_or(0);
        if actual < *minimum {
            return Err(GenError::Pack(format!(
                "`{key}` 仅 {actual} 条，少于最低 {minimum} 条"
            )));
        }
    }
    if release_minimums {
        validate_release_capabilities(catalog)?;
    }
    if catalog.growth_table.is_none() {
        return Err(GenError::Pack(
            "encyclopedia-v3.json 缺少 growthTable".to_owned(),
        ));
    }
    if pack.meta().game_version != table.meta().game_version {
        return Err(GenError::Pack(format!(
            "两个文档的 gameVersion 不一致：{} / {}",
            pack.meta().game_version,
            table.meta().game_version
        )));
    }

    Ok(PackVerifyReport {
        output: output.to_path_buf(),
        game_version: pack.meta().game_version.clone(),
        files: 4,
        counts,
    })
}

/// Proves that the deflate baseline inflates to the exact plain bytes.
fn verify_round_trip(name: &str, plain: &[u8], deflated: &[u8]) -> Result<(), GenError> {
    let inflated = inflate_document(deflated)
        .map_err(|error| decode_error(&format!("{name}.deflate"), &error))?;
    if inflated != plain {
        return Err(GenError::Pack(format!(
            "{name}.deflate 解压后与 {name} 不是逐字节一致（{} / {} 字节）",
            inflated.len(),
            plain.len()
        )));
    }
    Ok(())
}

fn read_artifact(root: &Path, name: &str) -> Result<Vec<u8>, GenError> {
    let path = root.join(name);
    std::fs::read(&path).map_err(|source| GenError::Io { path, source })
}

fn write_artifact(root: &Path, name: &str, bytes: &[u8]) -> Result<(), GenError> {
    let path = root.join(name);
    std::fs::write(&path, bytes).map_err(|source| GenError::Io { path, source })
}

fn validate_release_capabilities(catalog: &EntityCatalog) -> Result<(), GenError> {
    catalog.validate_ability_icons().map_err(|error| {
        GenError::Pack(format!(
            "encyclopedia-v3.json 缺少发布必需图标字段：{error}"
        ))
    })
}

fn encode_error(name: &str, error: &DataError) -> GenError {
    GenError::PackEncode(format!("{name}：{error}"))
}

fn decode_error(name: &str, error: &DataError) -> GenError {
    GenError::Pack(format!("{name}：{error}"))
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture construction and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use genshin_data::container::GamePack;
    use genshin_data::entities::CharacterDepots;

    fn bundled_catalog() -> EntityCatalog {
        let bytes = include_bytes!("../../../assets/encyclopedia-v3.json");
        GamePack::<EntityCatalog>::from_bytes(bytes)
            .expect("bundled encyclopedia pack parses")
            .into_body()
    }

    fn single_character_mut(catalog: &mut EntityCatalog) -> &mut genshin_data::entities::Character {
        catalog
            .characters
            .iter_mut()
            .find(|character| matches!(character.skill_depots, CharacterDepots::Single(_)))
            .expect("a single-depot character")
    }

    #[test]
    fn release_capabilities_require_ability_icons_and_gacha_icon_names() {
        let catalog = bundled_catalog();
        validate_release_capabilities(&catalog).expect("bundled pack passes release capabilities");

        let mut without_gacha = catalog.clone();
        single_character_mut(&mut without_gacha)
            .gacha_icon_name
            .clear();
        let error = validate_release_capabilities(&without_gacha)
            .expect_err("missing gachaIconName must fail");
        assert!(error.to_string().contains("gachaIconName"), "{error}");

        let mut without_skill = catalog.clone();
        if let CharacterDepots::Single(depot) =
            &mut single_character_mut(&mut without_skill).skill_depots
        {
            depot.normal_attack.icon_name.clear();
        }
        let error = validate_release_capabilities(&without_skill)
            .expect_err("missing combat skill iconName must fail");
        assert!(
            error.to_string().contains("normalAttack.iconName"),
            "{error}"
        );

        let mut without_passive = catalog.clone();
        if let CharacterDepots::Single(depot) =
            &mut single_character_mut(&mut without_passive).skill_depots
        {
            depot.passives[0].icon_name.clear();
        }
        let error = validate_release_capabilities(&without_passive)
            .expect_err("missing passive iconName must fail");
        assert!(
            error.to_string().contains("passives[0].iconName"),
            "{error}"
        );

        let mut without_constellation = catalog;
        if let CharacterDepots::Single(depot) =
            &mut single_character_mut(&mut without_constellation).skill_depots
        {
            depot.constellations[0].icon_name.clear();
        }
        let error = validate_release_capabilities(&without_constellation)
            .expect_err("missing constellation iconName must fail");
        assert!(
            error.to_string().contains("constellations[1].iconName"),
            "{error}"
        );
    }
}
