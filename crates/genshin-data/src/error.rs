//! Structured failures raised by the pure game-data layer.
//!
//! Every fallible operation in this crate returns [`DataError`] with a variant
//! that names the failed stage, so callers can match on the specific failure
//! instead of inspecting strings. The type deliberately avoids
//! `Box<dyn Error>`.

use crate::container::DocumentKind;

/// Failure while loading, validating, or encoding one versioned document.
#[derive(Debug, thiserror::Error)]
pub enum DataError {
    /// A raw-deflate stream could not be inflated.
    #[error("raw deflate 数据流无法解压：{source}")]
    InvalidDeflate {
        /// Underlying decoder failure.
        #[source]
        source: std::io::Error,
    },
    /// A document could not be compressed into a raw-deflate stream.
    #[error("文档无法压缩为 raw deflate：{source}")]
    Compression {
        /// Underlying encoder failure.
        #[source]
        source: std::io::Error,
    },
    /// A document is not valid UTF-8 JSON.
    #[error("文档不是有效的 JSON：{source}")]
    InvalidJson {
        /// Underlying parser failure.
        #[source]
        source: serde_json::Error,
    },
    /// A required document field is absent.
    #[error("文档缺少必填字段 `{field}`")]
    MissingField {
        /// Name of the absent field.
        field: String,
    },
    /// A document does not end with a checksum member.
    #[error("文档缺少末尾 SHA-256 校验和")]
    MissingChecksum,
    /// The trailing checksum member is not 64 lowercase hexadecimal digits.
    #[error("文档末尾 SHA-256 校验和格式无效")]
    MalformedChecksum,
    /// The trailing checksum does not match the document bytes.
    #[error("文档 SHA-256 校验失配：期望 {expected}，实际 {actual}")]
    ChecksumMismatch {
        /// Checksum recorded in the document.
        expected: String,
        /// Checksum computed from the document bytes.
        actual: String,
    },
    /// The `format` member names a different document kind.
    #[error("文档格式不匹配：期望 {expected}，实际 `{actual}`")]
    FormatMismatch {
        /// Document kind the caller tried to load.
        expected: DocumentKind,
        /// Format tag recorded in the document.
        actual: String,
    },
    /// The `version` member is not the version this crate understands.
    #[error("{kind} 文档版本不受支持：期望 {expected}，实际 {actual}")]
    UnsupportedVersion {
        /// Document kind whose version was checked.
        kind: DocumentKind,
        /// Version understood by this crate.
        expected: u32,
        /// Version recorded in the document.
        actual: u32,
    },
    /// A closed enum received a value outside its known variants.
    #[error("未知枚举值 `{value}`（{kind}）")]
    UnknownEnumValue {
        /// Enum or field the value belongs to.
        kind: &'static str,
        /// Unrecognized value.
        value: String,
    },
    /// Two entities in one category declare the same internal ID.
    #[error("内部 ID 重复（{kind}）：{id}")]
    DuplicateInternalId {
        /// Category whose primary key collided.
        kind: &'static str,
        /// Duplicated in-game integer ID.
        id: u32,
    },
    /// Two entities in one category declare the same GOOD key alias.
    #[error("GOOD 键重复（{kind}）：`{key}`")]
    DuplicateGoodKey {
        /// Category whose alias collided.
        kind: &'static str,
        /// Duplicated GOOD key.
        key: String,
    },
    /// Two achievements declare the same stage ID.
    #[error("成就阶段 ID 重复：{id}")]
    DuplicateStageId {
        /// Duplicated achievement stage ID.
        id: u32,
    },
    /// Inflated or decoded bytes exceed the accepted document size.
    #[error("文档超过大小上限（{size} 字节，上限 {limit} 字节）")]
    DocumentTooLarge {
        /// Actual document size.
        size: usize,
        /// Maximum accepted size.
        limit: usize,
    },
    /// A level lies outside the range one table documents.
    #[error("{table} 的等级 {level} 超出范围 {min}..={max}")]
    LevelOutOfRange {
        /// Table whose level was checked.
        table: &'static str,
        /// Requested level.
        level: u16,
        /// Lowest documented level.
        min: u16,
        /// Highest documented level.
        max: u16,
    },
    /// A level range starts above its end.
    #[error("等级范围无效：{from} > {to}")]
    InvalidLevelRange {
        /// Requested start level.
        from: u16,
        /// Requested end level.
        to: u16,
    },
    /// A table lacks the requested row or column.
    #[error("{table} 缺少条目 `{key}`")]
    MissingTableEntry {
        /// Table whose lookup failed.
        table: &'static str,
        /// Missing row or column key.
        key: String,
    },
    /// A table carries the same key more than once.
    #[error("{table} 存在重复条目 `{key}`")]
    DuplicateTableEntry {
        /// Table whose key collided.
        table: &'static str,
        /// Duplicated key.
        key: String,
    },
    /// A table has an impossible shape or value.
    #[error("{table} 数据无效：{reason}")]
    InvalidTable {
        /// Table that failed validation.
        table: &'static str,
        /// Human-readable reason.
        reason: String,
    },
    /// A table does not define the requested rarity.
    #[error("{table} 不支持稀有度 {rarity}")]
    UnsupportedRarity {
        /// Table whose rarity was checked.
        table: &'static str,
        /// Requested star count.
        rarity: u8,
    },
}

impl DataError {
    /// Maps one `serde_json` failure, lifting missing fields into their own
    /// variant so callers can distinguish them from malformed JSON.
    pub(crate) fn from_json(source: serde_json::Error) -> Self {
        let message = source.to_string();
        if let Some(field) = message
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split('`').next())
        {
            return Self::MissingField {
                field: field.to_owned(),
            };
        }
        Self::InvalidJson { source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_field_json_error_becomes_missing_field_variant() {
        #[derive(Debug, serde::Deserialize)]
        struct Document {
            version: u32,
        }

        match serde_json::from_slice::<Document>(br#"{"format":"x"}"#) {
            Ok(document) => panic!(
                "expected a missing field, parsed version {}",
                document.version
            ),
            Err(source) => {
                let error = DataError::from_json(source);
                assert!(matches!(error, DataError::MissingField { field } if field == "version"));
            }
        }
    }
}
