//! Field-level merge with the fixed `AnimeGameData > Snap.Metadata > genshin-db`
//! priority and a structured conflict report.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::GenError;
use crate::input::{Domain, FieldValue, RawRecord, SourceBundle, SourceName};

/// One rejected field value recorded by the merge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Conflict {
    /// Domain name.
    pub domain: String,
    /// Internal ID.
    pub id: u32,
    /// Field name.
    pub field: String,
    /// Value kept by the merge.
    pub chosen: String,
    /// Source that supplied the kept value.
    pub chosen_source: String,
    /// Value rejected by the merge.
    pub rejected: String,
    /// Source that supplied the rejected value.
    pub rejected_source: String,
}

/// One record after merging every source.
#[derive(Clone, Debug)]
pub(crate) struct MergedRecord {
    /// Stable internal ID.
    pub id: u32,
    /// Chosen values.
    pub fields: BTreeMap<String, FieldValue>,
    /// Source that supplied each chosen value.
    pub sources: BTreeMap<String, SourceName>,
    /// Source that first introduced the record.
    pub first_source: SourceName,
    /// Origin path of the first record.
    #[expect(dead_code, reason = "kept for diagnostics when a record fails typing")]
    pub origin: String,
}

impl MergedRecord {
    /// Returns the first present field value among the given names.
    pub(crate) fn first<'a>(&'a self, names: &[&str]) -> Option<&'a FieldValue> {
        names.iter().find_map(|name| self.fields.get(*name))
    }

    /// Returns the text of the first present field.
    pub(crate) fn text(&self, names: &[&str]) -> Option<&str> {
        self.first(names).and_then(FieldValue::as_text)
    }

    /// Returns the trimmed text of the first present field.
    pub(crate) fn trimmed(&self, names: &[&str]) -> Option<&str> {
        self.text(names)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    /// Returns the source of the first present field.
    #[cfg(test)]
    pub(crate) fn source_of(&self, names: &[&str]) -> Option<SourceName> {
        names
            .iter()
            .find(|name| self.fields.contains_key(**name))
            .and_then(|name| self.sources.get(*name).copied())
    }

    /// Sets one non-empty text field that an offline enrichment pass added.
    pub(crate) fn set_text(&mut self, name: &str, value: Option<String>) {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            self.fields.insert(name.to_owned(), FieldValue::Text(value));
        }
    }

    /// Returns a numeric field.
    pub(crate) fn number(&self, names: &[&str]) -> Option<f64> {
        self.first(names).and_then(FieldValue::as_f64)
    }

    /// Returns an unsigned integer field.
    pub(crate) fn u32(&self, names: &[&str]) -> Option<u32> {
        self.first(names).and_then(FieldValue::as_u32)
    }

    /// Returns a boolean field.
    pub(crate) fn boolean(&self, names: &[&str]) -> Option<bool> {
        self.first(names).and_then(FieldValue::as_bool)
    }

    /// Returns a structured field.
    pub(crate) fn json(&self, names: &[&str]) -> Option<&serde_json::Value> {
        self.first(names).and_then(FieldValue::as_json)
    }
}

/// The merged records and conflicts of one domain.
#[derive(Clone, Debug)]
pub(crate) struct MergedDomain {
    /// Records sorted by internal ID.
    pub records: Vec<MergedRecord>,
    /// Conflicts found while merging.
    pub conflicts: Vec<Conflict>,
}

/// Merges one domain across every source.
pub(crate) fn merge_domain(
    domain: Domain,
    bundle: &SourceBundle,
) -> Result<MergedDomain, GenError> {
    let mut records: BTreeMap<u32, MergedRecord> = BTreeMap::new();
    let mut conflicts = Vec::new();

    for source in SourceName::ALL {
        let data = bundle
            .data
            .iter()
            .find(|data| data.name == *source)
            .ok_or_else(|| GenError::Invalid(format!("缺少来源 {}", source.label())))?;
        let mut seen = BTreeSet::new();
        for record in data.records(domain) {
            if !seen.insert(record.id) {
                return Err(GenError::DuplicateInternalId {
                    domain: domain.as_str(),
                    source_name: source.label(),
                    id: record.id,
                });
            }
            merge_record(domain, &mut records, &mut conflicts, record);
        }
    }

    Ok(MergedDomain {
        records: records.into_values().collect(),
        conflicts,
    })
}

fn merge_record(
    domain: Domain,
    records: &mut BTreeMap<u32, MergedRecord>,
    conflicts: &mut Vec<Conflict>,
    record: &RawRecord,
) {
    if let Some(existing) = records.get_mut(&record.id) {
        for (field, value) in &record.fields {
            match existing.fields.get(field) {
                None => {
                    existing.fields.insert(field.clone(), value.clone());
                    existing.sources.insert(field.clone(), record.source);
                }
                Some(chosen) if chosen.is_empty() => {
                    existing.fields.insert(field.clone(), value.clone());
                    existing.sources.insert(field.clone(), record.source);
                }
                Some(chosen) if chosen != value => {
                    if !value.is_empty() {
                        conflicts.push(Conflict {
                            domain: domain.as_str().to_owned(),
                            id: record.id,
                            field: field.clone(),
                            chosen: chosen.report_text(),
                            chosen_source: existing
                                .sources
                                .get(field)
                                .copied()
                                .unwrap_or(existing.first_source)
                                .label()
                                .to_owned(),
                            rejected: value.report_text(),
                            rejected_source: record.source.label().to_owned(),
                        });
                    }
                }
                Some(_) => {}
            }
        }
        return;
    }

    let mut fields = BTreeMap::new();
    let mut sources = BTreeMap::new();
    for (field, value) in &record.fields {
        fields.insert(field.clone(), value.clone());
        sources.insert(field.clone(), record.source);
    }
    records.insert(
        record.id,
        MergedRecord {
            id: record.id,
            fields,
            sources,
            first_source: record.source,
            origin: record.origin.clone(),
        },
    );
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::input::{Domain, RawRecord, SourceBundle, SourceData, SourceRef};

    fn record(source: SourceName, name: &str, description: &str) -> RawRecord {
        let mut record = RawRecord::new(42, source, "fixture");
        record.set_text("name", Some(name.to_owned()));
        record.set_text("description", Some(description.to_owned()));
        record
    }

    fn bundle() -> SourceBundle {
        let mut anime = SourceData::new(SourceName::AnimeGameData);
        anime.push(
            Domain::Characters,
            record(SourceName::AnimeGameData, "胡桃", "A"),
        );
        let mut snap = SourceData::new(SourceName::SnapMetadata);
        snap.push(
            Domain::Characters,
            record(SourceName::SnapMetadata, "Hu Tao", "B"),
        );
        let mut genshin = SourceData::new(SourceName::GenshinDb);
        genshin.push(
            Domain::Characters,
            record(SourceName::GenshinDb, "Tao", "C"),
        );
        SourceBundle {
            refs: BTreeMap::from([(
                "animeGameData",
                SourceRef {
                    revision: "x".to_owned(),
                    identifier: "x".to_owned(),
                    commit_time: None,
                },
            )]),
            data: vec![anime, snap, genshin],
            warnings: Vec::new(),
            observation: None,
        }
    }

    #[test]
    fn prefers_anime_and_records_both_rejections() {
        let merged = merge_domain(Domain::Characters, &bundle()).expect("merges");
        let record = &merged.records[0];
        assert_eq!(record.text(&["name"]), Some("胡桃"));
        assert_eq!(record.text(&["description"]), Some("A"));
        assert_eq!(merged.conflicts.len(), 4);
        assert!(
            merged
                .conflicts
                .iter()
                .all(|conflict| conflict.chosen_source == "AnimeGameData")
        );
        assert!(
            merged
                .conflicts
                .iter()
                .any(|conflict| conflict.rejected_source == "Snap.Metadata")
        );
        assert!(
            merged
                .conflicts
                .iter()
                .any(|conflict| conflict.rejected_source == "genshin-db")
        );
    }

    #[test]
    fn fills_missing_fields_from_lower_priority_sources() {
        let mut bundle = bundle();
        bundle.data[0]
            .domains
            .get_mut(&Domain::Characters)
            .expect("anime records")[0]
            .fields
            .remove("description");
        let merged = merge_domain(Domain::Characters, &bundle).expect("merges");
        let record = &merged.records[0];
        assert_eq!(record.text(&["description"]), Some("B"));
        assert_eq!(
            record.source_of(&["description"]),
            Some(SourceName::SnapMetadata)
        );
    }
}
