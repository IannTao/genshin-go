// Shared TSX icon loader contracts: fake fetcher adapter, bounded LRU,
// in-flight dedupe, negative-cache TTL recovery and structured statuses.
import { expect, test } from "nsh/test";
import {
  createIconLoader,
  iconRefKey,
  normalizeIconResult,
  type IconRef,
} from "../../ui/iconLoader";

const AMBER: IconRef = { kind: "gacha", key: "Amber", rarity: 4 };
const TRAVELER: IconRef = { kind: "gacha", key: "Traveler", rarity: 5 };
const WEAPON: IconRef = { kind: "weapon", key: "MistsplitterReforged" };

test("dedupes in-flight requests and caches ready results with LRU order", async () => {
  let clock = 1_000;
  const calls: IconRef[] = [];
  let release: (() => void) | null = null;
  const loader = createIconLoader({
    maxEntries: 2,
    now: () => clock,
    fetcher: (ref) => {
      calls.push(ref);
      return new Promise((resolve) => {
        release = () => resolve({ status: "ready", path: `/icons/${ref.key}.png`, reason: null });
      });
    },
  });

  const first = loader.load(AMBER);
  const second = loader.load(AMBER);
  expect(calls.length).toBe(1);
  release?.();
  const [left, right] = await Promise.all([first, second]);
  expect(left.status).toBe("ready");
  expect(right.status).toBe("ready");
  expect(left.path).toBe("/icons/Amber.png");
  expect(loader.peek(AMBER)?.path).toBe("/icons/Amber.png");

  const traveler = loader.load(TRAVELER);
  expect(calls.length).toBe(2);
  release?.();
  await traveler;

  // Touch Amber so it stays most-recent; adding Weapon evicts Traveler.
  expect(loader.peek(AMBER)?.status).toBe("ready");
  const weapon = loader.load(WEAPON);
  expect(calls.length).toBe(3);
  release?.();
  await weapon;
  expect(loader.peek(TRAVELER)).toBeNull();
  expect(loader.peek(AMBER)?.status).toBe("ready");
  expect(loader.peek(WEAPON)?.status).toBe("ready");
  expect(loader.size()).toBe(2);

  // Cached loads never call the fetcher again.
  await loader.load(AMBER);
  expect(calls.length).toBe(3);
  expect(iconRefKey({ key: "Amber", rarity: 4, kind: "gacha" })).toBe(iconRefKey(AMBER));
});

test("expires negative cache TTL and recovers after failures", async () => {
  let clock = 10_000;
  let calls = 0;
  let fail = true;
  const loader = createIconLoader({
    negativeTtlMs: 5_000,
    now: () => clock,
    fetcher: async () => {
      calls += 1;
      if (fail) return { status: "failed", path: null, reason: "not_found" };
      return { status: "ready", path: "/icons/Amber.png", reason: null };
    },
  });

  const failed = await loader.load(AMBER);
  expect(failed.status).toBe("failed");
  expect(failed.reason).toBe("not_found");
  const cachedFailure = await loader.load(AMBER);
  expect(cachedFailure.status).toBe("failed");
  expect(calls).toBe(1);

  clock += 4_999;
  expect((await loader.load(AMBER)).status).toBe("failed");
  expect(calls).toBe(1);

  clock += 2;
  fail = false;
  const recovered = await loader.load(AMBER);
  expect(recovered.status).toBe("ready");
  expect(calls).toBe(2);
});

test("normalizes missing, failed, legacy string and thrown fetcher responses", async () => {
  expect(normalizeIconResult({ status: "missing", path: null, reason: "unresolved" }).status).toBe(
    "missing",
  );
  expect(normalizeIconResult("/legacy/path.png")).toMatchObject({
    status: "ready",
    path: "/legacy/path.png",
    reason: null,
  });
  expect(normalizeIconResult({ status: "ready", path: null, reason: "unavailable" })).toMatchObject({
    status: "failed",
    reason: "unavailable",
  });
  expect(normalizeIconResult(null)).toMatchObject({ status: "missing" });

  const loader = createIconLoader({
    fetcher: async () => {
      throw new Error("bridge unavailable");
    },
  });
  const result = await loader.load(AMBER);
  expect(result).toMatchObject({ status: "failed", path: null, reason: "unavailable" });
});
