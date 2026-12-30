//! Shared Home and Game Management bridge subscription helper.
//!
//! Both pages and the shell consume the same native store, so one Rust
//! listener feeds every consumer; hidden pages release their retain without
//! creating a second subscription. See `ui/shell/native-store.ts`.

import { NativeHomeGame, type HomeGameSnapshot } from "genshin-go/native";
import { useNativeStore } from "../shell/native-store";
import { homeGameStore } from "../shell/native-stores";

export interface HomeGameController {
  /** Current shared snapshot while visible; empty snapshot while hidden. */
  snapshot: () => HomeGameSnapshot;
  /** Runs one native action and applies its returned snapshot while mounted. */
  apply: (action: Promise<HomeGameSnapshot>) => void;
}

/**
 * Returns the shared snapshot reader and bridge action applier. Hidden pages
 * see the empty snapshot (matching their original page-owned subscription) so
 * mounting hidden content unchanged never bakes a stale first paint.
 */
export function createHomeGameController(active: () => boolean): HomeGameController {
  const empty = NativeHomeGame.emptySnapshot() as HomeGameSnapshot;
  useNativeStore(homeGameStore, active);
  return {
    snapshot: () => (active() ? (homeGameStore.snapshot() ?? empty) : empty),
    apply: (action: Promise<HomeGameSnapshot>) => {
      action
        .then((next) => {
          homeGameStore.apply(next);
        })
        .catch(() => {});
    },
  };
}
