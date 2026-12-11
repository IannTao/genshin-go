//! Structured failures of the offline data generator.
//!
//! Every failure names the exact stage and path (or the two colliding records)
//! so a failed nightly run can be diagnosed without reading the source.

use std::path::PathBuf;

use genshin_data::error::DataError;

/// One failure raised while building or verifying a data repository.
#[derive(Debug, thiserror::Error)]
pub enum GenError {
    /// A file or directory could not be read.
    #[error("读取 {path} 失败：{source}")]
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying filesystem failure.
        #[source]
        source: std::io::Error,
    },
    /// A JSON document is malformed.
    #[error("解析 {path} 的 JSON 失败：{source}")]
    Json {
        /// Path that failed.
        path: PathBuf,
        /// Underlying parser failure.
        #[source]
        source: serde_json::Error,
    },
    /// A required upstream directory is absent.
    #[error("缺少上游目录：{kind}（{path}）")]
    MissingInput {
        /// Human-readable source kind.
        kind: &'static str,
        /// Expected directory.
        path: PathBuf,
    },
    /// The output directory already holds files and `--overwrite` was absent.
    #[error("输出目录已存在且非空：{0}（使用 --overwrite 覆盖）")]
    OutputNotEmpty(PathBuf),
    /// Two entities in one domain derive the same GOOD key.
    #[error(
        "GOOD 键碰撞（{domain}）：`{key}` 同时来自 {first_source}（ID {first_id}）与 {second_source}（ID {second_id}）；建议：{suggestion}"
    )]
    GoodKeyCollision {
        /// Domain whose keys collided.
        domain: &'static str,
        /// Colliding key.
        key: String,
        /// First record source.
        first_source: String,
        /// First record internal ID.
        first_id: u32,
        /// Second record source.
        second_source: String,
        /// Second record internal ID.
        second_id: u32,
        /// Actionable remedy shown after the two records.
        suggestion: String,
    },
    /// A field required to build a typed entity is missing from every source.
    #[error("上游字段缺失：{domain} ID {id} 的 `{field}` 在三个来源中均不存在")]
    MissingField {
        /// Domain of the record.
        domain: &'static str,
        /// Internal ID of the record.
        id: u32,
        /// Missing field.
        field: &'static str,
    },
    /// Two records in one source share the same internal ID.
    #[error("上游内部 ID 重复（{domain}，{source_name}）：{id}")]
    DuplicateInternalId {
        /// Domain of the record.
        domain: &'static str,
        /// Source that contains the duplicate.
        source_name: &'static str,
        /// Duplicated internal ID.
        id: u32,
    },
    /// The typed schema rejected generated data.
    #[error("生成数据未通过 Schema 校验：{source}")]
    Schema {
        /// Underlying schema failure.
        #[source]
        source: DataError,
    },
    /// A manifest is missing, malformed, or names an unsupported format.
    #[error("manifest 无效：{0}")]
    Manifest(String),
    /// A data repository file is absent.
    #[error("数据仓库缺少文件：{0}")]
    MissingFile(String),
    /// A data repository contains a file not listed in the manifest.
    #[error("数据仓库存在未登记文件：{0}")]
    UnexpectedFile(String),
    /// A file hash or size does not match the manifest.
    #[error("文件校验失败：{path}（期望 {expected}，实际 {actual}）")]
    HashMismatch {
        /// Repository-relative path.
        path: String,
        /// Expected digest or size.
        expected: String,
        /// Actual digest or size.
        actual: String,
    },
    /// A manifest count does not match the parsed domain.
    #[error("条目计数不一致：{domain} 声明 {declared}，实际 {actual}")]
    CountMismatch {
        /// Domain name.
        domain: String,
        /// Count declared by the manifest.
        declared: usize,
        /// Count parsed from the domain file.
        actual: usize,
    },
    /// A typed reference points at an internal ID that is not present.
    #[error("引用不存在：{domain} ID {id} 的 {field} 指向 `{referenced}`")]
    MissingReference {
        /// Domain that owns the reference.
        domain: &'static str,
        /// Owner internal ID.
        id: u32,
        /// Reference field.
        field: &'static str,
        /// Missing referenced value.
        referenced: String,
    },
    /// The observation snapshot is malformed or inconsistent.
    #[error("观测枢快照无效：{0}")]
    Observation(String),
    /// An icon URL is not HTTPS or not on the official host whitelist.
    #[error("图标 URL 未通过白名单校验（{domain} `{name}`）：{url}（{reason}）")]
    IconUrlRejected {
        /// Domain or source that supplied the URL.
        domain: &'static str,
        /// Entity name or snapshot row name.
        name: String,
        /// Rejected URL.
        url: String,
        /// Why the URL was rejected.
        reason: String,
    },
    /// A packed document is malformed or fails its verification gate.
    #[error("打包产物校验失败：{0}")]
    Pack(String),
    /// A packed document cannot be produced from the loaded repository.
    #[error("无法生成打包产物：{0}")]
    PackEncode(String),
    /// The command line is not understood.
    #[error("命令行参数无效：{0}")]
    Usage(String),
    /// A generic repository integrity failure.
    #[error("数据仓库校验失败：{0}")]
    Invalid(String),
}

impl From<DataError> for GenError {
    fn from(source: DataError) -> Self {
        Self::Schema { source }
    }
}
