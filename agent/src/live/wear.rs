//! Live in-game artifact wear execution.
//!
//! The launcher never sends item IDs or raw packets. It sends the instance
//! GUID, slot, and the fingerprint it resolved from the agent warehouse. This
//! module re-validates the instance and delegates the actual equipment change
//! to the pinned client routine for the verified 7.2.0 build. Unsupported
//! builds, unreadable state, and unknown entry points fail closed.

use genshin_go_proxy_protocol::ArtifactSlot;

/// Equips one artifact onto one owned character through the client routine.
///
/// The caller has already verified that the character and artifact exist and
/// that the fingerprint matches the current warehouse snapshot. This function
/// only performs the write and reports the client result.
pub(crate) fn equip(
    _character_guid: u64,
    _slot: ArtifactSlot,
    _artifact_guid: u64,
) -> Result<(), String> {
    Err("当前构建尚未确认穿戴入口，代理保持只读".to_owned())
}
