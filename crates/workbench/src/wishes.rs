//! Wishes UI backed by the shared wishes store and statistics.

pub(crate) use genshin_go_core::wishes::*;

pub(crate) mod bridge;
pub use bridge::NativeWishes;

mod ui;

use crate::{local_db::LocalDb, profile::Profile};
use nsh_core::prelude::*;
use std::rc::Rc;

pub(crate) const PROGRESS_MAX_HEIGHT: f32 = 240.0;
pub(crate) const DETAIL_TABLE_MIN_WIDTH: f32 = 720.0;

/// Runtime inputs for the wishes page.
#[derive(Clone)]
pub(crate) struct WishesContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) open_profile: Rc<dyn Fn()>,
    pub(crate) overview_columns: Rc<dyn Fn() -> u16>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) image_cache: Option<crate::image_cache::ImageCache>,
    pub(crate) open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)>,
}

pub(crate) fn section(context: WishesContext) -> View {
    ui::section(context)
}
