//! Shared native bridge subscription store (C2).
//!
//! One race state machine (`delivered` / `token` / `active` / generation)
//! and one ref-counted shared subscription per native bridge. Pages and the
//! shell either retain the same store (one adapter subscription) or release
//! it while hidden; late callbacks, late subscribe replies and resubscribes
//! can never overwrite a newer snapshot. See
//! `docs/architecture/reactive-bridge.md`.

import { effect, signal } from "nsh";

/** Result of subscribing a listener; the token releases only this listener. */
export interface NativeSubscription<T> {
  token: number;
  snapshot: T;
}

export interface NativeSubscriptionAdapter<
  T,
  S extends NativeSubscription<T> = NativeSubscription<T>,
> {
  subscribe(listener: (snapshot: T) => void): Promise<S> | S;
  unsubscribe(token: number): void;
}

export interface SubscriptionMachine {
  readonly active: boolean;
  setActive(active: boolean): void;
  dispose(): void;
}

/**
 * Owns one listener subscription lifecycle. `connect`/`disconnect` through
 * `setActive` keep `token`, `delivered` and `active` in one state machine:
 * - a callback delivered before the subscribe promise resolves marks
 *   `delivered` so the returned initial snapshot is not applied over it;
 * - disconnect bumps the generation and ignores late callbacks and replies,
 *   unsubscribing a late-reply token exactly once;
 * - reconnect bumps the generation again, so an older promise or callback
 *   cannot touch the new subscription;
 * - dispose permanently invalidates any in-flight reply.
 */
export function createSubscriptionMachine<T>(
  adapter: NativeSubscriptionAdapter<T>,
  onSnapshot: (snapshot: T) => void,
): SubscriptionMachine {
  let active = false;
  let disposed = false;
  let generation = 0;
  let delivered = false;
  let token: number | null = null;

  const connect = () => {
    if (disposed || active) return;
    active = true;
    delivered = false;
    token = null;
    const currentGeneration = ++generation;
    const applySubscription = (subscription: NativeSubscription<T>) => {
      if (disposed || !active || currentGeneration !== generation) {
        adapter.unsubscribe(subscription.token);
        return;
      }
      token = subscription.token;
      if (!delivered) {
        delivered = true;
        onSnapshot(subscription.snapshot);
      }
    };
    let pending: Promise<NativeSubscription<T>> | NativeSubscription<T>;
    try {
      pending = adapter.subscribe((snapshot) => {
        if (disposed || !active || currentGeneration !== generation) return;
        delivered = true;
        onSnapshot(snapshot);
      });
    } catch {
      return;
    }
    if (
      pending !== null &&
      typeof pending === "object" &&
      typeof (pending as PromiseLike<NativeSubscription<T>>).then === "function"
    ) {
      (pending as Promise<NativeSubscription<T>>).then(applySubscription, () => {});
    } else {
      applySubscription(pending as NativeSubscription<T>);
    }
  };

  const disconnect = () => {
    active = false;
    generation += 1;
    delivered = false;
    const previousToken = token;
    token = null;
    if (previousToken !== null) {
      adapter.unsubscribe(previousToken);
    }
  };

  return {
    get active() {
      return active;
    },
    setActive(next: boolean) {
      if (next) connect();
      else disconnect();
    },
    dispose() {
      if (disposed) return;
      disconnect();
      disposed = true;
    },
  };
}

export interface SharedNativeSubscriptionOptions<T> {
  adapter: NativeSubscriptionAdapter<T>;
  initial: T | null;
  publish: (snapshot: T | null) => void;
  /** Optional monotonic revision guard; older action replies are ignored. */
  readRevision?: (snapshot: T) => number;
}

export interface SharedNativeSubscription<T> {
  /** Keeps the single adapter subscription alive; release is idempotent. */
  retain(): () => void;
  /** Applies a snapshot from an action reply with the shared stale guard. */
  apply(snapshot: T): boolean;
  /** Releases every consumer (used when the shell/session unmounts). */
  reset(): void;
  current(): T | null;
  consumerCount(): number;
  listening(): boolean;
}

/**
 * Reference-counted consumer layer over one subscription machine. Shell and
 * pages share the same store: the adapter subscribes once when the first
 * consumer retains and unsubscribes only when the last consumer releases.
 */
export function createSharedNativeSubscription<T>(
  options: SharedNativeSubscriptionOptions<T>,
): SharedNativeSubscription<T> {
  let consumers = 0;
  let current = options.initial;
  const machine = createSubscriptionMachine<T>(options.adapter, (snapshot) => {
    apply(snapshot);
  });

  const apply = (snapshot: T): boolean => {
    if (
      options.readRevision &&
      current !== null &&
      options.readRevision(snapshot) < options.readRevision(current)
    ) {
      return false;
    }
    current = snapshot;
    options.publish(snapshot);
    return true;
  };

  return {
    retain() {
      consumers += 1;
      if (consumers === 1) {
        machine.setActive(true);
      }
      let released = false;
      return () => {
        if (released) return;
        released = true;
        consumers -= 1;
        if (consumers === 0) {
          machine.setActive(false);
        }
      };
    },
    apply,
    reset() {
      if (consumers === 0) {
        machine.setActive(false);
        current = options.initial;
        options.publish(options.initial);
      }
    },
    current: () => current,
    consumerCount: () => consumers,
    listening: () => machine.active,
  };
}

export interface NativeStore<T> {
  /** Reactive canonical snapshot shared by every consumer of this bridge. */
  snapshot: () => T | null;
  /** Applies an action-returned snapshot through the same stale guard. */
  apply: (snapshot: T) => boolean;
  /**
   * Registers a non-reactive snapshot observer (called on every accepted
   * snapshot, including the current one immediately). Returns an unwatcher.
   */
  watch: (listener: (snapshot: T) => void) => () => void;
  /** Retains the single adapter subscription until the returned cleanup. */
  retain: () => () => void;
  reset: () => void;
  current: () => T | null;
  consumerCount: () => number;
  listening: () => boolean;
}

export interface NativeStoreOptions<T> {
  adapter: NativeSubscriptionAdapter<T>;
  initial: T | null;
  readRevision?: (snapshot: T) => number;
}

/** Reactive NSH wrapper around the shared subscription state machine. */
export function createNativeStore<T>(options: NativeStoreOptions<T>): NativeStore<T> {
  const state = signal<T | null>(options.initial);
  const watchers = new Set<(snapshot: T) => void>();
  const shared = createSharedNativeSubscription<T>({
    adapter: options.adapter,
    initial: options.initial,
    readRevision: options.readRevision,
    publish: (snapshot) => {
      state.set(snapshot);
      if (snapshot !== null) {
        for (const watcher of [...watchers]) watcher(snapshot);
      }
    },
  });
  return {
    snapshot: () => state(),
    apply: (snapshot) => shared.apply(snapshot),
    watch: (listener) => {
      watchers.add(listener);
      const current = shared.current();
      if (current !== null) listener(current);
      return () => {
        watchers.delete(listener);
      };
    },
    retain: () => shared.retain(),
    reset: () => shared.reset(),
    current: () => shared.current(),
    consumerCount: () => shared.consumerCount(),
    listening: () => shared.listening(),
  };
}

/**
 * Retains `store` while the calling component/effect lives and `active()`
 * stays true. Hidden pages unsubscribe on cleanup and reconnect on return.
 */
export function useNativeStore<T>(
  store: NativeStore<T>,
  active: () => boolean = () => true,
): void {
  effect(() => {
    if (!active()) return;
    return store.retain();
  });
}
