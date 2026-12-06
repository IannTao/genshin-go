//! First-party in-game agent for Genshin-Go.
//!
//! The launcher injects this crate as a `cdylib` at game start. On load the
//! agent starts a current-user-only named pipe and serves the private protocol
//! implemented by `genshin-go-proxy-protocol`. It answers read-only snapshots
//! and executes already resolved wear commands; it never opens a network
//! socket, captures packets, or fabricates server requests.

mod live;
mod server;
mod source;

#[cfg(target_os = "windows")]
mod windows_entry;

#[cfg(target_os = "windows")]
pub use windows_entry::DllMain;

#[cfg(test)]
mod tests;
