//! Wire protocol shared with the first-party in-game agent.
//!
//! The actual types and framing live in the `genshin-go-proxy-protocol`
//! workspace crate so the injected agent and the launcher serialize identical
//! messages. This module re-exports them for the existing `game_proxy`
//! call sites and keeps the focused protocol tests next to the launcher.

pub use genshin_go_proxy_protocol::*;

#[cfg(test)]
mod tests;
