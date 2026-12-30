// Delayed in-memory adapter tests for the shared native subscription store
// (C2): out-of-order replies, post-unsubscribe replies, resubscription,
// shell/page sharing and hidden-page release/recovery.
import { expect, test } from "nsh/test";
import {
  createSharedNativeSubscription,
  createSubscriptionMachine,
  type NativeSubscription,
  type NativeSubscriptionAdapter,
} from "../../ui/shell/native-store";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

interface PendingCall<T> {
  listener: (snapshot: T) => void;
  reply: ReturnType<typeof deferred<NativeSubscription<T>>>;
}

class DelayedAdapter<T> implements NativeSubscriptionAdapter<T> {
  readonly pending: PendingCall<T>[] = [];
  readonly unsubscribed: number[] = [];
  subscribeCalls = 0;

  subscribe(listener: (snapshot: T) => void): Promise<NativeSubscription<T>> {
    this.subscribeCalls += 1;
    const reply = deferred<NativeSubscription<T>>();
    this.pending.push({ listener, reply });
    return reply.promise;
  }

  unsubscribe(token: number): void {
    this.unsubscribed.push(token);
  }

  deliver(index: number, snapshot: T): void {
    this.pending[index].listener(snapshot);
  }

  resolve(index: number, token: number, snapshot: T): void {
    this.pending[index].reply.resolve({ token, snapshot });
  }

  reject(index: number, reason: unknown = new Error("subscribe failed")): void {
    this.pending[index].reply.reject(reason);
  }
}

async function flush(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
}

test("out-of-order callback before subscribe reply wins over the initial snapshot", async () => {
  const adapter = new DelayedAdapter<number>();
  const seen: number[] = [];
  const machine = createSubscriptionMachine(adapter, (snapshot) => seen.push(snapshot));
  machine.setActive(true);
  expect(adapter.subscribeCalls).toBe(1);

  // The push callback arrives before the subscribe promise resolves.
  adapter.deliver(0, 10);
  expect(seen).toEqual([10]);

  // The resolved initial snapshot is stale relative to the already delivered push.
  adapter.resolve(0, 101, 5);
  await flush();
  expect(seen).toEqual([10]);
  expect(adapter.unsubscribed).toEqual([]);

  adapter.deliver(0, 11);
  expect(seen).toEqual([10, 11]);
});

test("replies and pushes arriving after unsubscribe are ignored and late tokens released", async () => {
  const adapter = new DelayedAdapter<number>();
  const seen: number[] = [];
  const machine = createSubscriptionMachine(adapter, (snapshot) => seen.push(snapshot));
  machine.setActive(true);
  machine.setActive(false);

  // A callback queued behind the unsubscribe must not update state.
  adapter.deliver(0, 20);
  expect(seen).toEqual([]);

  // The subscribe reply lands after unsubscribe: its token is released and
  // its initial snapshot is not delivered.
  adapter.resolve(0, 70, 1);
  await flush();
  expect(seen).toEqual([]);
  expect(adapter.unsubscribed).toEqual([70]);
  expect(machine.active).toBe(false);

  // Once connected and later unsubscribed, a registered token is released
  // exactly once and subsequent pushes are ignored.
  const second = new DelayedAdapter<number>();
  const secondSeen: number[] = [];
  const connected = createSubscriptionMachine(second, (snapshot) =>
    secondSeen.push(snapshot),
  );
  connected.setActive(true);
  second.resolve(0, 71, 2);
  await flush();
  expect(secondSeen).toEqual([2]);
  connected.setActive(false);
  expect(second.unsubscribed).toEqual([71]);
  second.deliver(0, 3);
  expect(secondSeen).toEqual([2]);
});

test("resubscribing ignores an older pending reply and keeps only the new subscription", async () => {
  const adapter = new DelayedAdapter<number>();
  const seen: number[] = [];
  const machine = createSubscriptionMachine(adapter, (snapshot) => seen.push(snapshot));
  machine.setActive(true);
  machine.setActive(false);
  machine.setActive(true);
  expect(adapter.subscribeCalls).toBe(2);

  // New subscription resolves first.
  adapter.resolve(1, 202, 22);
  await flush();
  expect(seen).toEqual([22]);

  // Old subscription resolves afterwards: ignored and its token released.
  adapter.resolve(0, 101, 11);
  await flush();
  expect(seen).toEqual([22]);
  expect(adapter.unsubscribed).toEqual([101]);

  // Old listener callback and new listener callback cannot cross generations.
  adapter.deliver(0, 111);
  expect(seen).toEqual([22]);
  adapter.deliver(1, 222);
  expect(seen).toEqual([22, 222]);
});

test("shell and page share one adapter subscription; hidden release only drops the last consumer", async () => {
  const adapter = new DelayedAdapter<number>();
  const published: Array<number | null> = [];
  const shared = createSharedNativeSubscription<number>({
    adapter,
    initial: 0,
    publish: (snapshot) => published.push(snapshot),
  });

  const releaseShell = shared.retain();
  const releasePage = shared.retain();
  expect(shared.consumerCount()).toBe(2);
  expect(adapter.subscribeCalls).toBe(1);
  expect(shared.listening()).toBe(true);

  adapter.resolve(0, 1, 5);
  await flush();
  expect(published).toEqual([5]);

  // Hiding the page leaves the shell's single subscription alive.
  releasePage();
  expect(shared.consumerCount()).toBe(1);
  expect(shared.listening()).toBe(true);
  expect(adapter.unsubscribed).toEqual([]);

  // Idempotent release cannot underflow or drop the shell subscription.
  releasePage();
  expect(shared.consumerCount()).toBe(1);
  expect(adapter.unsubscribed).toEqual([]);

  // Action replies update the shared canonical snapshot.
  expect(shared.apply(9)).toBe(true);
  expect(published).toEqual([5, 9]);

  // Releasing the last (shell) consumer unsubscribes; re-retaining reconnects.
  releaseShell();
  expect(shared.consumerCount()).toBe(0);
  expect(shared.listening()).toBe(false);
  expect(adapter.unsubscribed).toEqual([1]);

  const releaseAgain = shared.retain();
  expect(adapter.subscribeCalls).toBe(2);
  expect(shared.listening()).toBe(true);
  adapter.resolve(1, 2, 12);
  await flush();
  expect(published).toEqual([5, 9, 12]);
  releaseAgain();
  expect(adapter.unsubscribed).toEqual([1, 2]);
});

test("revision guard rejects stale action replies while shared store is active", async () => {
  const adapter = new DelayedAdapter<{ revision: number; value: string }>();
  const published: Array<{ revision: number; value: string } | null> = [];
  const shared = createSharedNativeSubscription<{ revision: number; value: string }>({
    adapter,
    initial: null,
    publish: (snapshot) => published.push(snapshot),
    readRevision: (snapshot) => snapshot.revision,
  });
  const release = shared.retain();
  adapter.resolve(0, 1, { revision: 4, value: "initial" });
  await flush();
  expect(shared.apply({ revision: 3, value: "stale" })).toBe(false);
  expect(shared.apply({ revision: 5, value: "fresh" })).toBe(true);
  expect(shared.current()).toEqual({ revision: 5, value: "fresh" });
  expect(published).toEqual([
    { revision: 4, value: "initial" },
    { revision: 5, value: "fresh" },
  ]);
  release();
});
