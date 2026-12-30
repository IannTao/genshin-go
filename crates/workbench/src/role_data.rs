//! Per-domain role-data change notifications shared by category sync, history
//! deletion, profile/planner/growth domains and the encyclopedia data pack.
//!
//! `RoleDataRevisions` is the single revision source for cached role data.
//! Cache keys spell out the revisions they depend on; there are no manually
//! maintained invalidation lists. `docs/architecture/profile-domain.md` owns the
//! dependency table.

use nsh_core::prelude::{Signal, signal};
use std::cell::Cell;

/// Availability-aware encyclopedia pack revision used in cache keys.
///
/// The data pack is versioned, never represented by a capability `bool`: an
/// absent pack and a parsed pack at revision `N` are distinct cache identities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum DataRevision {
    /// The encyclopedia pack could not be opened or parsed.
    #[default]
    Unavailable,
    /// A valid pack is available at this monotonic revision.
    Pack(u64),
}

/// Domains whose persisted role data can change independently.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field names one independently persisted role-data domain"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RoleDataChanges {
    pub(crate) wishes: bool,
    pub(crate) achievements: bool,
    pub(crate) inventory: bool,
    pub(crate) growth: bool,
    pub(crate) roster: bool,
    pub(crate) planner: bool,
    pub(crate) presets: bool,
    pub(crate) data: bool,
}

impl RoleDataChanges {
    pub(crate) const fn none() -> Self {
        Self {
            wishes: false,
            achievements: false,
            inventory: false,
            growth: false,
            roster: false,
            planner: false,
            presets: false,
            data: false,
        }
    }

    pub(crate) const fn all() -> Self {
        Self {
            wishes: true,
            achievements: true,
            inventory: true,
            growth: true,
            roster: true,
            planner: true,
            presets: true,
            data: true,
        }
    }

    pub(crate) const fn growth_only() -> Self {
        Self {
            growth: true,
            ..Self::none()
        }
    }

    pub(crate) const fn planner_only() -> Self {
        Self {
            planner: true,
            ..Self::none()
        }
    }

    pub(crate) const fn presets_only() -> Self {
        Self {
            presets: true,
            ..Self::none()
        }
    }

    #[cfg(test)]
    pub(crate) const fn data_only() -> Self {
        Self {
            data: true,
            ..Self::none()
        }
    }
}

/// One immutable snapshot of every cache-relevant role-data revision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RoleDataStamp {
    pub(crate) roster: u64,
    pub(crate) growth: u64,
    pub(crate) inventory: u64,
    pub(crate) planner: u64,
    pub(crate) presets: u64,
    pub(crate) data: DataRevision,
}

/// One revision signal per role-data domain.
#[derive(Clone, Copy)]
pub(crate) struct RoleDataRevisions {
    pub(crate) wishes: Signal<u64>,
    pub(crate) achievements: Signal<u64>,
    pub(crate) inventory: Signal<u64>,
    pub(crate) growth: Signal<u64>,
    pub(crate) roster: Signal<u64>,
    pub(crate) planner: Signal<u64>,
    pub(crate) presets: Signal<u64>,
    pub(crate) data: Signal<DataRevision>,
}

thread_local! {
    /// Latest stamp for bridges whose cache handles (such as the inventory
    /// analysis caches) receive no revision reference of their own. Updated by
    /// every `RoleDataRevisions` creation/notification on the owning thread.
    static CURRENT_STAMP: Cell<RoleDataStamp> = const { Cell::new(RoleDataStamp {
        roster: 0,
        growth: 0,
        inventory: 0,
        planner: 0,
        presets: 0,
        data: DataRevision::Unavailable,
    }) };
}

/// Returns the latest role-data revision stamp on this thread.
pub(crate) fn current_stamp() -> RoleDataStamp {
    CURRENT_STAMP.with(Cell::get)
}

const fn next_data_revision(revision: DataRevision) -> DataRevision {
    match revision {
        DataRevision::Unavailable => DataRevision::Pack(1),
        DataRevision::Pack(current) => DataRevision::Pack(current.saturating_add(1)),
    }
}

fn publish_stamp(stamp: RoleDataStamp) {
    CURRENT_STAMP.with(|cell| cell.set(stamp));
}

impl RoleDataRevisions {
    pub(crate) fn new() -> Self {
        let revisions = Self {
            wishes: signal(0),
            achievements: signal(0),
            inventory: signal(0),
            growth: signal(0),
            roster: signal(0),
            planner: signal(0),
            presets: signal(0),
            data: signal(DataRevision::Unavailable),
        };
        publish_stamp(RoleDataStamp::default());
        revisions
    }

    /// Reads every revision without touching reactive state, so domain getters
    /// called from TSX effects can read cache keys without a reactive runtime.
    #[expect(
        clippy::unused_self,
        reason = "revision stamps read naturally from the revision bundle used to build cache keys"
    )]
    pub(crate) fn stamp(self) -> RoleDataStamp {
        current_stamp()
    }

    /// Reads every revision while registering reactive dependencies.
    pub(crate) fn tracked_stamp(self) -> RoleDataStamp {
        RoleDataStamp {
            roster: self.roster.get(),
            growth: self.growth.get(),
            inventory: self.inventory.get(),
            planner: self.planner.get(),
            presets: self.presets.get(),
            data: self.data.get(),
        }
    }

    /// Advances exactly the revision signals named by `changes`.
    pub(crate) fn notify(self, changes: RoleDataChanges) {
        CURRENT_STAMP.with(|cell| {
            let mut stamp = cell.get();
            if changes.inventory {
                stamp.inventory = stamp.inventory.wrapping_add(1);
            }
            if changes.growth {
                stamp.growth = stamp.growth.wrapping_add(1);
            }
            if changes.roster {
                stamp.roster = stamp.roster.wrapping_add(1);
            }
            if changes.planner {
                stamp.planner = stamp.planner.wrapping_add(1);
            }
            if changes.presets {
                stamp.presets = stamp.presets.wrapping_add(1);
            }
            if changes.data {
                stamp.data = next_data_revision(stamp.data);
            }
            cell.set(stamp);
        });
        if changes.wishes {
            self.wishes.update(|revision| *revision += 1);
        }
        if changes.achievements {
            self.achievements.update(|revision| *revision += 1);
        }
        if changes.inventory {
            self.inventory.update(|revision| *revision += 1);
        }
        if changes.growth {
            self.growth.update(|revision| *revision += 1);
        }
        if changes.roster {
            self.roster.update(|revision| *revision += 1);
        }
        if changes.planner {
            self.planner.update(|revision| *revision += 1);
        }
        if changes.presets {
            self.presets.update(|revision| *revision += 1);
        }
        if changes.data {
            let next = current_stamp().data;
            self.data.set(next);
        }
    }

    /// Updates the non-reactive stamp for the encyclopedia pack revision
    /// without touching reactive signals (safe for getters outside a runtime).
    #[expect(
        clippy::unused_self,
        reason = "data revision observation uses the shared role-data revision bundle API"
    )]
    pub(crate) fn observe_data_revision(self, revision: DataRevision) {
        CURRENT_STAMP.with(|cell| {
            let mut stamp = cell.get();
            if stamp.data != revision {
                stamp.data = revision;
                cell.set(stamp);
            }
        });
    }

    /// Synchronizes the encyclopedia pack revision where a reactive runtime is
    /// available, updating both the shared stamp and the `data` signal.
    pub(crate) fn sync_data(self, revision: DataRevision) {
        self.observe_data_revision(revision);
        if self.data.get_untracked() != revision {
            self.data.set(revision);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_sets_cover_only_their_domains() {
        assert_eq!(RoleDataChanges::none(), RoleDataChanges::default());
        assert!(RoleDataChanges::all().wishes);
        assert!(RoleDataChanges::all().achievements);
        assert!(RoleDataChanges::all().inventory);
        assert!(RoleDataChanges::all().growth);
        assert!(RoleDataChanges::all().roster);
        assert!(RoleDataChanges::all().planner);
        assert!(RoleDataChanges::all().presets);
        assert!(RoleDataChanges::all().data);
        assert_eq!(
            RoleDataChanges::growth_only(),
            RoleDataChanges {
                growth: true,
                ..RoleDataChanges::none()
            }
        );
        assert_eq!(
            RoleDataChanges::planner_only(),
            RoleDataChanges {
                planner: true,
                ..RoleDataChanges::none()
            }
        );
        assert_eq!(
            RoleDataChanges::presets_only(),
            RoleDataChanges {
                presets: true,
                ..RoleDataChanges::none()
            }
        );
        assert_eq!(
            RoleDataChanges::data_only(),
            RoleDataChanges {
                data: true,
                ..RoleDataChanges::none()
            }
        );
    }

    #[test]
    fn notify_advances_only_named_revisions_and_current_stamp() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let revisions = RoleDataRevisions::new();
        let before = revisions.stamp();
        assert_eq!(before, current_stamp());
        revisions.notify(RoleDataChanges {
            growth: true,
            planner: true,
            presets: true,
            data: true,
            ..RoleDataChanges::none()
        });
        let after = revisions.stamp();
        assert_eq!(after.roster, before.roster);
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.growth, before.growth + 1);
        assert_eq!(after.planner, before.planner + 1);
        assert_eq!(after.presets, before.presets + 1);
        assert_eq!(after.data, DataRevision::Pack(1));
        assert_eq!(current_stamp(), after);

        revisions.notify(RoleDataChanges {
            inventory: true,
            roster: true,
            ..RoleDataChanges::none()
        });
        let after_role_data = revisions.stamp();
        assert_eq!(after_role_data.inventory, after.inventory + 1);
        assert_eq!(after_role_data.roster, after.roster + 1);
        assert_eq!(after_role_data.growth, after.growth);

        revisions.sync_data(DataRevision::Pack(7));
        assert_eq!(revisions.stamp().data, DataRevision::Pack(7));
        revisions.sync_data(DataRevision::Unavailable);
        assert_eq!(revisions.stamp().data, DataRevision::Unavailable);
    }
}
