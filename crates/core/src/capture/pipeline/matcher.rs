//! Field-number-agnostic packet recognition.
//!
//! Each decrypted command is parsed as a generic protobuf message. The matcher
//! groups length-delimited fields, parses each group as a candidate record type,
//! and accepts a group only when enough structurally valid entries remain. No
//! command ID, outer field number, or byte offset is assumed.

use std::collections::BTreeMap;

use auto_artifactarium::{
    r#gen::protos::{AvatarInfo, Item, equip::Detail as EquipDetail, item::Detail as ItemDetail},
    wire::{self, Field, Value},
};
use prost::Message;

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
/// A complete list carries the whole achievement catalog. Update and full-list
/// notifications share the same record shape, so the entry count is the only
/// reliable signal that separates them. The current catalog has nearly two
/// thousand entries, while an update batch is tiny.
pub(super) const MIN_COMPLETE_ACHIEVEMENTS: usize = 500;
/// Achievement IDs are five-digit numbers in the playable range.
const MIN_ACHIEVEMENT_ID: u64 = 80_000;
const MAX_ACHIEVEMENT_ID: u64 = 100_000;
/// Valid completion timestamps (2017-07-14 through 2100-01-01 UTC).
const MIN_TIMESTAMP: u64 = 1_500_000_000;
const MAX_TIMESTAMP: u64 = 4_102_444_800;
/// Highest achievement status (`STATUS_REWARD_TAKEN`).
const MAX_ACHIEVEMENT_STATUS: u64 = 3;
/// First status that counts as completed (`STATUS_FINISHED`).
const FINISHED_ACHIEVEMENT_STATUS: u64 = 2;

/// Completed achievement IDs from one structurally recognized batch.
///
/// A complete list carries the catalog and status entries, so absent IDs are
/// authoritative. Partial updates only carry newly completed IDs and must
/// never revoke existing marks.
pub(super) struct AchievementBatch {
    pub completed: Vec<u32>,
    pub complete: bool,
}

/// One structurally recognized data batch.
pub(super) enum Batch {
    Items(Vec<Item>),
    Characters(Vec<AvatarInfo>),
    Achievements(AchievementBatch),
    PlayerProps(PlayerProperties),
}

/// Currency properties extracted from `PlayerDataNotify.prop_map`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PlayerProperties {
    /// `PROP_PLAYER_HCOIN` (10015), displayed as 原石.
    pub primogem: Option<i64>,
}

/// `PROP_PLAYER_HCOIN` carries the account's current Primogem balance.
const PROP_PLAYER_HCOIN: u32 = 10_015;
/// Player property keys observed in `PlayerDataNotify.prop_map`.
const MIN_PLAYER_PROPS: usize = 3;
const PLAYER_PROP_RANGE: std::ops::RangeInclusive<u32> = 10_000..=10_100;

/// Classifies one decrypted command body, if it carries recognizable data.
pub(super) fn classify(data: &[u8]) -> Option<Batch> {
    if let Some(props) = player_properties(data) {
        return Some(Batch::PlayerProps(props));
    }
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

/// Recognizes a `PlayerDataNotify` property map without relying on the outer
/// field number. A real notification carries many player properties; only
/// entries keyed inside the player-property range with a numeric `PropValue`
/// payload are counted, and the map must contain `PROP_PLAYER_HCOIN`.
fn player_properties(data: &[u8]) -> Option<PlayerProperties> {
    let fields = wire::fields(data).ok()?;
    let groups = length_delimited_fields(&fields);
    let mut best: Option<(usize, PlayerProperties)> = None;
    for blobs in groups.into_values() {
        if blobs.len() < MIN_PLAYER_PROPS {
            continue;
        }
        let mut count = 0_usize;
        let mut primogem = None;
        for blob in blobs {
            let Some((key, value)) = parse_prop_entry(blob) else {
                continue;
            };
            if !PLAYER_PROP_RANGE.contains(&key) {
                continue;
            }
            count += 1;
            if key == PROP_PLAYER_HCOIN {
                primogem = Some(value);
            }
        }
        if count < MIN_PLAYER_PROPS || primogem.is_none() {
            continue;
        }
        let props = PlayerProperties { primogem };
        if best.as_ref().is_none_or(|(current, _)| count > *current) {
            best = Some((count, props));
        }
    }
    best.map(|(_, props)| props)
}

fn parse_prop_entry(bytes: &[u8]) -> Option<(u32, i64)> {
    let fields = wire::fields(bytes).ok()?;
    let mut key = None;
    let mut value_bytes = None;
    for field in fields {
        match field.value {
            Value::Varint(raw) => {
                let parsed = u32::try_from(raw).ok()?;
                if key.is_some() {
                    return None;
                }
                key = Some(parsed);
            }
            Value::LengthDelimited(payload) => {
                if value_bytes.is_some() {
                    return None;
                }
                value_bytes = Some(payload);
            }
            _ => return None,
        }
    }
    let key = key?;
    let value = parse_prop_value(value_bytes?)?;
    Some((key, value))
}

fn parse_prop_value(bytes: &[u8]) -> Option<i64> {
    let fields = wire::fields(bytes).ok()?;
    if fields.is_empty() {
        return None;
    }
    let mut value = None;
    for field in fields {
        match field.value {
            Value::Varint(raw) => {
                if field.number == 1 {
                    if raw > u64::from(u32::MAX) {
                        return None;
                    }
                    continue;
                }
                if value.is_none() {
                    value = Some(raw.cast_signed());
                }
            }
            Value::Fixed32(_) | Value::Fixed64(_) => {}
            Value::LengthDelimited(_) => return None,
        }
    }
    value
}

fn items(data: &[u8]) -> Option<Vec<Item>> {
    let items =
        find_best_field::<Item>(data, MIN_ITEMS, |item| item.item_id != 0 && item.guid != 0)?;
    let gear = items.iter().filter(|item| is_gear(item)).count();
    (gear >= MIN_GEAR).then_some(items)
}

fn is_gear(item: &Item) -> bool {
    let Some(ItemDetail::Equip(equip)) = item.detail.as_ref() else {
        return false;
    };
    matches!(
        equip.detail,
        Some(EquipDetail::Weapon(_) | EquipDetail::Reliquary(_))
    )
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

fn find_best_field<T: Message + Default>(
    data: &[u8],
    minimum: usize,
    accept: impl Fn(&T) -> bool,
) -> Option<Vec<T>> {
    let fields = wire::fields(data).ok()?;
    let fields = length_delimited_fields(&fields);
    let mut best = None;
    for blobs in fields.into_values() {
        if blobs.len() < minimum {
            continue;
        }
        let parsed: Vec<T> = blobs
            .iter()
            .filter_map(|blob| T::decode(*blob).ok())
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

fn achievements(data: &[u8]) -> Option<AchievementBatch> {
    let fields = wire::fields(data).ok()?;
    let fields = length_delimited_fields(&fields);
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
        let status_tag = complete_status_tag(&records, timestamp_tag.is_some());
        let complete = status_tag.is_some();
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
            let finished_by_status = status_tag.is_some_and(|tag| {
                record
                    .get(&tag)
                    .is_some_and(|status| *status >= FINISHED_ACHIEVEMENT_STATUS)
            });
            let finished_by_time = timestamp_tag.is_some_and(|tag| {
                record
                    .get(&tag)
                    .is_some_and(|timestamp| (MIN_TIMESTAMP..=MAX_TIMESTAMP).contains(timestamp))
            });
            if finished_by_status || finished_by_time {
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
            best = Some((
                records.len(),
                AchievementBatch {
                    completed,
                    complete,
                },
            ));
        }
    }
    best.map(|(_, batch)| batch)
}

/// Returns the status field tag when the records form a complete achievement
/// list.
///
/// The protobuf omits an invalid status, so the status field may be missing
/// from a few records. A candidate therefore has to cover at least four fifths
/// of the entries without ever exceeding the status range. When timestamps are
/// present the field must also contain a finished status, so an unrelated
/// small-valued flag cannot turn a partial update into a complete list. A
/// complete list with no completions has no timestamps at all. The candidate
/// with the widest coverage is the status field; progress fields are omitted
/// at zero and usually exceed the status range.
fn complete_status_tag(records: &[BTreeMap<u32, u64>], has_timestamps: bool) -> Option<u32> {
    if records.len() < MIN_COMPLETE_ACHIEVEMENTS {
        return None;
    }
    let required = records.len().div_ceil(5) * 4;
    let mut candidates: BTreeMap<u32, (usize, u64)> = BTreeMap::new();
    for record in records {
        for (&tag, &value) in record {
            let entry = candidates.entry(tag).or_insert((0, 0));
            entry.0 += 1;
            entry.1 = entry.1.max(value);
        }
    }
    candidates
        .into_iter()
        .filter(|(_, (count, maximum))| *count >= required && *maximum <= MAX_ACHIEVEMENT_STATUS)
        .filter(|(_, (_, maximum))| !has_timestamps || *maximum >= FINISHED_ACHIEVEMENT_STATUS)
        .max_by_key(|(_, (count, maximum))| (*count, *maximum))
        .map(|(tag, _)| tag)
}

fn length_delimited_fields<'a>(fields: &[Field<'a>]) -> BTreeMap<u32, Vec<&'a [u8]>> {
    let mut grouped: BTreeMap<u32, Vec<&'a [u8]>> = BTreeMap::new();
    for field in fields {
        if let Value::LengthDelimited(bytes) = field.value {
            grouped.entry(field.number).or_default().push(bytes);
        }
    }
    grouped
}

fn parse_varint_record(bytes: &[u8]) -> Option<BTreeMap<u32, u64>> {
    let fields = wire::fields(bytes).ok()?;
    let mut values = BTreeMap::new();
    for field in fields {
        let Value::Varint(value) = field.value else {
            return None;
        };
        values.insert(field.number, value);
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
