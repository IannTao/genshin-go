//! Versioned document containers for the game resource pack and game data table.
//!
//! Both documents share one wire layout: a compact UTF-8 JSON object whose last
//! member is `checksum`, the lowercase SHA-256 of every preceding byte plus the
//! object's closing brace. Loading runs raw-deflate inflation, parsing, format
//! and version validation, and finally the trailing checksum comparison, so
//! every stage reports its own [`DataError`] variant.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::DataError;

/// Format tag of the game resource pack document.
pub const PACK_FORMAT: &str = "genshin-go-encyclopedia";

/// Game resource pack format version understood by this crate.
pub const PACK_VERSION: u32 = 3;

/// Format tag of the game data table document.
pub const GAME_DATA_FORMAT: &str = "genshin-go-game-data";

/// Game data table format version understood by this crate.
pub const GAME_DATA_VERSION: u32 = 2;

/// Largest accepted document after inflation, in bytes.
pub const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;

/// Prefix of the trailing checksum member, including the separating comma.
const CHECKSUM_MARKER: &[u8] = b",\"checksum\":\"";

/// Length of a lowercase hexadecimal SHA-256 digest.
const CHECKSUM_HEX_BYTES: usize = 64;

/// Kind of versioned document named by the `format` member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentKind {
    /// Game resource pack published as `encyclopedia-v3.json`.
    Pack,
    /// Capture mapping table published as `game-data-v2.json`.
    GameData,
}

impl DocumentKind {
    /// Returns the format tag written to the document.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Pack => PACK_FORMAT,
            Self::GameData => GAME_DATA_FORMAT,
        }
    }

    /// Returns the format version understood by this crate.
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::Pack => PACK_VERSION,
            Self::GameData => GAME_DATA_VERSION,
        }
    }

    /// Resolves one format tag into its document kind.
    pub fn from_tag(tag: &str) -> Result<Self, DataError> {
        match tag {
            PACK_FORMAT => Ok(Self::Pack),
            GAME_DATA_FORMAT => Ok(Self::GameData),
            other => Err(DataError::UnknownEnumValue {
                kind: "documentFormat",
                value: other.to_owned(),
            }),
        }
    }
}

impl fmt::Display for DocumentKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.tag())
    }
}

/// Provenance metadata shared by both versioned documents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMeta {
    /// Game version the document was generated for.
    pub game_version: String,
    /// Upstream source revision the document was generated from.
    pub source_revision: String,
    /// RFC 3339 generation timestamp.
    pub generated_at: String,
}

/// Strongly typed game resource pack document (`encyclopedia-v3`).
///
/// `B` is the pack body: every section the caller models. It must serialize as
/// a JSON object because the envelope flattens its members beside `format`,
/// `version`, and the provenance metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct GamePack<B> {
    meta: DocumentMeta,
    body: B,
}

impl<B> GamePack<B> {
    /// Wraps one pack body with its provenance metadata.
    #[must_use]
    pub fn new(meta: DocumentMeta, body: B) -> Self {
        Self { meta, body }
    }

    /// Returns the pack provenance metadata.
    #[must_use]
    pub const fn meta(&self) -> &DocumentMeta {
        &self.meta
    }

    /// Returns the pack body.
    #[must_use]
    pub const fn body(&self) -> &B {
        &self.body
    }

    /// Consumes the pack and returns its body.
    #[must_use]
    pub fn into_body(self) -> B {
        self.body
    }
}

impl<B: Serialize> GamePack<B> {
    /// Serializes the pack into its compact UTF-8 JSON document.
    pub fn to_bytes(&self) -> Result<Vec<u8>, DataError> {
        encode(DocumentKind::Pack, &self.meta, &self.body)
    }

    /// Serializes and compresses the pack with raw deflate.
    pub fn to_deflated_bytes(&self) -> Result<Vec<u8>, DataError> {
        deflate(&self.to_bytes()?)
    }
}

impl<B: DeserializeOwned> GamePack<B> {
    /// Parses one plain JSON pack document, verifying format, version, and
    /// trailing checksum.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DataError> {
        let (meta, body) = decode(DocumentKind::Pack, bytes)?;
        Ok(Self { meta, body })
    }

    /// Inflates and parses one raw-deflate pack document.
    pub fn from_deflated_bytes(blob: &[u8]) -> Result<Self, DataError> {
        Self::from_bytes(&inflate(blob)?)
    }
}

/// Strongly typed game data table document (`game-data-v2`).
#[derive(Clone, Debug, PartialEq)]
pub struct GameDataTable {
    meta: DocumentMeta,
    tables: GameDataTables,
}

impl GameDataTable {
    /// Wraps one set of capture mapping tables with its provenance metadata.
    #[must_use]
    pub fn new(meta: DocumentMeta, tables: GameDataTables) -> Self {
        Self { meta, tables }
    }

    /// Returns the table document provenance metadata.
    #[must_use]
    pub const fn meta(&self) -> &DocumentMeta {
        &self.meta
    }

    /// Returns the capture mapping tables.
    #[must_use]
    pub const fn tables(&self) -> &GameDataTables {
        &self.tables
    }

    /// Returns the capture mapping tables for in-place adjustments.
    #[must_use]
    pub fn tables_mut(&mut self) -> &mut GameDataTables {
        &mut self.tables
    }

    /// Consumes the document and returns its capture mapping tables.
    #[must_use]
    pub fn into_tables(self) -> GameDataTables {
        self.tables
    }

    /// Serializes the table document into its compact UTF-8 JSON document.
    pub fn to_bytes(&self) -> Result<Vec<u8>, DataError> {
        encode(DocumentKind::GameData, &self.meta, &self.tables)
    }

    /// Serializes and compresses the table document with raw deflate.
    pub fn to_deflated_bytes(&self) -> Result<Vec<u8>, DataError> {
        deflate(&self.to_bytes()?)
    }

    /// Parses one plain JSON table document, verifying format, version, and
    /// trailing checksum.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DataError> {
        let (meta, tables) = decode(DocumentKind::GameData, bytes)?;
        Ok(Self { meta, tables })
    }

    /// Inflates and parses one raw-deflate table document.
    pub fn from_deflated_bytes(blob: &[u8]) -> Result<Self, DataError> {
        Self::from_bytes(&inflate(blob)?)
    }
}

/// Capture mapping tables carried by the game data table document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDataTables {
    /// Character ID to GOOD key and localized name.
    pub characters: BTreeMap<TableId, CharacterRow>,
    /// Skill ID to its talent category.
    pub skills: BTreeMap<TableId, SkillKind>,
    /// Weapon item ID to GOOD key, name, and rarity.
    pub weapons: BTreeMap<TableId, WeaponRow>,
    /// Artifact item ID to set key, set name, slot, and rarity.
    pub artifacts: BTreeMap<TableId, ArtifactRow>,
    /// Artifact main-stat property ID to GOOD stat key.
    pub main_props: BTreeMap<TableId, String>,
    /// Artifact sub-stat roll ID to GOOD property and value.
    pub sub_affixes: BTreeMap<TableId, SubAffixRow>,
    /// Material item ID to GOOD material key.
    pub materials: BTreeMap<TableId, String>,
}

/// In-game integer ID used as a key in one capture mapping table.
///
/// It serializes as a decimal string because JSON object keys are text, but
/// stays an integer in Rust so callers never parse or format IDs by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableId(u32);

impl TableId {
    /// Wraps one in-game integer ID.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the underlying integer ID.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl From<u32> for TableId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<TableId> for u32 {
    fn from(value: TableId) -> Self {
        value.0
    }
}

impl fmt::Display for TableId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl Serialize for TableId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for TableId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct IdVisitor;

        impl serde::de::Visitor<'_> for IdVisitor {
            type Value = TableId;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a decimal in-game ID string")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<TableId, E> {
                value
                    .parse::<u32>()
                    .map(TableId)
                    .map_err(|error| E::custom(format!("invalid in-game ID `{value}`: {error}")))
            }
        }

        deserializer.deserialize_str(IdVisitor)
    }
}

/// One character mapping row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterRow {
    /// GOOD character key.
    pub key: String,
    /// Simplified Chinese character name.
    pub name: String,
}

/// One weapon mapping row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponRow {
    /// GOOD weapon key.
    pub key: String,
    /// Simplified Chinese weapon name.
    pub name: String,
    /// Weapon rarity in stars.
    pub rarity: u8,
}

/// One artifact mapping row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRow {
    /// GOOD artifact set key.
    pub set: String,
    /// Simplified Chinese artifact set name.
    pub set_name: String,
    /// GOOD equipment slot key.
    pub slot: String,
    /// Artifact rarity in stars.
    pub rarity: u8,
}

/// One artifact sub-stat roll row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubAffixRow {
    /// GOOD stat key the roll modifies.
    pub property: String,
    /// Roll value in the game's raw units: a fractional share for percentage
    /// stats (`0.0117`) and flat points otherwise (`23.9`).
    pub value: f64,
}

/// Talent category one skill ID belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillKind {
    /// Normal attack.
    Auto,
    /// Elemental skill.
    Skill,
    /// Elemental burst.
    Burst,
}

/// Document envelope shared by both concrete containers.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload<B> {
    format: String,
    version: u32,
    #[serde(flatten)]
    meta: DocumentMeta,
    #[serde(flatten)]
    body: B,
}

/// Serializes one body into a sealed document.
fn encode<B: Serialize>(
    kind: DocumentKind,
    meta: &DocumentMeta,
    body: &B,
) -> Result<Vec<u8>, DataError> {
    let payload = Payload {
        format: kind.tag().to_owned(),
        version: kind.version(),
        meta: meta.clone(),
        body,
    };
    let mut document = serde_json::to_vec(&payload).map_err(DataError::from_json)?;
    debug_assert_eq!(document.last(), Some(&b'}'), "a document is a JSON object");
    let checksum = checksum_hex(&document);
    document.pop();
    document.extend_from_slice(CHECKSUM_MARKER);
    document.extend_from_slice(checksum.as_bytes());
    document.extend_from_slice(b"\"}");
    if document.len() > MAX_DOCUMENT_BYTES {
        return Err(DataError::DocumentTooLarge {
            size: document.len(),
            limit: MAX_DOCUMENT_BYTES,
        });
    }
    Ok(document)
}

/// Parses one sealed document, validating format, version, and checksum.
fn decode<B: DeserializeOwned>(
    kind: DocumentKind,
    bytes: &[u8],
) -> Result<(DocumentMeta, B), DataError> {
    let document = trim_trailing_newlines(bytes);
    if document.len() > MAX_DOCUMENT_BYTES {
        return Err(DataError::DocumentTooLarge {
            size: document.len(),
            limit: MAX_DOCUMENT_BYTES,
        });
    }
    let (payload, expected) = split_checksum(document)?;
    let parsed: Payload<B> = serde_json::from_slice(&payload).map_err(DataError::from_json)?;
    let actual_kind = DocumentKind::from_tag(&parsed.format)?;
    if actual_kind != kind {
        return Err(DataError::FormatMismatch {
            expected: kind,
            actual: parsed.format,
        });
    }
    if parsed.version != kind.version() {
        return Err(DataError::UnsupportedVersion {
            kind,
            expected: kind.version(),
            actual: parsed.version,
        });
    }
    let actual = checksum_hex(&payload);
    if actual != expected {
        return Err(DataError::ChecksumMismatch {
            expected: expected.to_owned(),
            actual,
        });
    }
    Ok((parsed.meta, parsed.body))
}

/// Splits the trailing checksum member from one document.
fn split_checksum(bytes: &[u8]) -> Result<(Vec<u8>, &str), DataError> {
    if !bytes.ends_with(b"\"}") {
        return Err(DataError::MissingChecksum);
    }
    let index = bytes
        .windows(CHECKSUM_MARKER.len())
        .rposition(|window| window == CHECKSUM_MARKER)
        .ok_or(DataError::MissingChecksum)?;
    let start = index + CHECKSUM_MARKER.len();
    let end = bytes.len() - 2;
    let checksum = bytes.get(start..end).ok_or(DataError::MalformedChecksum)?;
    if checksum.len() != CHECKSUM_HEX_BYTES
        || !checksum
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
    {
        return Err(DataError::MalformedChecksum);
    }
    let mut payload = bytes[..index].to_vec();
    payload.push(b'}');
    let checksum = std::str::from_utf8(checksum).map_err(|_| DataError::MalformedChecksum)?;
    Ok((payload, checksum))
}

/// Removes trailing CR/LF bytes so checked-in documents can end with a newline.
fn trim_trailing_newlines(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'\r' | b'\n') {
        end -= 1;
    }
    &bytes[..end]
}

/// Inflates one raw-deflate document under the published size limit.
///
/// Callers that must prove a byte-for-byte plain/deflate round trip use this
/// instead of re-serializing a parsed document.
pub fn inflate_document(blob: &[u8]) -> Result<Vec<u8>, DataError> {
    inflate(blob)
}

/// Compresses one plain document into a raw-deflate stream.
pub fn deflate_document(document: &[u8]) -> Result<Vec<u8>, DataError> {
    deflate(document)
}

/// Inflates one raw-deflate document under the size limit.
fn inflate(blob: &[u8]) -> Result<Vec<u8>, DataError> {
    let mut output = Vec::new();
    let mut decoder = flate2::read::DeflateDecoder::new(blob).take(MAX_DOCUMENT_BYTES as u64 + 1);
    decoder
        .read_to_end(&mut output)
        .map_err(|source| DataError::InvalidDeflate { source })?;
    if output.len() > MAX_DOCUMENT_BYTES {
        return Err(DataError::DocumentTooLarge {
            size: output.len(),
            limit: MAX_DOCUMENT_BYTES,
        });
    }
    Ok(output)
}

/// Compresses one document into a raw-deflate stream.
fn deflate(document: &[u8]) -> Result<Vec<u8>, DataError> {
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(document)
        .map_err(|source| DataError::Compression { source })?;
    encoder
        .finish()
        .map_err(|source| DataError::Compression { source })
}

/// Returns the lowercase hexadecimal SHA-256 digest of `bytes`.
#[must_use]
pub fn checksum_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(CHECKSUM_HEX_BYTES);
    for byte in digest {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests;
