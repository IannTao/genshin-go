//! Per-domain role-data change notifications shared by category sync and history deletion.

use nsh_core::prelude::{Signal, signal};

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
}

impl RoleDataChanges {
    pub(crate) const fn none() -> Self {
        Self {
            wishes: false,
            achievements: false,
            inventory: false,
            growth: false,
            roster: false,
        }
    }

    pub(crate) const fn all() -> Self {
        Self {
            wishes: true,
            achievements: true,
            inventory: true,
            growth: true,
            roster: true,
        }
    }

    pub(crate) const fn roster() -> Self {
        Self {
            wishes: false,
            achievements: false,
            inventory: false,
            growth: false,
            roster: true,
        }
    }
}

/// One revision signal per role-data domain.
#[derive(Clone, Copy)]
pub(crate) struct RoleDataRevisions {
    pub(crate) wishes: Signal<u64>,
    pub(crate) achievements: Signal<u64>,
    pub(crate) inventory: Signal<u64>,
    pub(crate) growth: Signal<u64>,
    pub(crate) roster: Signal<u64>,
}

impl RoleDataRevisions {
    pub(crate) fn new() -> Self {
        Self {
            wishes: signal(0),
            achievements: signal(0),
            inventory: signal(0),
            growth: signal(0),
            roster: signal(0),
        }
    }

    /// Advances exactly the revision signals named by `changes`.
    pub(crate) fn notify(self, changes: RoleDataChanges) {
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

        let roster = RoleDataChanges::roster();
        assert!(roster.roster);
        assert!(!roster.wishes);
        assert!(!roster.achievements);
        assert!(!roster.inventory);
        assert!(!roster.growth);
    }
}
