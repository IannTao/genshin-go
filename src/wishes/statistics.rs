use super::archive::{Pool, Rarity, Wish};
use std::collections::BTreeMap;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FiveStarCost {
    Exact(usize),
    AtLeast(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RecentFiveStar {
    name: String,
    cost: FiveStarCost,
}

impl RecentFiveStar {
    pub(super) fn label(&self) -> String {
        match self.cost {
            FiveStarCost::Exact(draws) => format!("{}（{draws} 抽）", self.name),
            FiveStarCost::AtLeast(draws) => format!("{}（至少 {draws} 抽）", self.name),
        }
    }
}

#[derive(Default)]
pub(super) struct PoolStatistics {
    three: usize,
    four: usize,
    five: usize,
    unknown: usize,
    earliest: Option<String>,
    latest: Option<String>,
    five_pity: PityCounter,
    four_pity: PityCounter,
    four_plus_pity: PityCounter,
    recent_five_stars: Vec<RecentFiveStar>,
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

    fn push_recent_five_star(&mut self, name: String, cost: FiveStarCost) {
        self.recent_five_stars.push(RecentFiveStar { name, cost });
    }

    fn reverse_recent_five_stars(&mut self) {
        self.recent_five_stars.reverse();
    }

    pub(super) fn total(&self) -> usize {
        self.five + self.four + self.three + self.unknown
    }

    fn counts(&self) -> (usize, usize, usize, usize) {
        (self.five, self.four, self.three, self.unknown)
    }

    pub(super) fn recent_five_stars(&self) -> &[RecentFiveStar] {
        &self.recent_five_stars
    }

    pub(super) fn counts_label(&self) -> String {
        let (five, four, three, unknown) = self.counts();
        if unknown > 0 {
            format!("5★ {five} · 4★ {four} · 3★ {three} · 未知 {unknown}")
        } else {
            format!("5★ {five} · 4★ {four} · 3★ {three}")
        }
    }

    pub(super) fn date_range_label(&self) -> String {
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

    pub(super) fn distribution_label(&self) -> String {
        let (five, four, three, unknown) = self.counts();
        let total = self.total();
        if unknown > 0 {
            format!(
                "稀有度占比：5★ {} · 4★ {} · 3★ {} · 未知 {}",
                percentage_label(five, total),
                percentage_label(four, total),
                percentage_label(three, total),
                percentage_label(unknown, total),
            )
        } else {
            format!(
                "稀有度占比：5★ {} · 4★ {} · 3★ {}",
                percentage_label(five, total),
                percentage_label(four, total),
                percentage_label(three, total),
            )
        }
    }

    pub(super) fn five_pity_label(&self, pool: Pool) -> String {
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

    pub(super) fn five_pity_ratio(&self, pool: Pool) -> f32 {
        let Some(limit) = pool.meta().five_star_limit else {
            return 0.0;
        };
        ratio_width(self.five_pity.draws.min(limit), limit)
    }

    pub(super) fn rarity_ratios(&self) -> [f32; 4] {
        let total = self.total();
        [self.five, self.four, self.three, self.unknown].map(|count| ratio_width(count, total))
    }

    pub(super) fn four_pity_label(&self) -> String {
        const LIMIT: usize = 10;
        if self.four_plus_pity.draws >= LIMIT {
            return "距上次四星未知（10 抽保底上限）· 已导入末尾记录与保底规则不符".into();
        }
        let draws = self.four_pity.draws;
        if self.four_pity.boundary == TargetBoundary::Found {
            return if draws >= LIMIT {
                format!("距上次四星：{draws} 抽（期间含五星）")
            } else {
                format!("距上次四星：{draws} / {LIMIT} 抽")
            };
        }
        format_unknown_pity("距上次四星未知 · ", &self.four_pity.boundary, draws, "四星")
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
        return "0.0%".into();
    }
    let (count, total) = scaled_counts(count, total);
    let tenths = (count.saturating_mul(1000) + total / 2) / total;
    format!("{}.{}%", tenths / 10, tenths % 10)
}

fn ratio_width(count: usize, total: usize) -> f32 {
    if total == 0 || count == 0 {
        return 0.0;
    }
    let (count, total) = scaled_counts(count, total);
    let permille = u16::try_from((count.saturating_mul(1000) / total).clamp(1, 1000)).unwrap_or(1);
    f32::from(permille) / 1000.0
}

#[derive(Default)]
struct FiveStarTracker {
    saw_five: bool,
    saw_unknown: bool,
    known_draws: usize,
}

pub(super) fn summarize(records: &[Wish]) -> Result<BTreeMap<Pool, PoolStatistics>, String> {
    let mut pools = BTreeMap::<Pool, PoolStatistics>::new();
    for wish in records {
        let pool = wish.pool().ok_or("已保存的祈愿记录包含未知卡池")?;
        pools
            .entry(pool)
            .or_default()
            .add(wish.rarity(), &wish.time);
    }
    let mut trackers = BTreeMap::<Pool, FiveStarTracker>::new();
    for wish in records.iter().rev() {
        let pool = wish.pool().ok_or("已保存的祈愿记录包含未知卡池")?;
        let tracker = trackers.entry(pool).or_default();
        match wish.rarity() {
            Rarity::Three | Rarity::Four => tracker.known_draws += 1,
            Rarity::Unknown => {
                tracker.saw_unknown = true;
                tracker.known_draws = 0;
            }
            Rarity::Five => {
                let draws = tracker.known_draws + 1;
                let cost = if tracker.saw_five && !tracker.saw_unknown {
                    FiveStarCost::Exact(draws)
                } else {
                    FiveStarCost::AtLeast(draws)
                };
                if let Some(stats) = pools.get_mut(&pool) {
                    stats.push_recent_five_star(wish.display_name(), cost);
                }
                tracker.saw_five = true;
                tracker.saw_unknown = false;
                tracker.known_draws = 0;
            }
        }
    }
    for stats in pools.values_mut() {
        stats.reverse_recent_five_stars();
    }
    Ok(pools)
}

pub(super) struct RecordFilter {
    pub(super) pool: Option<Pool>,
    pub(super) query: String,
}

pub(super) fn filter_records<'a>(records: &'a [Wish], filter: &RecordFilter) -> Vec<&'a Wish> {
    records
        .iter()
        .filter(|wish| filter.pool.is_none_or(|pool| wish.pool() == Some(pool)))
        .filter(|wish| wish.matches_query(&filter.query))
        .collect()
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

    #[test]
    fn computes_shared_pity_rarity_counts_and_recent_five_stars() -> Result<(), String> {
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
                "10000002",
                Some("神里绫华"),
                "301",
                Some("5"),
                Some("角色"),
            )?,
            wish_json("1", "11301", Some("冷刃"), "301", Some("3"), Some("武器"))?,
        ];

        let pools = summarize(&records)?;
        let char_stats = pools
            .get(&Pool::Character)
            .ok_or("missing Character pool statistics")?;
        assert_eq!(char_stats.total(), 6);
        assert_eq!(char_stats.counts(), (2, 1, 3, 0));
        assert_eq!(char_stats.counts_label(), "5★ 2 · 4★ 1 · 3★ 3");
        assert_eq!(char_stats.date_range_label(), "2025-10-10");
        assert_eq!(
            char_stats.distribution_label(),
            "稀有度占比：5★ 33.3% · 4★ 16.7% · 3★ 50.0%"
        );
        assert!((char_stats.five_pity_ratio(Pool::Character) - 2.0 / 90.0).abs() < 0.001);
        assert_eq!(
            char_stats.five_pity_label(Pool::Character),
            "距上次五星：2 / 90 抽 · 最多再抽 88 次"
        );
        assert_eq!(char_stats.four_pity_label(), "距上次四星：1 / 10 抽");

        let recent = char_stats.recent_five_stars();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].name, "刻晴");
        assert_eq!(recent[0].cost, FiveStarCost::Exact(2));
        assert_eq!(recent[0].label(), "刻晴（2 抽）");
        assert_eq!(recent[1].name, "神里绫华");
        assert_eq!(recent[1].cost, FiveStarCost::AtLeast(2));
        assert_eq!(recent[1].label(), "神里绫华（至少 2 抽）");
        Ok(())
    }

    #[test]
    fn handles_missing_history_unknown_ranks_and_four_star_pity_delayed_by_five_star()
    -> Result<(), String> {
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
        let delayed_stats = &summarize(&delayed_four)?[&Pool::Character];
        assert_eq!(
            delayed_stats.four_pity_label(),
            "距上次四星：10 抽（期间含五星）"
        );

        let chronicled = vec![
            wish_json("5", "11301", Some("冷刃"), "500", Some("3"), None)?,
            wish_json("4", "10000002", Some("神里绫华"), "500", Some("5"), None)?,
            wish_json("3", "11301", Some("冷刃"), "500", Some("3"), None)?,
            wish_json("2", "11301", Some("神秘物品"), "500", None, None)?,
            wish_json("1", "10000042", Some("刻晴"), "500", Some("5"), None)?,
        ];
        let chron_stats = &summarize(&chronicled)?[&Pool::ChronicledAndLightrace];
        assert_eq!(
            chron_stats.five_pity_label(Pool::ChronicledAndLightrace),
            "距上次五星：1 / 90 抽 · 最多再抽 89 次"
        );
        assert_eq!(
            chron_stats.four_pity_label(),
            "距上次四星未知 · 近期有星级未知记录 · 已导入末尾至少 3 抽未出四星"
        );
        let chron_recent = chron_stats.recent_five_stars();
        assert_eq!(chron_recent[0].label(), "神里绫华（至少 2 抽）");
        assert_eq!(chron_recent[1].label(), "刻晴（至少 1 抽）");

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
        let std_stats = &summarize(&standard)?[&Pool::Standard];
        assert_eq!(
            std_stats.five_pity_label(Pool::Standard),
            "距上次五星未知（90 抽上限）· 缺少五星记录 · 已导入末尾至少 10 抽未出五星"
        );
        assert_eq!(
            std_stats.four_pity_label(),
            "距上次四星未知（10 抽保底上限）· 已导入末尾记录与保底规则不符"
        );
        assert_eq!(std_stats.recent_five_stars(), []);

        let beginner = vec![wish_json(
            "1",
            "10000034",
            Some("诺艾尔"),
            "100",
            Some("4"),
            None,
        )?];
        let beg_stats = &summarize(&beginner)?[&Pool::Beginner];
        assert_eq!(
            beg_stats.five_pity_label(Pool::Beginner),
            "新手祈愿最多 20 抽，两次十连各有角色保底"
        );
        Ok(())
    }

    #[test]
    fn reports_empty_statistics_and_spans_earliest_and_latest_dates() -> Result<(), String> {
        let empty = PoolStatistics::default();
        assert_eq!(empty.date_range_label(), "暂无记录");
        assert_eq!(empty.counts_label(), "5★ 0 · 4★ 0 · 3★ 0");
        assert_eq!(
            empty.distribution_label(),
            "稀有度占比：5★ 0.0% · 4★ 0.0% · 3★ 0.0%"
        );
        assert_eq!(empty.five_pity_ratio(Pool::Standard), 0.0);

        let mut early = wish_json("1", "11301", Some("冷刃"), "301", Some("3"), None)?;
        early.time = "2025-01-02 00:00:00".into();
        let mut late = wish_json("2", "10000002", Some("神里绫华"), "301", Some("5"), None)?;
        late.time = "2025-03-04 00:00:00".into();
        let stats = &summarize(&[late, early])?[&Pool::Character];
        assert_eq!(stats.date_range_label(), "2025-01-02 至 2025-03-04");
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
        Ok(())
    }
}
