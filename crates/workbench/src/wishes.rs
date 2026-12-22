//! Wishes runtime backed by the shared wishes store and statistics.

pub(crate) use genshin_go_core::wishes::*;

pub(crate) mod bridge;
pub(crate) mod port;
pub use bridge::NativeWishes;
