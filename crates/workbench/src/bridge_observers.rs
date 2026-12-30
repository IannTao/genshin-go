//! Observation callbacks injected into production bridges by isolated fixtures.
//!
//! Production builds never compile this module; the `fixture` host supplies
//! callbacks through `WorkbenchRuntime` instead of production bridges calling
//! fixture modules directly (ADR-0005).

use std::rc::Rc;

/// Optional bridge call observers installed only by the isolated fixture host.
#[derive(Clone, Default)]
pub(crate) struct BridgeObservers {
    inventory_browse: Option<Rc<dyn Fn()>>,
    achievements_browse: Option<Rc<dyn Fn()>>,
    profile_snapshot: Option<Rc<dyn Fn()>>,
    profile_planner: Option<Rc<dyn Fn()>>,
    profile_roster_card: Option<Rc<dyn Fn()>>,
    profile_detail: Option<Rc<dyn Fn()>>,
    profile_select_request: Option<Rc<dyn Fn()>>,
    profile_select_duration: Option<Rc<dyn Fn(u64)>>,
    growth_plans_request: Option<Rc<dyn Fn()>>,
    growth_dashboard_request: Option<Rc<dyn Fn()>>,
}

impl BridgeObservers {
    /// Installs the inventory browse observer.
    pub(crate) fn with_inventory_browse(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.inventory_browse = Some(observer);
        self
    }

    /// Installs the achievement browse observer.
    pub(crate) fn with_achievements_browse(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.achievements_browse = Some(observer);
        self
    }

    /// Installs the profile snapshot observer.
    pub(crate) fn with_profile_snapshot(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.profile_snapshot = Some(observer);
        self
    }

    /// Installs the planner recompute observer.
    pub(crate) fn with_profile_planner(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.profile_planner = Some(observer);
        self
    }

    /// Installs the roster card projection observer.
    pub(crate) fn with_profile_roster_card(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.profile_roster_card = Some(observer);
        self
    }

    /// Installs the detail projection observer.
    pub(crate) fn with_profile_detail(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.profile_detail = Some(observer);
        self
    }

    /// Installs the character select request observer.
    pub(crate) fn with_profile_select_request(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.profile_select_request = Some(observer);
        self
    }

    /// Installs the character select duration observer.
    pub(crate) fn with_profile_select_duration(mut self, observer: Rc<dyn Fn(u64)>) -> Self {
        self.profile_select_duration = Some(observer);
        self
    }

    /// Installs the growth plans request observer.
    pub(crate) fn with_growth_plans_request(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.growth_plans_request = Some(observer);
        self
    }

    /// Installs the growth dashboard request observer.
    pub(crate) fn with_growth_dashboard_request(mut self, observer: Rc<dyn Fn()>) -> Self {
        self.growth_dashboard_request = Some(observer);
        self
    }

    /// Notifies the observer that the inventory bridge handled one browse read.
    pub(crate) fn inventory_browse(&self) {
        if let Some(observer) = &self.inventory_browse {
            observer();
        }
    }

    /// Notifies the observer that the achievement bridge handled one browse read.
    pub(crate) fn achievements_browse(&self) {
        if let Some(observer) = &self.achievements_browse {
            observer();
        }
    }

    /// Notifies the observer that one profile snapshot was computed.
    pub(crate) fn profile_snapshot(&self) {
        if let Some(observer) = &self.profile_snapshot {
            observer();
        }
    }

    /// Notifies the observer that the planner projection was recomputed.
    pub(crate) fn profile_planner(&self) {
        if let Some(observer) = &self.profile_planner {
            observer();
        }
    }

    /// Notifies the observer that one roster card was projected.
    pub(crate) fn profile_roster_card(&self) {
        if let Some(observer) = &self.profile_roster_card {
            observer();
        }
    }

    /// Notifies the observer that one detail projection was computed.
    pub(crate) fn profile_detail(&self) {
        if let Some(observer) = &self.profile_detail {
            observer();
        }
    }

    /// Notifies the observer that a character select request started.
    pub(crate) fn profile_select_request(&self) {
        if let Some(observer) = &self.profile_select_request {
            observer();
        }
    }

    /// Notifies the observer that a character select request completed.
    pub(crate) fn profile_select_duration(&self, elapsed_ms: u64) {
        if let Some(observer) = &self.profile_select_duration {
            observer(elapsed_ms);
        }
    }

    /// Notifies the observer that the growth plans projection was requested.
    pub(crate) fn growth_plans_request(&self) {
        if let Some(observer) = &self.growth_plans_request {
            observer();
        }
    }

    /// Notifies the observer that the growth dashboard was requested.
    pub(crate) fn growth_dashboard_request(&self) {
        if let Some(observer) = &self.growth_dashboard_request {
            observer();
        }
    }
}
