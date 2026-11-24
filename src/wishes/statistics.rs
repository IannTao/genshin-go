use super::archive::{ItemKind, Pool, Rarity, Wish};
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

/// Describes one 5-star pull recorded in a pool's history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RecentFiveStar {
    name: String,
    cost: FiveStarCost,
}

impl RecentFiveStar {
    /// Formats the 5-star item name and its exact or minimum pull cost.
    pub(super) fn label(&self) -> String {
        match self.cost {
            FiveStarCost::Exact(draws) => format!("{}（{draws} 抽）", self.name),
            FiveStarCost::AtLeast(draws) => format!("{}（至少 {draws} 抽）", self.name),
        }
    }
}

/// Summarizes the saved records and the observed end of one wish pool's history.
#[derive(Default)]
pub(super) struct PoolStatistics {
    three: usize,
    four: usize,
    five: usize,
    unknown: usize,
    five_pity: PityCounter,
    four_pity: PityCounter,
    four_plus_pity: PityCounter,
    recent_five_stars: Vec<RecentFiveStar>,
}

impl PoolStatistics {
    fn add(&mut self, rarity: Rarity) {
        let count = match rarity {
            Rarity::Three => &mut self.three,
            Rarity::Four => &mut self.four,
            Rarity::Five => &mut self.five,
            Rarity::Unknown => &mut self.unknown,
        };
        *count += 1;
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

    /// Returns the total imported draws in this pool.
    pub(super) fn total(&self) -> usize {
        self.five + self.four + self.three + self.unknown
    }

    /// Returns `(five, four, three, unknown)` draw counts in this pool.
    pub(super) fn counts(&self) -> (usize, usize, usize, usize) {
        (self.five, self.four, self.three, self.unknown)
    }

    /// Returns the 5-star records in this pool, newest first.
    pub(super) fn recent_five_stars(&self) -> &[RecentFiveStar] {
        &self.recent_five_stars
    }

    /// Formats the counts of distinct imported draws by rarity.
    pub(super) fn rarity_label(&self, pool: Pool) -> String {
        let (five, four, three, unknown) = self.counts();
        let total = self.total();
        format!(
            "{} · 已导入 {total} 抽 · 5 星 {five} · 4 星 {four} · 3 星 {three} · 星级未知 {unknown}",
            pool.label()
        )
    }

    /// Formats the rarity percentage breakdown for this pool.
    pub(super) fn distribution_label(&self) -> String {
        let (five, four, three, unknown) = self.counts();
        let total = self.total();
        if unknown > 0 {
            format!(
                "稀有度分布：5 星 {} · 4 星 {} · 3 星 {} · 未知 {}",
                percentage_label(five, total),
                percentage_label(four, total),
                percentage_label(three, total),
                percentage_label(unknown, total),
            )
        } else {
            format!(
                "稀有度分布：5 星 {} · 4 星 {} · 3 星 {}",
                percentage_label(five, total),
                percentage_label(four, total),
                percentage_label(three, total),
            )
        }
    }

    /// Describes an estimate or the observed limit of the available 5-star guarantee history.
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

    /// Returns proportional widths in `0.0..=1.0` for `[five, four, three, unknown]` rarities.
    pub(super) fn rarity_ratios(&self) -> [f32; 4] {
        let total = self.total();
        [self.five, self.four, self.three, self.unknown].map(|count| ratio_width(count, total))
    }

    /// Describes an estimate or observed limit of the 10-pull 4-star guarantee.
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

/// Summarizes all saved wishes for one UID in newest-first order.
pub(super) fn summarize(records: &[Wish]) -> Result<BTreeMap<Pool, PoolStatistics>, String> {
    let mut pools = BTreeMap::<Pool, PoolStatistics>::new();
    for wish in records {
        let pool = wish.pool().ok_or("已保存的祈愿记录包含未知卡池")?;
        pools.entry(pool).or_default().add(wish.rarity());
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

/// Identifies the record browsing view inside the Wishes module.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RecordView {
    History,
    Characters,
    Weapons,
}

/// Filters saved wish records by item view, pool, and keyword query.
pub(super) struct RecordFilter {
    pub(super) view: RecordView,
    pub(super) pool: Option<Pool>,
    pub(super) query: String,
}

/// Returns records matching the active view, optional pool filter, and search query.
pub(super) fn filter_records<'a>(records: &'a [Wish], filter: &RecordFilter) -> Vec<&'a Wish> {
    records
        .iter()
        .filter(|wish| match filter.view {
            RecordView::History => true,
            RecordView::Characters => wish.item_kind() == ItemKind::Character,
            RecordView::Weapons => wish.item_kind() == ItemKind::Weapon,
        })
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
        // Newest-first: 3★ (301), 4★ (400), 5★ Keqing (400), 3★ (301), 5★ Ayaka (301), 3★ (301)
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
        assert_eq!(
            char_stats.rarity_label(Pool::Character),
            "角色活动祈愿 · 已导入 6 抽 · 5 星 2 · 4 星 1 · 3 星 3 · 星级未知 0"
        );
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
        // Case A: [5★, 3★ x 9, 4★] (newest-first) -> 5★ delayed 4★ to 10 draws, not a rule violation!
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

        // Case B: Chronicled/Lightrace (500) with unknown rank between two 5★s and trailing 3★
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

        // Case C: Missing 5★ & 10 consecutive 3★ draws in Standard pool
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

        // Case D: Beginner pool and rule violation for 5★ limit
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
    fn filters_records_by_view_pool_and_keyword() -> Result<(), String> {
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

        let char_only = filter_records(
            &records,
            &RecordFilter {
                view: RecordView::Characters,
                pool: None,
                query: String::new(),
            },
        );
        assert_eq!(
            char_only.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
            vec!["4", "2"]
        );

        let weapon_in_weapon_pool = filter_records(
            &records,
            &RecordFilter {
                view: RecordView::Weapons,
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
                view: RecordView::History,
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
