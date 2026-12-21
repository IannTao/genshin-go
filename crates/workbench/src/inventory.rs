//! Inventory snapshot UI for the shared inventory store.

pub(crate) use genshin_go_core::inventory::*;

pub(crate) mod bridge;
mod ui;

use crate::{launcher::MiyoushePort, local_db::LocalDb, profile::Profile};
use nsh_core::prelude::*;
use std::rc::Rc;

/// Runtime inputs for the inventory page.
#[derive(Clone)]
pub(crate) struct InventoryContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) image_cache: Option<crate::image_cache::ImageCache>,
    pub(crate) miyoushe: Rc<dyn MiyoushePort>,
    pub(crate) open_profile: Rc<dyn Fn()>,
    pub(crate) open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)>,
}

pub(crate) fn section(context: InventoryContext) -> View {
    ui::section(context)
}
