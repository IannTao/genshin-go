//! Owned character roster UI over the shared roster store.

mod detail;
pub(crate) mod ui;

pub(crate) use genshin_go_core::roster::{Character, Talent, load, save_captured};

use crate::{
    encyclopedia::{Encyclopedia, EntryRef},
    game_proxy::GameProxyAccess,
    local_db::LocalDb,
    presets::auto_wear::AutoWearSession,
    profile::Profile,
};
use nsh_core::prelude::*;
use std::rc::Rc;

/// Runtime inputs needed to render the per-UID owned-character panel.
#[derive(Clone)]
pub(crate) struct RosterContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<Encyclopedia>,
    pub(crate) image_cache: Option<crate::image_cache::ImageCache>,
    pub(crate) open_home: Option<Rc<dyn Fn()>>,
    pub(crate) open_library: Rc<dyn Fn(EntryRef)>,
    pub(crate) game_proxy: GameProxyAccess,
    pub(crate) auto_wear: AutoWearSession,
}

/// Renders the per-UID owned-character roster panel.
pub(crate) fn section(context: RosterContext) -> View {
    ui::section(context)
}
