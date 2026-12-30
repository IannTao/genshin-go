//! Single token/generation guard for inventory async request lanes.
//!
//! Each lane (triage, conclusion, enhance) owns one guard. Beginning a request
//! advances the generation; older tickets become stale immediately, so
//! out-of-order replies, category/UID changes, tab switches and effect
//! unsubscribe/cleanup can never write stale data.

export interface RequestTicket {
  readonly generation: number;
}

export interface RequestGuard {
  /** Starts a new request generation and returns its ticket. */
  begin(): RequestTicket;
  /** Cancels one ticket only if it is still the active generation. */
  cancel(ticket: RequestTicket): void;
  /** Invalidates the active generation (e.g. effect teardown). */
  invalidate(): void;
  /** Returns true while `ticket` is the latest live generation. */
  isCurrent(ticket: RequestTicket): boolean;
  /** Permanently invalidates all current and future tickets. */
  dispose(): void;
}

export function createRequestGuard(): RequestGuard {
  let generation = 0;
  let disposed = false;
  return {
    begin() {
      if (disposed) return { generation: -1 };
      generation += 1;
      return { generation };
    },
    cancel(ticket) {
      if (!disposed && ticket.generation === generation) {
        generation += 1;
      }
    },
    invalidate() {
      generation += 1;
    },
    isCurrent(ticket) {
      return (
        !disposed &&
        ticket.generation > 0 &&
        ticket.generation === generation
      );
    },
    dispose() {
      disposed = true;
      generation += 1;
    },
  };
}
