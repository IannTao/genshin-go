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
}
