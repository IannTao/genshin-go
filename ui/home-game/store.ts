//! Shared Home and Game Management bridge subscription and action helper.
//!
//! Each mounted page owns its subscription only while it is the active page.
//! Switching pages or disposing the component releases the Rust listener with
//! the same token; late asynchronous results from an older page are ignored.

import { cleanup, effect, signal } from "nsh";
import {
  NativeHomeGame,
  type HomeGameSnapshot,
  type HomeGameSubscription,
} from "genshin-go/native";

export interface HomeGameController {
  /** Current snapshot (reactive). */
  snapshot: () => HomeGameSnapshot;
  /** Runs one native action and applies its returned snapshot while mounted. */
  apply: (action: Promise<HomeGameSnapshot>) => void;
}

/** Creates the page-owned snapshot signal and Rust listener lifecycle. */
export function createHomeGameController(active: () => boolean): HomeGameController {
  const snapshot = signal<HomeGameSnapshot>(
    NativeHomeGame.emptySnapshot() as HomeGameSnapshot,
  );
  let alive = true;
  cleanup(() => {
    alive = false;
  });

  effect(() => {
    if (!active()) {
      return;
    }
    let cancelled = false;
    let token: number | null = null;
    let delivered = false;
    NativeHomeGame.subscribe((next: HomeGameSnapshot) => {
      delivered = true;
      if (!cancelled && alive) {
        snapshot.set(next);
      }
    })
      .then((subscription: HomeGameSubscription) => {
        if (cancelled) {
          NativeHomeGame.unsubscribe(subscription.token);
          return;
        }
        token = subscription.token;
        if (!delivered && alive) {
          snapshot.set(subscription.snapshot);
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      if (token !== null) {
        const current = token;
        token = null;
        NativeHomeGame.unsubscribe(current);
      }
    };
  });

  return {
    snapshot: () => snapshot(),
    apply: (action: Promise<HomeGameSnapshot>) => {
      action
        .then((next) => {
          if (alive) {
            snapshot.set(next);
          }
        })
        .catch(() => {});
    },
  };
}
