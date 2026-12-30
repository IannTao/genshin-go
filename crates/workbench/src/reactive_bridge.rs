//! Shared reactive bridge publishing and listener lifecycle (C2 / #338).
//!
//! Every native bridge module installs its bridge state here, computes one
//! pure snapshot, and lets this module decide whether the snapshot changed,
//! stamp a monotonic revision, and post it to subscribed TSX listeners.
//!
//! The contract is documented in `docs/architecture/reactive-bridge.md`:
//!
//! - snapshots are compared as pure values before any revision advances;
//! - while no listener is registered the mounted effect only reads the
//!   bridge's lightweight dependency probe (`watch`) and never computes or
//!   serializes a snapshot;
//! - listeners share one token registry with `unsubscribe` and panic-isolated
//!   delivery, dropping a listener whose callback panics;
//! - listener dispatch happens from the mounted reactive effect, never from a
//!   synchronous native module call, so JS signal callbacks always run in a
//!   reactive turn.

use nsh_core::prelude::*;
use std::{
    any::{Any, TypeId},
    cell::{Cell, RefCell},
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

/// One bridge channel: a marker type tying a bridge implementation to its
/// snapshot wire shape and per-channel state.
pub(crate) trait ReactiveChannel: 'static {
    /// Bridge state installed for this channel.
    type Bridge: Clone + 'static;
    /// Pure snapshot compared before publishing.
    type Snapshot: Clone + PartialEq + 'static;

    /// Returns the wire snapshot with the channel revision stamped. Channels
    /// whose snapshot has no revision field use the default clone.
    fn stamp(snapshot: &Self::Snapshot, revision: u64) -> Self::Snapshot {
        let _ = revision;
        snapshot.clone()
    }
}

struct ListenerEntry<P> {
    token: u32,
    listener: Listener<P>,
}

struct Listener<P>(Rc<dyn Fn(P)>);

impl<P> Clone for Listener<P> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<P: 'static> Listener<P> {
    fn new(notify: impl Fn(P) + 'static) -> Self {
        Self(Rc::new(notify))
    }

    fn post(&self, snapshot: P) {
        (self.0)(snapshot);
    }
}

impl<P> Clone for ListenerEntry<P> {
    fn clone(&self) -> Self {
        Self {
            token: self.token,
            listener: self.listener.clone(),
        }
    }
}

struct ChannelState<C: ReactiveChannel> {
    bridge: Option<C::Bridge>,
    revision: u64,
    last: Option<C::Snapshot>,
    /// Snapshot staged by an action/subscribe call waiting for the mounted
    /// effect to dispatch it on the next reactive turn.
    pending: Option<C::Snapshot>,
}

impl<C: ReactiveChannel> Default for ChannelState<C> {
    fn default() -> Self {
        Self {
            bridge: None,
            revision: 0,
            last: None,
            pending: None,
        }
    }
}

struct ListenerSlot<C: ReactiveChannel>(Vec<ListenerEntry<C::Snapshot>>);

impl<C: ReactiveChannel> Default for ListenerSlot<C> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<C: ReactiveChannel> Clone for ListenerSlot<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

thread_local! {
    /// Bridge and listener state is read by synchronous native module methods
    /// (which run without an entered Rust reactive graph), so it lives in a
    /// plain per-channel thread-local map rather than a reactive global.
    static CHANNELS: RefCell<HashMap<TypeId, Box<dyn Any>>> = RefCell::new(HashMap::new());
    static NEXT_LISTENER_TOKEN: Cell<u32> = const { Cell::new(1) };
}

fn with_channel_state<C: ReactiveChannel, R>(f: impl FnOnce(&mut ChannelState<C>) -> R) -> R {
    CHANNELS.with(|channels| {
        let mut channels = channels.borrow_mut();
        let entry = channels
            .entry(TypeId::of::<C>())
            .or_insert_with(|| Box::new(ChannelState::<C>::default()));
        match entry.downcast_mut::<ChannelState<C>>() {
            Some(state) => f(state),
            None => unreachable!("reactive channel state type matches"),
        }
    })
}

fn next_token() -> u32 {
    NEXT_LISTENER_TOKEN.with(|next| {
        let token = next.get();
        next.set(token.wrapping_add(1).max(1));
        token
    })
}

/// Installs the bridge state for channel `C`.
pub(crate) fn install<C: ReactiveChannel>(bridge: C::Bridge) {
    with_channel_state::<C, _>(|state| state.bridge = Some(bridge));
}

/// Returns the installed bridge state without touching reactive state.
pub(crate) fn current_bridge<C: ReactiveChannel>() -> Option<C::Bridge> {
    with_channel_state::<C, _>(|state| state.bridge.clone())
}

/// Compares a pure snapshot with the last published one, increments and
/// stamps the channel revision only when it changed, and stages the snapshot
/// for the mounted effect to dispatch on its next reactive turn.
pub(crate) fn publish<C: ReactiveChannel>(pure: &C::Snapshot) -> C::Snapshot {
    let has_listeners = global::<ListenerSlot<C>>().with_untracked(|slot| !slot.0.is_empty());
    with_channel_state::<C, _>(|state| {
        if let Some(last) = &state.last
            && last == pure
        {
            return C::stamp(last, state.revision);
        }
        state.revision = state.revision.wrapping_add(1).max(1);
        state.last = Some(pure.clone());
        let snapshot = C::stamp(pure, state.revision);
        if has_listeners {
            state.pending = Some(snapshot.clone());
        } else {
            state.pending = None;
        }
        snapshot
    })
}

/// Called by the mounted notification effect: returns a snapshot only when it
/// must be dispatched from this reactive turn.
fn publish_for_effect<C: ReactiveChannel>(pure: &C::Snapshot) -> Option<C::Snapshot> {
    with_channel_state::<C, _>(|state| {
        if let Some(last) = &state.last
            && last == pure
        {
            return state.pending.take();
        }
        state.revision = state.revision.wrapping_add(1).max(1);
        state.last = Some(pure.clone());
        let snapshot = C::stamp(pure, state.revision);
        state.pending = None;
        Some(snapshot)
    })
}

fn listeners<C: ReactiveChannel>() -> Vec<ListenerEntry<C::Snapshot>> {
    global::<ListenerSlot<C>>().with_untracked(|slot| slot.0.clone())
}

fn has_listeners<C: ReactiveChannel>() -> bool {
    global::<ListenerSlot<C>>().with_untracked(|slot| !slot.0.is_empty())
}

fn dispatch<C: ReactiveChannel>(snapshot: &C::Snapshot) {
    let listeners = listeners::<C>();
    if listeners.is_empty() {
        return;
    }
    let mut failed = Vec::new();
    for entry in listeners {
        let posted = catch_unwind(AssertUnwindSafe(|| entry.listener.post(snapshot.clone())));
        if posted.is_err() {
            log::warn!("桥接通知监听器发生 panic，已移除该监听器");
            failed.push(entry.token);
        }
    }
    if !failed.is_empty() {
        global::<ListenerSlot<C>>().update(|slot| {
            slot.0.retain(|entry| !failed.contains(&entry.token));
        });
    }
}

fn register<C: ReactiveChannel>(listener: Listener<C::Snapshot>) -> u32 {
    let token = next_token();
    global::<ListenerSlot<C>>().update(|slot| {
        slot.0.push(ListenerEntry { token, listener });
    });
    token
}

/// Registers one listener and returns its token plus the current stamped
/// snapshot.
pub(crate) fn subscribe<C: ReactiveChannel>(
    listener: Callback<C::Snapshot>,
    fallback: C::Snapshot,
    compute: impl FnOnce(&C::Bridge) -> C::Snapshot,
) -> (u32, C::Snapshot)
where
    C::Snapshot: JsValue,
{
    subscribe_listener::<C>(
        Listener::new(move |snapshot| listener.post(snapshot)),
        fallback,
        compute,
    )
}

fn subscribe_listener<C: ReactiveChannel>(
    listener: Listener<C::Snapshot>,
    fallback: C::Snapshot,
    compute: impl FnOnce(&C::Bridge) -> C::Snapshot,
) -> (u32, C::Snapshot) {
    let snapshot = if let Some(bridge) = current_bridge::<C>() {
        publish::<C>(&compute(&bridge))
    } else {
        fallback
    };
    let token = register::<C>(listener);
    (token, snapshot)
}

/// Releases the listener registered under `token`.
pub(crate) fn unsubscribe<C: ReactiveChannel>(token: u32) {
    let slot = global::<ListenerSlot<C>>();
    let present = slot.with_untracked(|slot| slot.0.iter().any(|entry| entry.token == token));
    if present {
        slot.update(|slot| slot.0.retain(|entry| entry.token != token));
    }
    if !has_listeners::<C>() {
        with_channel_state::<C, _>(|state| state.pending = None);
    }
}

/// Applies one bridge mutation and publishes the resulting pure snapshot.
pub(crate) fn with_bridge<C: ReactiveChannel>(
    fallback: C::Snapshot,
    change: impl FnOnce(&C::Bridge),
    compute: impl FnOnce(&C::Bridge) -> C::Snapshot,
) -> C::Snapshot {
    let Some(bridge) = current_bridge::<C>() else {
        return fallback;
    };
    change(&bridge);
    publish::<C>(&compute(&bridge))
}

/// Computes and publishes the current snapshot, or returns `fallback` when no
/// bridge is installed.
pub(crate) fn current<C: ReactiveChannel>(
    fallback: C::Snapshot,
    compute: impl FnOnce(&C::Bridge) -> C::Snapshot,
) -> C::Snapshot {
    let Some(bridge) = current_bridge::<C>() else {
        return fallback;
    };
    publish::<C>(&compute(&bridge))
}

/// Mounts the bridge notification effect. With zero listeners it returns
/// before reading the bridge or computing/serializing a snapshot; listener
/// registration wakes it through the listener slot signal.
pub(crate) fn mount_notifications<C: ReactiveChannel>(
    compute: impl Fn(&C::Bridge) -> C::Snapshot + 'static,
) {
    effect(move || {
        let listener_count = global::<ListenerSlot<C>>().with(|slot| slot.0.len());
        if listener_count == 0 {
            return;
        }
        let Some(bridge) = current_bridge::<C>() else {
            return;
        };
        if let Some(snapshot) = publish_for_effect::<C>(&compute(&bridge)) {
            dispatch::<C>(&snapshot);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, element::Root};
    use std::{
        cell::RefCell,
        fs,
        path::{Path, PathBuf},
    };

    type ProbeTest = Box<dyn FnOnce() -> Result<(), String>>;

    thread_local! {
        static RESULT: RefCell<Option<Result<(), String>>> = const { RefCell::new(None) };
        static PROBE_TEST: RefCell<Option<ProbeTest>> = const { RefCell::new(None) };
        static COMPUTE_CALLS: Cell<u32> = const { Cell::new(0) };
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct ProbeSnapshot {
        value: i32,
        revision: u64,
    }

    #[derive(Clone)]
    struct ProbeBridge {
        value: Signal<i32>,
    }

    struct ProbeChannel;

    impl ReactiveChannel for ProbeChannel {
        type Bridge = ProbeBridge;
        type Snapshot = ProbeSnapshot;

        fn stamp(snapshot: &ProbeSnapshot, revision: u64) -> ProbeSnapshot {
            let mut stamped = snapshot.clone();
            stamped.revision = revision;
            stamped
        }
    }

    #[component]
    fn Probe() -> impl IntoElement {
        PROBE_TEST.with(|slot| {
            if let Some(test) = slot.borrow_mut().take() {
                let result = std::panic::catch_unwind(AssertUnwindSafe(test));
                let result = match result {
                    Ok(result) => result,
                    Err(_) => Err("probe panicked".to_owned()),
                };
                RESULT.with(|slot| *slot.borrow_mut() = Some(result));
            }
        });
        view()
    }

    fn run_probe(test: impl FnOnce() -> Result<(), String> + 'static) {
        PROBE_TEST.with(|slot| *slot.borrow_mut() = Some(Box::new(test)));
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::of::<Probe>());
        let _ = core.commit();
        let result = RESULT.with(|slot| slot.borrow_mut().take());
        assert!(result.is_some(), "probe did not run");
        if let Some(result) = result {
            assert_eq!(result, Ok(()));
        }
    }

    fn install_probe() -> ProbeBridge {
        let bridge = ProbeBridge {
            value: signal(1_i32),
        };
        install::<ProbeChannel>(bridge.clone());
        bridge
    }

    fn probe_snapshot(bridge: &ProbeBridge) -> ProbeSnapshot {
        ProbeSnapshot {
            value: bridge.value.get(),
            revision: 0,
        }
    }

    #[test]
    fn identical_snapshot_does_not_advance_revision_or_notify() {
        run_probe(|| {
            let bridge = install_probe();
            let received = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&received);
            let (_token, first) = subscribe_listener::<ProbeChannel>(
                Listener::new(move |snapshot: ProbeSnapshot| {
                    sink.borrow_mut().push(snapshot);
                }),
                ProbeSnapshot::default(),
                probe_snapshot,
            );
            assert_eq!((first.value, first.revision), (1, 1));
            let same =
                with_bridge::<ProbeChannel>(ProbeSnapshot::default(), |_| {}, probe_snapshot);
            assert_eq!(
                same.revision, 1,
                "identical snapshot must not bump revision"
            );
            assert!(
                received.borrow().is_empty(),
                "identical snapshot must not notify"
            );
            let changed = with_bridge::<ProbeChannel>(
                ProbeSnapshot::default(),
                |bridge| bridge.value.set(2),
                probe_snapshot,
            );
            assert_eq!((changed.value, changed.revision), (2, 2));
            if let Some(snapshot) = publish_for_effect::<ProbeChannel>(&probe_snapshot(&bridge)) {
                dispatch::<ProbeChannel>(&snapshot);
            }
            let seen = received.borrow().clone();
            assert_eq!(seen.len(), 1);
            assert_eq!((seen[0].value, seen[0].revision), (2, 2));
            Ok(())
        });
    }

    #[test]
    fn zero_listeners_short_circuits_snapshot_computation() {
        COMPUTE_CALLS.with(|calls| calls.set(0));
        run_probe(|| {
            let bridge = install_probe();
            mount_notifications::<ProbeChannel>(|bridge| {
                COMPUTE_CALLS.with(|calls| calls.set(calls.get() + 1));
                probe_snapshot(bridge)
            });
            bridge.value.set(7);
            let calls = COMPUTE_CALLS.with(Cell::get);
            assert_eq!(calls, 0, "zero listeners must skip snapshot computation");
            Ok(())
        });
    }

    #[test]
    fn unsubscribe_stops_callbacks_for_token() {
        run_probe(|| {
            let bridge = install_probe();
            let received = Rc::new(Cell::new(0_u32));
            let sink = Rc::clone(&received);
            let (token, _) = subscribe_listener::<ProbeChannel>(
                Listener::new(move |_snapshot: ProbeSnapshot| {
                    sink.set(sink.get() + 1);
                }),
                ProbeSnapshot::default(),
                probe_snapshot,
            );
            let _ = with_bridge::<ProbeChannel>(
                ProbeSnapshot::default(),
                |bridge| bridge.value.set(2),
                probe_snapshot,
            );
            if let Some(snapshot) = publish_for_effect::<ProbeChannel>(&probe_snapshot(&bridge)) {
                dispatch::<ProbeChannel>(&snapshot);
            }
            assert_eq!(received.get(), 1);
            unsubscribe::<ProbeChannel>(token);
            let _ = with_bridge::<ProbeChannel>(
                ProbeSnapshot::default(),
                |bridge| bridge.value.set(3),
                probe_snapshot,
            );
            if let Some(snapshot) = publish_for_effect::<ProbeChannel>(&probe_snapshot(&bridge)) {
                dispatch::<ProbeChannel>(&snapshot);
            }
            assert_eq!(
                received.get(),
                1,
                "unsubscribed listener must not receive posts"
            );
            Ok(())
        });
    }

    #[test]
    fn panicking_listener_is_isolated_and_removed() {
        run_probe(|| {
            let bridge = install_probe();
            let _ = subscribe_listener::<ProbeChannel>(
                Listener::new(|_snapshot: ProbeSnapshot| {
                    panic!("listener panic probe");
                }),
                ProbeSnapshot::default(),
                probe_snapshot,
            );
            let received = Rc::new(Cell::new(0_u32));
            let sink = Rc::clone(&received);
            let _ = subscribe_listener::<ProbeChannel>(
                Listener::new(move |_snapshot: ProbeSnapshot| {
                    sink.set(sink.get() + 1);
                }),
                ProbeSnapshot::default(),
                probe_snapshot,
            );
            let _ = with_bridge::<ProbeChannel>(
                ProbeSnapshot::default(),
                |bridge| bridge.value.set(2),
                probe_snapshot,
            );
            if let Some(snapshot) = publish_for_effect::<ProbeChannel>(&probe_snapshot(&bridge)) {
                dispatch::<ProbeChannel>(&snapshot);
            }
            assert_eq!(
                received.get(),
                1,
                "healthy listener must still receive the post"
            );
            let remaining = listeners::<ProbeChannel>().len();
            assert_eq!(remaining, 1, "panicking listener must be removed");
            let _ = with_bridge::<ProbeChannel>(
                ProbeSnapshot::default(),
                |bridge| bridge.value.set(3),
                probe_snapshot,
            );
            if let Some(snapshot) = publish_for_effect::<ProbeChannel>(&probe_snapshot(&bridge)) {
                dispatch::<ProbeChannel>(&snapshot);
            }
            assert_eq!(received.get(), 2);
            Ok(())
        });
    }

    fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, files)?;
            } else if path.is_file() {
                files.push(path);
            }
        }
        Ok(())
    }

    fn relative(root: &Path, path: &Path) -> String {
        path.strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one architecture guard audits both the Rust bridge files and the TSX subscription surface"
    )]
    fn architecture_guard_keeps_reactive_and_tone_primitives_single() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let workbench = root.join("crates/workbench/src");
        let mut rust_files = Vec::new();
        collect_files(&workbench, &mut rust_files)?;
        for path in &rust_files {
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let relative = relative(&root, path);
            let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
            if relative != "crates/workbench/src/reactive_bridge.rs" {
                for forbidden in ["struct ListenerSlot", "struct BridgeSlot"] {
                    assert!(
                        !source.contains(forbidden),
                        "{relative} hand-writes {forbidden}; use reactive_bridge"
                    );
                }
            }
            if relative != "crates/workbench/src/tone.rs"
                && relative != "crates/workbench/src/reactive_bridge.rs"
            {
                assert!(
                    !source.contains("const fn tone_key")
                        && !source.contains("pub(crate) fn tone_key")
                        && !source.contains("Tone::Neutral => \"neutral\""),
                    "{relative} duplicates tone mapping; use crate::tone::tone_key"
                );
            }
            let bridge_file = matches!(
                relative.as_str(),
                "crates/workbench/src/accounts/bridge.rs"
                    | "crates/workbench/src/launcher/home_game_bridge.rs"
                    | "crates/workbench/src/launcher/settings/bridge.rs"
                    | "crates/workbench/src/plugins/bridge.rs"
                    | "crates/workbench/src/profile_bridge.rs"
                    | "crates/workbench/src/wishes/bridge.rs"
            );
            if relative != "crates/workbench/src/reactive_bridge.rs" {
                assert!(
                    !(source.contains("revision.fetch_add")
                        || source.contains("next_snapshot_revision")
                        || (bridge_file && source.contains("fetch_add"))),
                    "{relative} advances snapshot revision by hand; publish pure snapshots through reactive_bridge"
                );
            }
        }

        let ui = root.join("ui");
        let mut ui_files = Vec::new();
        collect_files(&ui, &mut ui_files)?;
        assert!(
            !root.join("ui/shell/uid.ts").exists(),
            "ui/shell/uid.ts is dead code and must stay deleted"
        );
        for path in &ui_files {
            if path.extension().and_then(|ext| ext.to_str()) != Some("ts")
                && path.extension().and_then(|ext| ext.to_str()) != Some("tsx")
            {
                continue;
            }
            let relative = relative(&root, path);
            let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
            if relative != "ui/design/tone.ts" {
                for forbidden in [
                    "function receiptTone",
                    "function asTone",
                    "function snapshotTone",
                    "function toBadgeTone",
                    "function notificationToneFromNotice",
                    "function badgeTone(",
                    "function noticeTone(",
                ] {
                    assert!(
                        !source.contains(forbidden),
                        "{relative} duplicates tone mapping; use ui/design/tone.ts"
                    );
                }
            }
            if relative != "ui/shell/native-store.ts" && relative != "ui/design/tone.ts" {
                assert!(
                    !source.contains("let delivered = false"),
                    "{relative} hand-writes the subscription race guard; use native-store.ts"
                );
            }
            if relative != "ui/shell/native-stores.ts"
                && relative != "ui/wishes/bridge.ts"
                && relative != "ui/profile/bridge.ts"
            {
                for forbidden in [
                    "NativeAccount.subscribe",
                    "NativeSettings.subscribe",
                    "NativeHomeGame.subscribe",
                    "NativePlugins.subscribe",
                    "NativeProfile.subscribe",
                    "NativeWishes.subscribe",
                    "subscribeWishes(",
                    "subscribeProfile(",
                ] {
                    assert!(
                        !source.contains(forbidden),
                        "{relative} subscribes directly to {forbidden}; use the shared native store"
                    );
                }
            }
            if relative == "ui/shell/notifications.tsx" {
                assert!(
                    !source.contains("ShellNotice")
                        && !source.contains("GlobalNotificationBar")
                        && !source.contains("NotificationCount"),
                    "ui/shell/notifications.tsx dead notification bar segment must stay removed"
                );
            }
        }
        Ok(())
    }
}
