use super::archive::{ItemKind, Pool, Rarity, Wish};
use chrono::{DateTime, NaiveDateTime, Utc};
use genshin_data::growth::{GachaEvent, GachaKind, GrowthTable};
use genshin_data::keys::InternalId;
use std::collections::BTreeMap;

pub const FOUR_STAR_LIMIT: usize = 10;

const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

#[derive(Default, PartialEq, Eq)]
enum TargetBoundary {
    #[default]
    None,
    Found,
    UnknownRank,
}

#[derive(Default)]
struct PityCounter {
    draws: usize,
    boundary: TargetBoundary,
}

impl PityCounter {
    fn record(&mut self, rarity: Rarity, is_target: impl FnOnce(Rarity) -> bool) {
        if self.boundary != TargetBoundary::None {
            return;
        }
        if rarity == Rarity::Unknown {
            self.boundary = TargetBoundary::UnknownRank;
        } else if is_target(rarity) {
            self.boundary = TargetBoundary::Found;
        } else {
            self.draws += 1;
        }
    }
}

#[derive(Default)]
struct FiveStarTracker {
    saw_five: bool,
    saw_unknown: bool,
    known_draws: usize,
}

#[derive(Default)]
struct FourStarTracker {
    saw_four: bool,
    saw_unknown: bool,
    known_draws: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawCost {
    Exact(usize),
    AtLeast(usize),
}

impl DrawCost {
    fn draws(self) -> usize {
        match self {
            Self::Exact(draws) | Self::AtLeast(draws) => draws,
        }
    }

    fn progress_label(self, limit: usize) -> String {
        match self {
            Self::Exact(draws) => format!("{draws}/{limit}"),
            Self::AtLeast(draws) => format!("≥{draws}/{limit}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiveStarOutcome {
    Up,
    OffBanner,
}

/// Current character-banner guarantee state derived only from known outcomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuaranteeState {
    Small,
    Large,
    #[default]
    Unknown,
}

impl GuaranteeState {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Large => "large",
            Self::Unknown => "unknown",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "小保底",
            Self::Large => "大保底",
            Self::Unknown => "未知",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PityRecord {
    item_id: String,
    item_kind: ItemKind,
    name: String,
    cost: DrawCost,
    up: Option<FiveStarOutcome>,
}

impl PityRecord {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn item_id(&self) -> &str {
        &self.item_id
    }

    pub fn item_kind(&self) -> ItemKind {
        self.item_kind
    }

    pub fn draws(&self) -> usize {
        self.cost.draws()
    }

    pub fn draws_label(&self) -> String {
        match self.cost {
            DrawCost::Exact(draws) => draws.to_string(),
            DrawCost::AtLeast(draws) => format!("≥{draws}"),
        }
    }

    pub fn up_label(&self) -> Option<&'static str> {
        self.up.map(|outcome| match outcome {
            FiveStarOutcome::Up => "up!",
            FiveStarOutcome::OffBanner => "歪",
        })
    }
}

#[derive(Default)]
pub struct PoolStatistics {
    three: usize,
    four: usize,
    five: usize,
    unknown: usize,
    earliest: Option<String>,
    latest: Option<String>,
    five_pity: PityCounter,
    four_pity: PityCounter,
    four_plus_pity: PityCounter,
    five_records: Vec<PityRecord>,
    four_records: Vec<PityRecord>,
    five_exact_draws: usize,
    five_exact_count: usize,
    up_exact_count: usize,
    last_five_outcome: Option<FiveStarOutcome>,
    small_pity_wins: usize,
    small_pity_attempts: usize,
}

impl PoolStatistics {
    fn add(&mut self, rarity: Rarity, time: &str) {
        let count = match rarity {
            Rarity::Three => &mut self.three,
            Rarity::Four => &mut self.four,
            Rarity::Five => &mut self.five,
            Rarity::Unknown => &mut self.unknown,
        };
        *count += 1;
        if self
            .earliest
            .as_deref()
            .is_none_or(|earliest| time < earliest)
        {
            self.earliest = Some(time.to_owned());
        }
        if self.latest.as_deref().is_none_or(|latest| time > latest) {
            self.latest = Some(time.to_owned());
        }
        self.five_pity
            .record(rarity, |current| current == Rarity::Five);
        self.four_pity
            .record(rarity, |current| current == Rarity::Four);
        self.four_plus_pity.record(rarity, |current| {
            matches!(current, Rarity::Four | Rarity::Five)
        });
    }

    fn push_five_record(&mut self, record: PityRecord, track_character_outcome: bool) {
        if let DrawCost::Exact(draws) = record.cost {
            self.five_exact_draws += draws;
            self.five_exact_count += 1;
            if record.up == Some(FiveStarOutcome::Up) {
                self.up_exact_count += 1;
            }
        }
        if track_character_outcome {
            if let (Some(previous), Some(outcome)) = (self.last_five_outcome, record.up)
                && previous == FiveStarOutcome::Up
                && matches!(record.cost, DrawCost::Exact(_))
            {
                self.small_pity_attempts += 1;
                if outcome == FiveStarOutcome::Up {
                    self.small_pity_wins += 1;
                }
            }
            self.last_five_outcome = record.up;
        }
        self.five_records.push(record);
    }

    fn push_four_record(&mut self, record: PityRecord) {
        self.four_records.push(record);
    }

    fn reverse_records(&mut self) {
        self.five_records.reverse();
        self.four_records.reverse();
    }

    pub fn total(&self) -> usize {
        self.five + self.four + self.three + self.unknown
    }

    pub fn rarity_count(&self, rarity: Rarity) -> usize {
        match rarity {
            Rarity::Three => self.three,
            Rarity::Four => self.four,
            Rarity::Five => self.five,
            Rarity::Unknown => self.unknown,
        }
    }

    pub fn five_pity_draws(&self) -> usize {
        self.five_pity.draws
    }

    pub fn four_pity_draws(&self) -> usize {
        self.four_pity.draws
    }

    pub fn five_star_records(&self) -> &[PityRecord] {
        &self.five_records
    }

    pub fn four_star_records(&self) -> &[PityRecord] {
        &self.four_records
    }

    pub fn date_range_label(&self) -> String {
        let (Some(earliest), Some(latest)) = (self.earliest.as_deref(), self.latest.as_deref())
        else {
            return "暂无记录".into();
        };
        let earliest = date_part(earliest);
        let latest = date_part(latest);
        if earliest == latest {
            earliest.to_owned()
        } else {
            format!("{earliest} 至 {latest}")
        }
    }

    pub fn stat_label(&self, rarity: Rarity) -> String {
        let count = self.rarity_count(rarity);
        format!("{} [{}]", count, percentage_label(count, self.total()))
    }

    pub fn five_average_label(&self) -> String {
        average_label(self.five_exact_draws, self.five_exact_count)
    }

    pub fn up_summary_label(&self) -> String {
        // The average and count both cover only exact UP samples.
        format!(
            "{} / UP {} ({})",
            self.five_average_label(),
            average_label(self.five_exact_draws, self.up_exact_count),
            self.up_exact_count
        )
    }

    pub fn small_pity_attempts(&self) -> usize {
        self.small_pity_attempts
    }

    pub fn small_pity_wins(&self) -> usize {
        self.small_pity_wins
    }

    /// Character-banner win rate over exact 小保底 attempts only. Attempts
    /// with missing history or unknown outcomes are never counted or guessed.
    pub fn small_pity_rate_label(&self) -> String {
        if self.small_pity_attempts == 0 {
            return "—".into();
        }
        let tenths = (u64::try_from(self.small_pity_wins)
            .unwrap_or(u64::MAX)
            .saturating_mul(1000)
            + u64::try_from(self.small_pity_attempts).unwrap_or(u64::MAX) / 2)
            / u64::try_from(self.small_pity_attempts)
                .unwrap_or(u64::MAX)
                .max(1);
        format!(
            "{}.{}% ({}/{})",
            tenths / 10,
            tenths % 10,
            self.small_pity_wins,
            self.small_pity_attempts
        )
    }

    /// Current guarantee state is only reported when the newest known outcome
    /// is exact and no unknown-rank record exists after it.
    pub fn character_guarantee(&self) -> GuaranteeState {
        if self.five_pity.boundary != TargetBoundary::Found {
            return GuaranteeState::Unknown;
        }
        match self.last_five_outcome {
            Some(FiveStarOutcome::Up) => GuaranteeState::Small,
            Some(FiveStarOutcome::OffBanner) => GuaranteeState::Large,
            None => GuaranteeState::Unknown,
        }
    }

    pub fn five_pity_label(&self, pool: Pool) -> String {
        let Some(limit) = pool.meta().five_star_limit else {
            return "新手祈愿最多 20 抽，两次十连各有角色保底".into();
        };
        let draws = self.five_pity.draws;
        if draws >= limit {
            return format!("距上次五星未知（{limit} 抽上限）· 已导入末尾记录与保底规则不符");
        }
        if self.five_pity.boundary == TargetBoundary::Found {
            return format!(
                "距上次五星：{draws} / {limit} 抽 · 最多再抽 {} 次",
                limit - draws
            );
        }
        format_unknown_pity(
            &format!("距上次五星未知（{limit} 抽上限）· "),
            &self.five_pity.boundary,
            draws,
            "五星",
        )
    }

    pub fn five_pity_ratio(&self, pool: Pool) -> f32 {
        let Some(limit) = pool.meta().five_star_limit else {
            return 0.0;
        };
        ratio_width(self.five_pity.draws.min(limit), limit)
    }

    pub fn five_pity_short(&self, pool: Pool) -> String {
        let Some(limit) = pool.meta().five_star_limit else {
            return "—".into();
        };
        if self.five_pity.draws >= limit {
            format!("? / {limit}")
        } else if self.five_pity.boundary == TargetBoundary::Found {
            format!("{} / {limit}", self.five_pity.draws)
        } else if self.five_pity.draws > 0 {
            format!("≥{} / {limit}", self.five_pity.draws)
        } else {
            format!("? / {limit}")
        }
    }

    pub fn four_pity_label(&self) -> String {
        if self.four_plus_pity.draws >= FOUR_STAR_LIMIT {
            return format!(
                "距上次四星未知（当次水位已达 {FOUR_STAR_LIMIT} 抽上限）· 已导入末尾记录与保底规则不符"
            );
        }
        let draws = self.four_pity.draws;
        if self.four_pity.boundary == TargetBoundary::Found {
            return if draws >= FOUR_STAR_LIMIT {
                format!("距上次四星：{draws} 抽（期间含五星）")
            } else {
                format!("距上次四星：{draws} / {FOUR_STAR_LIMIT} 抽")
            };
        }
        format_unknown_pity("距上次四星未知 · ", &self.four_pity.boundary, draws, "四星")
    }

    pub fn four_pity_ratio(&self) -> f32 {
        ratio_width(self.four_pity.draws.min(FOUR_STAR_LIMIT), FOUR_STAR_LIMIT)
    }

    pub fn four_pity_short(&self) -> String {
        if self.four_plus_pity.draws >= FOUR_STAR_LIMIT {
            return format!("? / {FOUR_STAR_LIMIT}");
        }
        if self.four_pity.boundary == TargetBoundary::Found {
            if self.four_pity.draws >= FOUR_STAR_LIMIT {
                format!("{} / {FOUR_STAR_LIMIT}（含五星）", self.four_pity.draws)
            } else {
                format!("{} / {FOUR_STAR_LIMIT}", self.four_pity.draws)
            }
        } else if self.four_pity.draws > 0 {
            format!("≥{} / {FOUR_STAR_LIMIT}", self.four_pity.draws)
        } else {
            format!("? / {FOUR_STAR_LIMIT}")
        }
    }
}

fn format_unknown_pity(
    prefix: &str,
    boundary: &TargetBoundary,
    draws: usize,
    kind: &str,
) -> String {
    let reason = match boundary {
        TargetBoundary::UnknownRank => "近期有星级未知记录".to_owned(),
        TargetBoundary::None | TargetBoundary::Found => format!("缺少{kind}记录"),
    };
    if draws == 0 {
        format!("{prefix}{reason}")
    } else {
        format!("{prefix}{reason} · 已导入末尾至少 {draws} 抽未出{kind}")
    }
}

fn date_part(time: &str) -> &str {
    time.get(..10).unwrap_or(time)
}

fn scaled_counts(count: usize, total: usize) -> (u64, u64) {
    (
        u64::try_from(count).unwrap_or(u64::MAX),
        u64::try_from(total).unwrap_or(u64::MAX).max(1),
    )
}

fn percentage_label(count: usize, total: usize) -> String {
    if total == 0 {
        return "0.00%".into();
    }
    let (count, total) = scaled_counts(count, total);
    let hundredths = (count.saturating_mul(10_000) + total / 2) / total;
    format!("{}.{:02}%", hundredths / 100, hundredths % 100)
}

fn average_label(draws: usize, count: usize) -> String {
    if count == 0 {
        return "-".into();
    }
    let draws = u64::try_from(draws).unwrap_or(u64::MAX);
    let count = u64::try_from(count).unwrap_or(u64::MAX).max(1);
    let tenths = (draws.saturating_mul(10) + count / 2) / count;
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn ratio_width(count: usize, total: usize) -> f32 {
    if total == 0 || count == 0 {
        return 0.0;
    }
    let (count, total) = scaled_counts(count, total);
    let permille = u16::try_from((count.saturating_mul(1000) / total).clamp(1, 1000)).unwrap_or(1);
    f32::from(permille) / 1000.0
}

/// Classifies one character-pool five star with the runtime game pack.
///
/// A draw inside a known banner window is UP only when the window lists the
/// item. Draws outside every known window (for example a brand-new banner
/// before the pack refreshes) fall back to the pack's standard roster: standard
/// five stars are off-banner, every other five star is treated as UP.
fn five_star_outcome(wish: &Wish, growth: &GrowthTable) -> Option<FiveStarOutcome> {
    let item_id = wish.item_id().parse::<u32>().ok()?;
    let kind = wish
        .banner_code()
        .parse::<u16>()
        .ok()
        .and_then(|code| GachaKind::from_code(code).ok());
    if let Some(event) = kind.and_then(|kind| {
        growth
            .gacha_events
            .events_of(kind)
            .find(|event| event_contains(event, &wish.time))
    }) {
        let up = event.up_five_stars.iter().any(|id| id.get() == item_id);
        return Some(if up {
            FiveStarOutcome::Up
        } else {
            FiveStarOutcome::OffBanner
        });
    }
    Some(if growth.is_standard_five_star(InternalId::new(item_id)) {
        FiveStarOutcome::OffBanner
    } else {
        FiveStarOutcome::Up
    })
}

fn event_contains(event: &GachaEvent, utc_time: &str) -> bool {
    let Ok(time) = NaiveDateTime::parse_from_str(utc_time, TIME_FORMAT) else {
        return false;
    };
    let (Ok(start), Ok(end)) = (
        DateTime::parse_from_rfc3339(&event.start),
        DateTime::parse_from_rfc3339(&event.end),
    ) else {
        return false;
    };
    start.with_timezone(&Utc).naive_utc() <= time && time <= end.with_timezone(&Utc).naive_utc()
}

pub fn summarize(
    records: &[Wish],
    growth: Option<&GrowthTable>,
) -> Result<BTreeMap<Pool, PoolStatistics>, String> {
    let mut pools = BTreeMap::<Pool, PoolStatistics>::new();
    for wish in records {
        let pool = wish.pool().ok_or("已保存的祈愿记录包含未知卡池")?;
        pools
            .entry(pool)
            .or_default()
            .add(wish.rarity(), &wish.time);
    }
    let mut five_trackers = BTreeMap::<Pool, FiveStarTracker>::new();
    let mut four_trackers = BTreeMap::<Pool, FourStarTracker>::new();
    for wish in records.iter().rev() {
        let pool = wish.pool().ok_or("已保存的祈愿记录包含未知卡池")?;
        let five_tracker = five_trackers.entry(pool).or_default();
        let four_tracker = four_trackers.entry(pool).or_default();
        match wish.rarity() {
            Rarity::Three => {
                five_tracker.known_draws += 1;
                four_tracker.known_draws += 1;
            }
            Rarity::Unknown => {
                five_tracker.saw_unknown = true;
                five_tracker.known_draws = 0;
                four_tracker.saw_unknown = true;
                four_tracker.known_draws = 0;
            }
            Rarity::Five => {
                let draws = five_tracker.known_draws + 1;
                let cost = if five_tracker.saw_five && !five_tracker.saw_unknown {
                    DrawCost::Exact(draws)
                } else {
                    DrawCost::AtLeast(draws)
                };
                if let Some(stats) = pools.get_mut(&pool) {
                    stats.push_five_record(
                        PityRecord {
                            item_id: wish.item_id().to_owned(),
                            item_kind: wish.item_kind(),
                            name: wish.display_name(),
                            cost,
                            up: if pool == Pool::Character {
                                growth.and_then(|growth| five_star_outcome(wish, growth))
                            } else {
                                None
                            },
                        },
                        pool == Pool::Character,
                    );
                }
                five_tracker.saw_five = true;
                five_tracker.saw_unknown = false;
                five_tracker.known_draws = 0;
                four_tracker.known_draws += 1;
            }
            Rarity::Four => {
                let draws = four_tracker.known_draws + 1;
                let cost = if four_tracker.saw_four && !four_tracker.saw_unknown {
                    DrawCost::Exact(draws)
                } else {
                    DrawCost::AtLeast(draws)
                };
                if let Some(stats) = pools.get_mut(&pool) {
                    stats.push_four_record(PityRecord {
                        item_id: wish.item_id().to_owned(),
                        item_kind: wish.item_kind(),
                        name: wish.display_name(),
                        cost,
                        up: None,
                    });
                }
                four_tracker.saw_four = true;
                four_tracker.saw_unknown = false;
                four_tracker.known_draws = 0;
                five_tracker.known_draws += 1;
            }
        }
    }
    for stats in pools.values_mut() {
        stats.reverse_records();
    }
    Ok(pools)
}

pub struct RecordFilter {
    pub pool: Option<Pool>,
    pub rarity: Option<Rarity>,
    pub kind: Option<ItemKind>,
    pub query: String,
}

pub fn filter_records<'a>(records: &'a [Wish], filter: &RecordFilter) -> Vec<&'a Wish> {
    records
        .iter()
        .filter(|wish| filter.pool.is_none_or(|pool| wish.pool() == Some(pool)))
        .filter(|wish| filter.rarity.is_none_or(|rarity| wish.rarity() == rarity))
        .filter(|wish| filter.kind.is_none_or(|kind| wish.item_kind() == kind))
        .filter(|wish| wish.matches_query(&filter.query))
        .collect()
}

pub fn pool_counts(records: &[Wish]) -> BTreeMap<Pool, usize> {
    let mut counts = BTreeMap::new();
    for wish in records {
        if let Some(pool) = wish.pool() {
            *counts.entry(pool).or_insert(0) += 1;
        }
    }
    counts
}

/// Returns the 「当次水位」 label for each detail row, keyed by record ID.
/// It is computed over the full imported history so filtering never changes
/// a row.
pub fn watermarks(records: &[Wish]) -> BTreeMap<String, String> {
    let mut by_pool = BTreeMap::<Pool, Vec<&Wish>>::new();
    for wish in records {
        if let Some(pool) = wish.pool() {
            by_pool.entry(pool).or_default().push(wish);
        }
    }
    let mut result = BTreeMap::new();
    for (pool, list) in by_pool {
        let mut five = HistoryPity::default();
        let mut four = HistoryPity::default();
        for wish in list.into_iter().rev() {
            let rarity = wish.rarity();
            let five_progress = five.observe(rarity, Rarity::Five);
            let four_progress = four.observe(rarity, Rarity::Four);
            let label = match rarity {
                Rarity::Three => "—".to_owned(),
                Rarity::Unknown => "?".to_owned(),
                Rarity::Four => four_progress.progress_label(FOUR_STAR_LIMIT),
                Rarity::Five => five_progress.progress_label(pool.meta().detail_five_star_limit),
            };
            result.insert(wish.id.clone(), label);
        }
    }
    result
}

#[derive(Default)]
struct HistoryPity {
    draws: usize,
    saw_target: bool,
    saw_unknown: bool,
}

impl HistoryPity {
    /// Counts one draw and returns the target's progress when this draw is
    /// the target. A five star counts toward the four-star streak without
    /// resetting it. Non-targets return `AtLeast(0)`, which callers ignore.
    fn observe(&mut self, rarity: Rarity, target: Rarity) -> DrawCost {
        if rarity == Rarity::Unknown {
            self.saw_unknown = true;
            self.draws = 0;
            return DrawCost::AtLeast(0);
        }
        self.draws += 1;
        if rarity != target {
            return DrawCost::AtLeast(0);
        }
        let cost = if self.saw_target && !self.saw_unknown {
            DrawCost::Exact(self.draws)
        } else {
            DrawCost::AtLeast(self.draws)
        };
        self.saw_target = true;
        self.saw_unknown = false;
        self.draws = 0;
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish_json(
        id: &str,
        item_id: &str,
        name: Option<&str>,
        gacha_type: &str,
        rank_type: Option<&str>,
        item_type: Option<&str>,
    ) -> Result<Wish, String> {
        let uigf = if gacha_type == "400" {
            "301"
        } else {
            gacha_type
        };
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), id.into());
        obj.insert("time".into(), "2025-10-10 08:00:00".into());
        obj.insert("item_id".into(), item_id.into());
        obj.insert("gacha_type".into(), gacha_type.into());
        obj.insert("uigf_gacha_type".into(), uigf.into());
        if let Some(name) = name {
            obj.insert("name".into(), name.into());
        }
        if let Some(rank_type) = rank_type {
            obj.insert("rank_type".into(), rank_type.into());
        }
        if let Some(item_type) = item_type {
            obj.insert("item_type".into(), item_type.into());
        }
        serde_json::from_value(serde_json::Value::Object(obj)).map_err(|error| error.to_string())
    }

    fn timed(mut wish: Wish, time: &str) -> Wish {
        wish.time = time.to_owned();
        wish
    }

    fn growth() -> &'static GrowthTable {
        GrowthTable::baseline()
            .unwrap_or_else(|error| panic!("checked-in growth baseline parses: {error}"))
    }

    fn summarize_pools(records: &[Wish]) -> Result<BTreeMap<Pool, PoolStatistics>, String> {
        summarize(records, Some(growth()))
    }

    #[test]
    fn computes_pity_rarity_stats_and_exact_five_star_average() -> Result<(), String> {
        let records = vec![
            wish_json("6", "11301", Some("冷刃"), "301", Some("3"), Some("武器"))?,
            wish_json(
                "5",
                "10000034",
                Some("诺艾尔"),
                "400",
                Some("4"),
                Some("角色"),
            )?,
            wish_json(
                "4",
                "10000042",
                Some("刻晴"),
                "400",
                Some("5"),
                Some("角色"),
            )?,
            wish_json("3", "11301", Some("冷刃"), "301", Some("3"), Some("武器"))?,
            wish_json(
                "2",
                "10000120",
                Some("菲林斯"),
                "301",
                Some("5"),
                Some("角色"),
            )?,
            wish_json("1", "11301", Some("冷刃"), "301", Some("3"), Some("武器"))?,
        ];

        let pools = summarize_pools(&records)?;
        let char_stats = pools
            .get(&Pool::Character)
            .ok_or("missing Character pool statistics")?;
        assert_eq!(char_stats.total(), 6);
        assert_eq!(char_stats.rarity_count(Rarity::Five), 2);
        assert_eq!(char_stats.rarity_count(Rarity::Four), 1);
        assert_eq!(char_stats.rarity_count(Rarity::Three), 3);
        assert_eq!(char_stats.rarity_count(Rarity::Unknown), 0);
        assert_eq!(char_stats.stat_label(Rarity::Five), "2 [33.33%]");
        assert_eq!(char_stats.stat_label(Rarity::Four), "1 [16.67%]");
        assert_eq!(char_stats.stat_label(Rarity::Three), "3 [50.00%]");
        assert_eq!(char_stats.date_range_label(), "2025-10-10");
        assert_eq!(char_stats.five_average_label(), "2.0");
        assert_eq!(char_stats.up_summary_label(), "2.0 / UP - (0)");
        assert!((char_stats.five_pity_ratio(Pool::Character) - 2.0 / 90.0).abs() < 0.001);
        assert_eq!(
            char_stats.five_pity_label(Pool::Character),
            "距上次五星：2 / 90 抽 · 最多再抽 88 次"
        );
        assert_eq!(char_stats.five_pity_short(Pool::Character), "2 / 90");
        assert_eq!(char_stats.four_pity_label(), "距上次四星：1 / 10 抽");
        assert!((char_stats.four_pity_ratio() - 0.1).abs() < 0.001);

        let five = char_stats.five_star_records();
        assert_eq!(five.len(), 2);
        assert_eq!(five[0].name(), "刻晴");
        assert_eq!(five[0].draws_label(), "2");
        assert_eq!(five[0].up_label(), Some("歪"));
        assert_eq!(five[1].name(), "菲林斯");
        assert_eq!(five[1].draws_label(), "≥2");
        assert_eq!(five[1].up_label(), Some("up!"));

        let four = char_stats.four_star_records();
        assert_eq!(four.len(), 1);
        assert_eq!(four[0].name(), "诺艾尔");
        assert_eq!(four[0].draws_label(), "≥5");
        Ok(())
    }

    #[test]
    fn four_star_pity_counts_through_five_stars_and_keeps_lower_bounds() -> Result<(), String> {
        let mut delayed_four = vec![wish_json(
            "11",
            "10000002",
            Some("神里绫华"),
            "301",
            Some("5"),
            None,
        )?];
        for i in (2..=10).rev() {
            delayed_four.push(wish_json(
                &i.to_string(),
                "11301",
                Some("冷刃"),
                "301",
                Some("3"),
                None,
            )?);
        }
        delayed_four.push(wish_json(
            "1",
            "10000034",
            Some("诺艾尔"),
            "301",
            Some("4"),
            None,
        )?);
        let delayed_stats = &summarize_pools(&delayed_four)?[&Pool::Character];
        assert_eq!(
            delayed_stats.four_pity_label(),
            "距上次四星：10 抽（期间含五星）"
        );
        let four = delayed_stats.four_star_records();
        assert_eq!(four.len(), 1);
        assert_eq!(four[0].draws_label(), "≥1");

        let lower_bound = vec![wish_json(
            "1",
            "10000034",
            Some("诺艾尔"),
            "301",
            Some("4"),
            None,
        )?];
        let lower_stats = &summarize_pools(&lower_bound)?[&Pool::Character];
        assert_eq!(lower_stats.four_pity_label(), "距上次四星：0 / 10 抽");
        Ok(())
    }

    #[test]
    fn handles_missing_history_unknown_ranks_and_shared_pity() -> Result<(), String> {
        let chronicled = vec![
            wish_json("5", "11301", Some("冷刃"), "500", Some("3"), None)?,
            wish_json("4", "10000002", Some("神里绫华"), "500", Some("5"), None)?,
            wish_json("3", "11301", Some("冷刃"), "500", Some("3"), None)?,
            wish_json("2", "11301", Some("神秘物品"), "500", None, None)?,
            wish_json("1", "10000042", Some("刻晴"), "500", Some("5"), None)?,
        ];
        let chron_stats = &summarize_pools(&chronicled)?[&Pool::ChronicledAndLightrace];
        assert_eq!(
            chron_stats.five_pity_label(Pool::ChronicledAndLightrace),
            "距上次五星：1 / 90 抽 · 最多再抽 89 次"
        );
        assert_eq!(
            chron_stats.four_pity_label(),
            "距上次四星未知 · 近期有星级未知记录 · 已导入末尾至少 3 抽未出四星"
        );
        let chron_recent = chron_stats.five_star_records();
        assert_eq!(chron_recent[0].name(), "神里绫华");
        assert_eq!(chron_recent[0].draws_label(), "≥2");
        assert_eq!(chron_recent[0].up_label(), None);
        assert_eq!(chron_recent[1].name(), "刻晴");
        assert_eq!(chron_recent[1].draws_label(), "≥1");

        let mut standard = Vec::new();
        for i in (1..=10).rev() {
            standard.push(wish_json(
                &i.to_string(),
                "11301",
                Some("冷刃"),
                "200",
                Some("3"),
                None,
            )?);
        }
        let std_stats = &summarize_pools(&standard)?[&Pool::Standard];
        assert_eq!(
            std_stats.five_pity_label(Pool::Standard),
            "距上次五星未知（90 抽上限）· 缺少五星记录 · 已导入末尾至少 10 抽未出五星"
        );
        assert_eq!(
            std_stats.four_pity_label(),
            "距上次四星未知（当次水位已达 10 抽上限）· 已导入末尾记录与保底规则不符"
        );
        assert_eq!(std_stats.five_star_records(), []);
        assert_eq!(std_stats.five_average_label(), "-");

        let beginner = vec![wish_json(
            "1",
            "10000034",
            Some("诺艾尔"),
            "100",
            Some("4"),
            None,
        )?];
        let beg_stats = &summarize_pools(&beginner)?[&Pool::Beginner];
        assert_eq!(
            beg_stats.five_pity_label(Pool::Beginner),
            "新手祈愿最多 20 抽，两次十连各有角色保底"
        );
        Ok(())
    }

    #[test]
    fn averages_only_exact_five_stars_and_counts_exact_character_ups() -> Result<(), String> {
        let records = vec![
            timed(
                wish_json("9", "10000106", Some("玛薇卡"), "301", Some("5"), None)?,
                "2025-01-03 00:00:00",
            ),
            wish_json("8", "11301", Some("冷刃"), "301", Some("3"), None)?,
            wish_json("7", "11301", Some("神秘物品"), "301", None, None)?,
            timed(
                wish_json("6", "10000003", Some("琴"), "301", Some("5"), None)?,
                "2025-01-02 00:00:00",
            ),
            wish_json("5", "11301", Some("冷刃"), "301", Some("3"), None)?,
            timed(
                wish_json("4", "10000107", Some("茜特菈莉"), "400", Some("5"), None)?,
                "2025-01-01 00:00:00",
            ),
            wish_json("3", "11301", Some("冷刃"), "301", Some("3"), None)?,
            wish_json("2", "11301", Some("冷刃"), "301", Some("3"), None)?,
            timed(
                wish_json("1", "10000042", Some("刻晴"), "301", Some("5"), None)?,
                "2021-02-17 10:30:00",
            ),
        ];
        let stats = &summarize_pools(&records)?[&Pool::Character];
        let five = stats.five_star_records();
        assert_eq!(five.len(), 4);
        assert_eq!(five[0].name(), "玛薇卡");
        assert_eq!(five[0].draws_label(), "≥2");
        assert_eq!(five[0].up_label(), Some("up!"));
        assert_eq!(five[1].name(), "琴");
        assert_eq!(five[1].draws_label(), "2");
        assert_eq!(five[1].up_label(), Some("歪"));
        assert_eq!(five[2].name(), "茜特菈莉");
        assert_eq!(five[2].draws_label(), "3");
        assert_eq!(five[2].up_label(), Some("up!"));
        assert_eq!(five[3].name(), "刻晴");
        assert_eq!(five[3].draws_label(), "≥1");
        assert_eq!(five[3].up_label(), Some("up!"));
        assert_eq!(stats.five_average_label(), "2.5");
        assert_eq!(stats.up_summary_label(), "2.5 / UP 5.0 (1)");
        Ok(())
    }

    #[test]
    fn classifies_historical_single_up_windows_from_pack_schedule() -> Result<(), String> {
        let cases = [
            (
                "10000042",
                "刻晴",
                "2021-02-17 10:00:00",
                "2021-03-02 08:00:00",
            ),
            (
                "10000069",
                "提纳里",
                "2022-08-24 03:00:00",
                "2022-09-09 10:00:00",
            ),
            (
                "10000079",
                "迪希雅",
                "2023-03-01 03:00:00",
                "2023-03-21 10:00:00",
            ),
            (
                "10000109",
                "梦见月瑞希",
                "2025-02-12 03:00:00",
                "2025-03-04 10:00:00",
            ),
        ];
        for (item_id, name, inside, outside) in cases {
            for (time, expected) in [
                (inside, FiveStarOutcome::Up),
                (outside, FiveStarOutcome::OffBanner),
            ] {
                let records = vec![timed(
                    wish_json("1", item_id, Some(name), "301", Some("5"), None)?,
                    time,
                )];
                let stats = &summarize_pools(&records)?[&Pool::Character];
                let record = &stats.five_star_records()[0];
                assert_eq!(
                    record.up,
                    Some(expected),
                    "{name} at {time} should be {expected:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn classifies_regular_dual_character_banners_from_pack_schedule() -> Result<(), String> {
        // 5.3 phase 1: the 301 page features 玛薇卡 and the 400 page features
        // 茜特菈莉 during the same window.
        let cases = [
            ("10000106", "玛薇卡", "301", FiveStarOutcome::Up),
            ("10000107", "茜特菈莉", "400", FiveStarOutcome::Up),
            ("10000107", "茜特菈莉", "301", FiveStarOutcome::OffBanner),
            ("10000106", "玛薇卡", "400", FiveStarOutcome::OffBanner),
            ("10000003", "琴", "301", FiveStarOutcome::OffBanner),
        ];
        for (item_id, name, gacha_type, expected) in cases {
            let records = vec![timed(
                wish_json("1", item_id, Some(name), gacha_type, Some("5"), None)?,
                "2025-01-01 00:00:00",
            )];
            let stats = &summarize_pools(&records)?[&Pool::Character];
            assert_eq!(
                stats.five_star_records()[0].up,
                Some(expected),
                "{name} on {gacha_type} should be {expected:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn falls_back_to_standard_roster_outside_known_schedule() -> Result<(), String> {
        let cases = [
            ("10000003", "琴", FiveStarOutcome::OffBanner),
            ("10000016", "迪卢克", FiveStarOutcome::OffBanner),
            ("10000042", "刻晴", FiveStarOutcome::OffBanner),
            ("10000002", "神里绫华", FiveStarOutcome::Up),
            ("10000022", "温迪", FiveStarOutcome::Up),
        ];
        for (item_id, name, expected) in cases {
            let records = vec![timed(
                wish_json("1", item_id, Some(name), "301", Some("5"), None)?,
                "2099-01-01 00:00:00",
            )];
            let stats = &summarize_pools(&records)?[&Pool::Character];
            assert_eq!(
                stats.five_star_records()[0].up,
                Some(expected),
                "{name} beyond the known schedule should be {expected:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn leaves_weapon_and_chronicled_pools_without_up_labels() -> Result<(), String> {
        let records = vec![
            timed(
                wish_json("2", "11501", Some("阿莫斯之弓"), "302", Some("5"), None)?,
                "2026-11-10 00:00:00",
            ),
            timed(
                wish_json("1", "10000003", Some("琴"), "500", Some("5"), None)?,
                "2026-11-10 00:00:00",
            ),
        ];
        let pools = summarize_pools(&records)?;
        let weapon = &pools[&Pool::Weapon];
        assert_eq!(weapon.rarity_count(Rarity::Five), 1);
        assert_eq!(weapon.five_star_records()[0].up_label(), None);
        let chronicled = &pools[&Pool::ChronicledAndLightrace];
        assert_eq!(chronicled.rarity_count(Rarity::Five), 1);
        assert_eq!(chronicled.five_star_records()[0].up_label(), None);
        Ok(())
    }

    #[test]
    fn watermarks_track_each_record_with_exact_and_lower_bound_progress() -> Result<(), String> {
        let records = vec![
            timed(
                wish_json("10", "10000002", Some("神里绫华"), "301", Some("5"), None)?,
                "2025-10-10 08:05:00",
            ),
            timed(
                wish_json("9", "11301", Some("冷刃"), "301", Some("3"), None)?,
                "2025-10-10 08:04:00",
            ),
            timed(
                wish_json("8", "10000003", Some("琴"), "301", Some("5"), None)?,
                "2025-10-10 08:03:00",
            ),
            timed(
                wish_json("7", "10000034", Some("诺艾尔"), "301", Some("4"), None)?,
                "2025-10-10 08:02:00",
            ),
            timed(
                wish_json("6", "11301", Some("冷刃"), "301", Some("3"), None)?,
                "2025-10-10 08:01:00",
            ),
            timed(
                wish_json("5", "11401", Some("西风剑"), "302", Some("5"), None)?,
                "2025-10-10 08:00:00",
            ),
            timed(
                wish_json("4", "10000034", Some("诺艾尔"), "100", Some("4"), None)?,
                "2025-10-10 07:59:00",
            ),
            timed(
                wish_json("3", "10000021", Some("安柏"), "200", Some("5"), None)?,
                "2025-10-10 07:58:00",
            ),
            timed(
                wish_json("2", "11301", Some("神秘物品"), "200", None, None)?,
                "2025-10-10 07:57:00",
            ),
            timed(
                wish_json("1", "10000021", Some("安柏"), "200", Some("5"), None)?,
                "2025-10-10 07:56:00",
            ),
        ];
        let marks = watermarks(&records);
        assert_eq!(marks["6"], "—");
        assert_eq!(marks["7"], "≥2/10");
        assert_eq!(marks["8"], "≥3/90");
        assert_eq!(marks["9"], "—");
        assert_eq!(marks["10"], "2/90");
        assert_eq!(marks["5"], "≥1/80");
        assert_eq!(marks["4"], "≥1/10");
        assert_eq!(marks["3"], "≥1/90");
        assert_eq!(marks["2"], "?");
        assert_eq!(marks["1"], "≥1/90");
        Ok(())
    }

    #[test]
    fn four_star_watermark_continues_through_five_stars() -> Result<(), String> {
        let records = vec![
            timed(
                wish_json("6", "10000034", Some("诺艾尔"), "301", Some("4"), None)?,
                "2025-10-10 08:04:00",
            ),
            timed(
                wish_json("5", "11301", Some("冷刃"), "301", Some("3"), None)?,
                "2025-10-10 08:03:00",
            ),
            timed(
                wish_json("4", "10000002", Some("神里绫华"), "301", Some("5"), None)?,
                "2025-10-10 08:02:00",
            ),
            timed(
                wish_json("3", "11301", Some("冷刃"), "301", Some("3"), None)?,
                "2025-10-10 08:01:00",
            ),
            timed(
                wish_json("2", "11301", Some("冷刃"), "301", Some("3"), None)?,
                "2025-10-10 08:00:00",
            ),
            timed(
                wish_json("1", "10000034", Some("诺艾尔"), "301", Some("4"), None)?,
                "2025-10-10 07:59:00",
            ),
        ];
        let marks = watermarks(&records);
        assert_eq!(marks["1"], "≥1/10");
        assert_eq!(marks["6"], "5/10");
        Ok(())
    }

    #[test]
    fn reports_empty_statistics_and_spans_earliest_and_latest_dates() -> Result<(), String> {
        let empty = PoolStatistics::default();
        assert_eq!(empty.date_range_label(), "暂无记录");
        assert_eq!(empty.stat_label(Rarity::Five), "0 [0.00%]");
        assert_eq!(empty.five_average_label(), "-");
        assert_eq!(empty.up_summary_label(), "- / UP - (0)");
        assert_eq!(empty.five_pity_ratio(Pool::Standard), 0.0);

        let mut early = wish_json("1", "11301", Some("冷刃"), "301", Some("3"), None)?;
        early.time = "2025-01-02 00:00:00".into();
        let mut late = wish_json("2", "10000002", Some("神里绫华"), "301", Some("5"), None)?;
        late.time = "2025-03-04 00:00:00".into();
        let stats = &summarize_pools(&[late, early])?[&Pool::Character];
        assert_eq!(stats.date_range_label(), "2025-01-02 至 2025-03-04");
        Ok(())
    }

    #[test]
    fn character_small_pity_rate_and_guarantee_use_exact_known_intervals() -> Result<(), String> {
        // Chronological outcomes: 刻晴 UP (first record is a lower bound),
        // 琴 歪 (小保底 #1 loss), 玛薇卡 UP (大保底, excluded),
        // 玛薇卡 UP (小保底 #2 win). Newest first as stored by the database.
        let mut records = vec![
            timed(
                wish_json("4", "10000106", Some("玛薇卡"), "301", Some("5"), None)?,
                "2025-01-04 00:00:00",
            ),
            timed(
                wish_json("3", "10000106", Some("玛薇卡"), "301", Some("5"), None)?,
                "2025-01-03 00:00:00",
            ),
            timed(
                wish_json("2", "10000003", Some("琴"), "301", Some("5"), None)?,
                "2025-01-02 00:00:00",
            ),
            timed(
                wish_json("1", "10000042", Some("刻晴"), "301", Some("5"), None)?,
                "2021-02-17 10:30:00",
            ),
        ];
        let stats = &summarize_pools(&records)?[&Pool::Character];
        let outcomes: Vec<_> = stats
            .five_star_records()
            .iter()
            .map(PityRecord::up_label)
            .collect();
        assert_eq!(
            outcomes,
            vec![Some("up!"), Some("up!"), Some("歪"), Some("up!")]
        );
        assert_eq!(stats.small_pity_attempts(), 2);
        assert_eq!(stats.small_pity_wins(), 1);
        assert_eq!(stats.small_pity_rate_label(), "50.0% (1/2)");
        assert_eq!(stats.character_guarantee(), GuaranteeState::Small);

        // A newest 歪 moves the current state to 大保底 and counts as a failed
        // 小保底 attempt after the previous UP.
        records.insert(
            0,
            timed(
                wish_json("5", "10000003", Some("琴"), "301", Some("5"), None)?,
                "2025-01-05 00:00:00",
            ),
        );
        let stats = &summarize_pools(&records)?[&Pool::Character];
        assert_eq!(stats.small_pity_attempts(), 3);
        assert_eq!(stats.small_pity_wins(), 1);
        assert_eq!(stats.small_pity_rate_label(), "33.3% (1/3)");
        assert_eq!(stats.character_guarantee(), GuaranteeState::Large);

        // An item without a resolvable outcome cannot be classified; never
        // guess the current state or count it.
        records.insert(
            0,
            timed(
                wish_json(
                    "6",
                    "not-a-number",
                    Some("未知五星"),
                    "301",
                    Some("5"),
                    None,
                )?,
                "2025-01-06 00:00:00",
            ),
        );
        let stats = &summarize_pools(&records)?[&Pool::Character];
        assert_eq!(stats.character_guarantee(), GuaranteeState::Unknown);
        assert_eq!(stats.small_pity_attempts(), 3);

        // A newer unknown-rank record also invalidates the current state.
        let with_unknown = vec![
            wish_json("7", "11301", Some("冷刃"), "301", None, None)?,
            timed(
                wish_json("4", "10000002", Some("神里绫华"), "301", Some("5"), None)?,
                "2021-03-06 00:00:00",
            ),
        ];
        let stats = &summarize_pools(&with_unknown)?[&Pool::Character];
        assert_eq!(stats.character_guarantee(), GuaranteeState::Unknown);

        // Without outcome classification no rate is fabricated.
        let unclassified = summarize(&records, None)?;
        let stats = &unclassified[&Pool::Character];
        assert_eq!(stats.small_pity_attempts(), 0);
        assert_eq!(stats.small_pity_rate_label(), "—");
        assert_eq!(stats.character_guarantee(), GuaranteeState::Unknown);
        Ok(())
    }

    #[test]
    fn filters_records_by_pool_and_keyword() -> Result<(), String> {
        let records = vec![
            wish_json(
                "4",
                "10000002",
                Some("神里绫华"),
                "301",
                Some("5"),
                Some("角色"),
            )?,
            wish_json("3", "11401", Some("西风剑"), "302", Some("4"), Some("武器"))?,
            wish_json("2", "10000034", Some("诺艾尔"), "100", Some("4"), None)?,
            wish_json("1", "11301", Some("冷刃"), "200", Some("3"), None)?,
        ];

        let all = filter_records(
            &records,
            &RecordFilter {
                pool: None,
                rarity: None,
                kind: None,
                query: String::new(),
            },
        );
        assert_eq!(
            all.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
            vec!["4", "3", "2", "1"]
        );

        let weapon_in_weapon_pool = filter_records(
            &records,
            &RecordFilter {
                pool: Some(Pool::Weapon),
                rarity: None,
                kind: None,
                query: "西风".to_owned(),
            },
        );
        assert_eq!(
            weapon_in_weapon_pool
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            vec!["3"]
        );

        let history_keyword = filter_records(
            &records,
            &RecordFilter {
                pool: Some(Pool::Standard),
                rarity: None,
                kind: None,
                query: "11301".to_owned(),
            },
        );
        assert_eq!(
            history_keyword
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            vec!["1"]
        );

        let five_star_characters = filter_records(
            &records,
            &RecordFilter {
                pool: None,
                rarity: Some(Rarity::Five),
                kind: Some(ItemKind::Character),
                query: String::new(),
            },
        );
        assert_eq!(
            five_star_characters
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            vec!["4"]
        );

        let four_star_weapons = filter_records(
            &records,
            &RecordFilter {
                pool: None,
                rarity: Some(Rarity::Four),
                kind: Some(ItemKind::Weapon),
                query: String::new(),
            },
        );
        assert_eq!(
            four_star_weapons
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            vec!["3"]
        );

        assert_eq!(
            pool_counts(&records),
            BTreeMap::from([
                (Pool::Character, 1),
                (Pool::Weapon, 1),
                (Pool::Beginner, 1),
                (Pool::Standard, 1),
            ])
        );
        Ok(())
    }
}
