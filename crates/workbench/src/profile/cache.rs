//! Shared read-only role snapshot cache.
//!
//! Every cached value carries an explicit key derived from the role-data
//! revisions it actually depends on (plus UID, selection, proxy status and UI
//! generation). There is no separate invalidation list: when a revision moves,
//! the next lookup builds a different key and misses. The cache is read-only
//! from the domain bridges' point of view; callers only pass keys and
//! first-miss builders.
//!
//! Ownership and dependency matrix: `docs/architecture/profile-domain.md`.

use crate::inventory::EquipmentProjection;
use crate::role_data::DataRevision;
use genshin_go_core::game_proxy::GameProxyStatus;
use genshin_go_core::local_db::LocalDb;
use genshin_go_core::roster::{self, Roster};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

struct RosterSourceEntry {
    uid: String,
    roster_revision: u64,
    value: Result<Option<Rc<Roster>>, String>,
}

struct EquipmentEntry {
    uid: String,
    inventory_revision: u64,
    value: Result<Rc<EquipmentProjection>, String>,
}

/// Cache key for roster cards (names, icons and equipped summaries).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RosterCardsKey {
    pub(crate) uid: String,
    pub(crate) roster_revision: u64,
    pub(crate) inventory_revision: u64,
    pub(crate) data: DataRevision,
}

struct RosterCardsEntry {
    key: RosterCardsKey,
    source_ms: Option<i64>,
    value: Value,
}

/// Cache key for one selected character detail projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DetailKey {
    pub(crate) uid: String,
    pub(crate) identity: String,
    pub(crate) roster_revision: u64,
    pub(crate) inventory_revision: u64,
    pub(crate) presets_revision: u64,
    pub(crate) data: DataRevision,
    pub(crate) ui_revision: u64,
    pub(crate) proxy_status: GameProxyStatus,
    pub(crate) proxy_event_revision: u64,
}

struct DetailEntry {
    key: DetailKey,
    source_ms: Option<i64>,
    value: Value,
}

/// Cache key for the profile tab badge counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CountsKey {
    pub(crate) uid: String,
    pub(crate) growth_revision: u64,
    pub(crate) presets_revision: u64,
}

struct CountsEntry {
    key: CountsKey,
    value: Value,
}

/// Cache key for the artifact planner projection (including resource planning).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlannerKey {
    pub(crate) uid: Option<String>,
    pub(crate) roster_revision: u64,
    pub(crate) inventory_revision: u64,
    pub(crate) planner_revision: u64,
    pub(crate) data: DataRevision,
    pub(crate) state_revision: u64,
}

struct PlannerEntry {
    key: PlannerKey,
    value: Value,
}

/// Cache key for the growth dashboard projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GrowthDashboardKey {
    pub(crate) uid: String,
    pub(crate) roster_revision: u64,
    pub(crate) growth_revision: u64,
    pub(crate) inventory_revision: u64,
    pub(crate) data: DataRevision,
    pub(crate) local_day: String,
}

struct GrowthDashboardEntry {
    key: GrowthDashboardKey,
    value: Value,
}

/// Cache families observed by deterministic hit/miss assertions in tests.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum CacheFamily {
    RosterSource,
    Equipment,
    RosterCards,
    Detail,
    Counts,
    Planner,
    GrowthDashboard,
}

#[cfg(test)]
impl CacheFamily {
    const COUNT: usize = 7;

    fn index(self) -> usize {
        match self {
            Self::RosterSource => 0,
            Self::Equipment => 1,
            Self::RosterCards => 2,
            Self::Detail => 3,
            Self::Counts => 4,
            Self::Planner => 5,
            Self::GrowthDashboard => 6,
        }
    }
}

/// Per-instance cache hit/miss counters used by deterministic reuse tests.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CacheStats {
    hits: [u64; CacheFamily::COUNT],
    misses: [u64; CacheFamily::COUNT],
}

#[cfg(test)]
impl CacheStats {
    pub(crate) fn hits(&self, family: CacheFamily) -> u64 {
        self.hits[family.index()]
    }

    pub(crate) fn misses(&self, family: CacheFamily) -> u64 {
        self.misses[family.index()]
    }
}

#[derive(Default)]
pub(crate) struct RoleSnapshotCache {
    roster_source: RefCell<Option<RosterSourceEntry>>,
    equipment: RefCell<Option<EquipmentEntry>>,
    roster_cards: RefCell<Option<RosterCardsEntry>>,
    detail: RefCell<Option<DetailEntry>>,
    counts: RefCell<Option<CountsEntry>>,
    planner: RefCell<Option<PlannerEntry>>,
    growth_dashboard: RefCell<Option<GrowthDashboardEntry>>,
    #[cfg(test)]
    stats: std::cell::Cell<CacheStats>,
}

impl RoleSnapshotCache {
    #[cfg(test)]
    pub(crate) fn reset_stats(&self) {
        self.stats.set(CacheStats::default());
    }

    #[cfg(test)]
    pub(crate) fn stats(&self) -> CacheStats {
        self.stats.get()
    }

    #[cfg(test)]
    fn record_hit(&self, family: CacheFamily) {
        let mut stats = self.stats.get();
        stats.hits[family.index()] += 1;
        self.stats.set(stats);
    }

    #[cfg(test)]
    fn record_miss(&self, family: CacheFamily) {
        let mut stats = self.stats.get();
        stats.misses[family.index()] += 1;
        self.stats.set(stats);
    }

    /// Loads a cached raw roster for `(uid, roster_revision)`.
    pub(crate) fn roster_source(
        &self,
        db: &LocalDb,
        uid: &str,
        roster_revision: u64,
    ) -> Result<Option<Rc<Roster>>, String> {
        if let Some(entry) = self.roster_source.borrow().as_ref()
            && entry.uid == uid
            && entry.roster_revision == roster_revision
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::RosterSource);
            return entry.value.clone();
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::RosterSource);
        let value = roster::load(db, uid).map(|loaded| loaded.map(Rc::new));
        *self.roster_source.borrow_mut() = Some(RosterSourceEntry {
            uid: uid.to_owned(),
            roster_revision,
            value: value.clone(),
        });
        value
    }

    /// Loads a cached equipment projection for `(uid, inventory_revision)`.
    pub(crate) fn equipment(
        &self,
        db: &LocalDb,
        uid: &str,
        inventory_revision: u64,
    ) -> Result<Rc<EquipmentProjection>, String> {
        if let Some(entry) = self.equipment.borrow().as_ref()
            && entry.uid == uid
            && entry.inventory_revision == inventory_revision
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::Equipment);
            return entry.value.clone();
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::Equipment);
        let value = crate::inventory::equipment_projection(db, uid).map(Rc::new);
        *self.equipment.borrow_mut() = Some(EquipmentEntry {
            uid: uid.to_owned(),
            inventory_revision,
            value: value.clone(),
        });
        value
    }

    /// Returns cached roster cards for `key`, building on miss.
    pub(crate) fn roster_cards(
        &self,
        key: RosterCardsKey,
        compute: impl FnOnce() -> (Option<i64>, Value),
    ) -> (Option<i64>, Value) {
        if let Some(entry) = self.roster_cards.borrow().as_ref()
            && entry.key == key
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::RosterCards);
            return (entry.source_ms, entry.value.clone());
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::RosterCards);
        let (source_ms, value) = compute();
        *self.roster_cards.borrow_mut() = Some(RosterCardsEntry {
            key,
            source_ms,
            value: value.clone(),
        });
        (source_ms, value)
    }

    /// Returns the cached detail projection for `key`, building on miss.
    pub(crate) fn detail(
        &self,
        key: DetailKey,
        compute: impl FnOnce() -> (Option<i64>, Value),
    ) -> (Option<i64>, Value) {
        if let Some(entry) = self.detail.borrow().as_ref()
            && entry.key == key
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::Detail);
            return (entry.source_ms, entry.value.clone());
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::Detail);
        let (source_ms, value) = compute();
        *self.detail.borrow_mut() = Some(DetailEntry {
            key,
            source_ms,
            value: value.clone(),
        });
        (source_ms, value)
    }

    /// Returns cached count badges for `key`, building on miss.
    pub(crate) fn counts(&self, key: CountsKey, compute: impl FnOnce() -> Value) -> Value {
        if let Some(entry) = self.counts.borrow().as_ref()
            && entry.key == key
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::Counts);
            return entry.value.clone();
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::Counts);
        let value = compute();
        *self.counts.borrow_mut() = Some(CountsEntry {
            key,
            value: value.clone(),
        });
        value
    }

    /// Returns the cached planner projection for `key`, building on miss.
    pub(crate) fn planner(&self, key: PlannerKey, compute: impl FnOnce() -> Value) -> Value {
        if let Some(entry) = self.planner.borrow().as_ref()
            && entry.key == key
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::Planner);
            return entry.value.clone();
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::Planner);
        let value = compute();
        *self.planner.borrow_mut() = Some(PlannerEntry {
            key,
            value: value.clone(),
        });
        value
    }

    /// Returns the cached growth dashboard for `key`, building on miss.
    pub(crate) fn growth_dashboard(
        &self,
        key: GrowthDashboardKey,
        compute: impl FnOnce() -> Value,
    ) -> Value {
        if let Some(entry) = self.growth_dashboard.borrow().as_ref()
            && entry.key == key
        {
            #[cfg(test)]
            self.record_hit(CacheFamily::GrowthDashboard);
            return entry.value.clone();
        }
        #[cfg(test)]
        self.record_miss(CacheFamily::GrowthDashboard);
        let value = compute();
        *self.growth_dashboard.borrow_mut() = Some(GrowthDashboardEntry {
            key,
            value: value.clone(),
        });
        value
    }
}
