//! Field-number-agnostic packet recognition.
//!
//! Each decrypted command is parsed as a generic protobuf message. The matcher
//! groups length-delimited fields, parses each group as a candidate record type,
//! and accepts a group only when enough structurally valid entries remain. No
//! command ID, outer field number, or byte offset is assumed.

use std::collections::BTreeMap;

use auto_artifactarium::r#gen::protos::{AvatarInfo, Item, Unk};
use protobuf::{Message, UnknownValueRef};

/// Minimum parsed item entries before a field is treated as an item list.
const MIN_ITEMS: usize = 10;
/// Minimum items carrying weapon or reliquary data.
const MIN_GEAR: usize = 5;
/// Minimum parsed character entries before a field is treated as a roster.
const MIN_CHARACTERS: usize = 4;
/// Minimum characters with a non-empty property table.
const MIN_CHARACTER_PROPS: usize = 2;
/// Minimum parsed achievement records before a field is treated as a list.
const MIN_ACHIEVEMENTS: usize = 5;
/// Achievement IDs are five-digit numbers in the playable range.
const MIN_ACHIEVEMENT_ID: u64 = 80_000;
const MAX_ACHIEVEMENT_ID: u64 = 100_000;
/// Valid completion timestamps (2017-07-14 through 2100-01-01 UTC).
const MIN_TIMESTAMP: u64 = 1_500_000_000;
const MAX_TIMESTAMP: u64 = 4_102_444_800;

/// One structurally recognized data batch.
pub(super) enum Batch {
    Items(Vec<Item>),
    Characters(Vec<AvatarInfo>),
    Achievements(Vec<u32>),
}

/// Classifies one decrypted command body, if it carries recognizable data.
pub(super) fn classify(data: &[u8]) -> Option<Batch> {
    if let Some(ids) = achievements(data) {
        return Some(Batch::Achievements(ids));
    }
    let characters = characters(data);
    if let Some(items) = items(data)
        && characters.is_none()
    {
        return Some(Batch::Items(items));
    }
    characters.map(Batch::Characters)
}

fn items(data: &[u8]) -> Option<Vec<Item>> {
    let items =
        find_best_field::<Item>(data, MIN_ITEMS, |item| item.item_id != 0 && item.guid != 0)?;
    let gear = items.iter().filter(|item| is_gear(item)).count();
    (gear >= MIN_GEAR).then_some(items)
}

fn is_gear(item: &Item) -> bool {
    item.has_equip() && (item.equip().has_weapon() || item.equip().has_reliquary())
}

fn characters(data: &[u8]) -> Option<Vec<AvatarInfo>> {
    let characters = find_best_field::<AvatarInfo>(data, MIN_CHARACTERS, |character| {
        character.avatar_id != 0 && character.guid != 0
    })?;
    let with_properties = characters
        .iter()
        .filter(|character| !character.prop_map.is_empty())
        .count();
    (with_properties >= MIN_CHARACTER_PROPS).then_some(characters)
}

fn find_best_field<T: Message>(
    data: &[u8],
    minimum: usize,
    accept: impl Fn(&T) -> bool,
) -> Option<Vec<T>> {
    let outer = Unk::parse_from_bytes(data).ok()?;
    let fields = length_delimited_fields(&outer);
    let mut best = None;
    for blobs in fields.into_values() {
        if blobs.len() < minimum {
            continue;
        }
        let parsed: Vec<T> = blobs
            .iter()
            .filter_map(|blob| T::parse_from_bytes(blob).ok())
            .filter(|value| accept(value))
            .collect();
        if parsed.len() >= minimum
            && best
                .as_ref()
                .is_none_or(|current: &Vec<T>| parsed.len() > current.len())
        {
            best = Some(parsed);
        }
    }
    best
}

fn achievements(data: &[u8]) -> Option<Vec<u32>> {
    let outer = Unk::parse_from_bytes(data).ok()?;
    let fields = length_delimited_fields(&outer);
    let mut best = None;
    for blobs in fields.into_values() {
        if blobs.len() < MIN_ACHIEVEMENTS {
            continue;
        }
        let records: Vec<BTreeMap<u32, u64>> = blobs
            .iter()
            .filter_map(|blob| parse_varint_record(blob))
            .collect();
        if records.len() < MIN_ACHIEVEMENTS {
            continue;
        }
        let Some(id_tag) = infer_tag(&records, MIN_ACHIEVEMENTS, |value| {
            (MIN_ACHIEVEMENT_ID..MAX_ACHIEVEMENT_ID).contains(&value)
        }) else {
            continue;
        };
        // A complete list with no completed entries has no timestamp field at
        // all. Keep it classifiable so callers can confirm the category
        // arrived and apply the "complete empty list" rule.
        let timestamp_tag = infer_tag(&records, 1, |value| {
            (MIN_TIMESTAMP..=MAX_TIMESTAMP).contains(&value)
        });
        let mut all_ids = Vec::new();
        let mut completed = Vec::new();
        for record in &records {
            let Some(&id) = record.get(&id_tag) else {
                continue;
            };
            let Ok(id) = u32::try_from(id) else {
                continue;
            };
            all_ids.push(id);
            if let Some(timestamp_tag) = timestamp_tag
                && record
                    .get(&timestamp_tag)
                    .is_some_and(|timestamp| (MIN_TIMESTAMP..=MAX_TIMESTAMP).contains(timestamp))
            {
                completed.push(id);
            }
        }
        all_ids.sort_unstable();
        all_ids.dedup();
        // A real achievement notification has a unique ID on nearly every entry.
        if all_ids.len() * 5 < records.len() * 4 {
            continue;
        }
        completed.sort_unstable();
        completed.dedup();
        if best
            .as_ref()
            .is_none_or(|(count, _)| records.len() > *count)
        {
            best = Some((records.len(), completed));
        }
    }
    best.map(|(_, ids)| ids)
}

fn length_delimited_fields<'a>(message: &'a Unk) -> BTreeMap<u32, Vec<&'a [u8]>> {
    let mut fields: BTreeMap<u32, Vec<&'a [u8]>> = BTreeMap::new();
    for (tag, value) in message.unknown_fields() {
        if let UnknownValueRef::LengthDelimited(bytes) = value {
            fields.entry(tag).or_default().push(bytes);
        }
    }
    fields
}

fn parse_varint_record(bytes: &[u8]) -> Option<BTreeMap<u32, u64>> {
    let record = Unk::parse_from_bytes(bytes).ok()?;
    let mut values = BTreeMap::new();
    for (tag, value) in record.unknown_fields() {
        let UnknownValueRef::Varint(value) = value else {
            return None;
        };
        values.insert(tag, value);
    }
    (!values.is_empty()).then_some(values)
}

fn infer_tag(
    records: &[BTreeMap<u32, u64>],
    minimum: usize,
    in_range: impl Fn(u64) -> bool,
) -> Option<u32> {
    let mut counts = BTreeMap::<u32, usize>::new();
    for record in records {
        for (&tag, &value) in record {
            if in_range(value) {
                *counts.entry(tag).or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count >= minimum)
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .map(|(tag, _)| tag)
}
