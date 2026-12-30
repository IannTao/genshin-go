//! Shared official-icon loading pipeline: bounded LRU, in-flight dedupe,
//! negative-cache TTL, injectable fetcher adapter and structured status.
//!
//! Every page passes one `IconRef` union member to `loadIcon`/`useIconPath`;
//! no page may keep its own icon map or call a per-page icon bridge endpoint.

import { effect, signal } from "nsh";
import { NativeIcons } from "genshin-go/native";

export type IconStatus = "ready" | "missing" | "failed";

export interface IconResult {
  status: IconStatus;
  path: string | null;
  reason: string | null;
}

export type ProfileIconRef =
  | {
      kind: "character";
      key: string;
      configId?: string | null;
      rarity?: number | null;
    }
  | {
      kind: "gacha";
      key: string;
      configId?: string | null;
      rarity?: number | null;
    }
  | { kind: "weapon"; key: string; rarity?: number | null }
  | { kind: "artifact"; setKey: string; slot: string; rarity?: number | null }
  | { kind: "item"; key: string; rarity?: number | null }
  | {
      kind: "skill" | "passive" | "constellation";
      key: string;
      configId?: string | null;
      element?: string | null;
      slot?: string | null;
      index?: string | null;
      rarity?: number | null;
    };

export interface InventoryIconRef {
  category: string;
  key: string;
  slot?: string | null;
}

export interface AchievementIconRef {
  kind: "group" | "item";
  id: number;
}

export interface EncyclopediaIconRef {
  category: string;
  slug: string;
  kind?: "entry" | "slot" | "side" | "ascension" | "gacha" | "ability";
  slot?: string;
  iconName?: string;
  element?: string;
  configId?: string;
}

export interface DailyNoteSlotIconRef {
  kind: "slot";
  slot: "resin" | "expedition" | "home_coin" | "commission" | "lixing";
}

export interface ExpeditionAvatarIconRef {
  kind: "expedition_avatar";
  url: string;
}

/** Union of every icon request accepted by `NativeIcons.icon`. */
export type IconRef =
  | ProfileIconRef
  | InventoryIconRef
  | AchievementIconRef
  | EncyclopediaIconRef
  | DailyNoteSlotIconRef
  | ExpeditionAvatarIconRef;

export type IconFetcher = (ref: IconRef) => Promise<unknown>;

const DEFAULT_MAX_ENTRIES = 2048;
const DEFAULT_NEGATIVE_TTL_MS = 60_000;

interface CacheEntry {
  result: IconResult;
  expiresAt: number;
}

export interface IconLoaderOptions {
  fetcher: IconFetcher;
  maxEntries?: number;
  negativeTtlMs?: number;
  now?: () => number;
}

export interface IconLoader {
  peek(ref: IconRef | null): IconResult | null;
  load(ref: IconRef): Promise<IconResult>;
  clear(): void;
  size(): number;
}

/** Stable key for one icon reference independent of object property insertion order. */
export function iconRefKey(ref: IconRef | null): string {
  if (!ref) return "";
  const record = ref as unknown as Record<string, unknown>;
  const ordered: Record<string, unknown> = {};
  for (const key of Object.keys(record).sort()) {
    if (record[key] !== undefined) ordered[key] = record[key];
  }
  return JSON.stringify(ordered);
}

/** Normalizes one native or fake-fetcher response into a structured icon result. */
export function normalizeIconResult(value: unknown): IconResult {
  if (typeof value === "string" && value.length > 0) {
    return { status: "ready", path: value, reason: null };
  }
  if (value && typeof value === "object") {
    const record = value as {
      status?: unknown;
      path?: unknown;
      reason?: unknown;
    };
    const reason = typeof record.reason === "string" ? record.reason : null;
    if (record.status === "ready") {
      if (typeof record.path === "string" && record.path.length > 0) {
        return { status: "ready", path: record.path, reason: null };
      }
      return { status: "failed", path: null, reason: reason ?? "unavailable" };
    }
    if (record.status === "missing") {
      return { status: "missing", path: null, reason };
    }
    if (record.status === "failed") {
      return { status: "failed", path: null, reason: reason ?? "unavailable" };
    }
  }
  if (value === null) {
    return { status: "missing", path: null, reason: "missing" };
  }
  return { status: "failed", path: null, reason: "unavailable" };
}

/** Creates an isolated loader with its own cache, clock and fetcher adapter. */
export function createIconLoader(options: IconLoaderOptions): IconLoader {
  const maxEntries = Math.max(1, options.maxEntries ?? DEFAULT_MAX_ENTRIES);
  const negativeTtlMs = Math.max(0, options.negativeTtlMs ?? DEFAULT_NEGATIVE_TTL_MS);
  const now = options.now ?? (() => Date.now());
  const entries = new Map<string, CacheEntry>();
  const inflight = new Map<string, Promise<IconResult>>();

  const read = (key: string): IconResult | null => {
    const entry = entries.get(key);
    if (!entry) return null;
    if (entry.expiresAt <= now()) {
      entries.delete(key);
      return null;
    }
    entries.delete(key);
    entries.set(key, entry);
    return entry.result;
  };

  const write = (key: string, result: IconResult, at: number): void => {
    entries.delete(key);
    entries.set(key, {
      result,
      expiresAt:
        result.status === "ready" ? Number.POSITIVE_INFINITY : at + negativeTtlMs,
    });
    while (entries.size > maxEntries) {
      const oldest = entries.keys().next().value;
      if (oldest === undefined) break;
      entries.delete(oldest);
    }
  };

  return {
    peek(ref: IconRef | null): IconResult | null {
      if (!ref) return null;
      return read(iconRefKey(ref));
    },
    load(ref: IconRef): Promise<IconResult> {
      const key = iconRefKey(ref);
      const cached = read(key);
      if (cached) return Promise.resolve(cached);
      const pending = inflight.get(key);
      if (pending) return pending;
      const request = options
        .fetcher(ref)
        .then((value) => normalizeIconResult(value))
        .catch<IconResult>(() => ({
          status: "failed",
          path: null,
          reason: "unavailable",
        }))
        .then((result) => {
          write(key, result, now());
          inflight.delete(key);
          return result;
        });
      inflight.set(key, request);
      return request;
    },
    clear(): void {
      entries.clear();
      inflight.clear();
    },
    size(): number {
      return entries.size;
    },
  };
}

/** Default native fetcher adapter used by the application singleton. */
export const nativeIconFetcher: IconFetcher = (ref) =>
  NativeIcons.icon(ref as unknown) as Promise<unknown>;

let activeFetcher: IconFetcher = nativeIconFetcher;
const defaultLoader = createIconLoader({
  fetcher: (ref) => activeFetcher(ref),
});

/** Replaces the application fetcher adapter; `null` restores the native module. */
export function setIconFetcher(fetcher: IconFetcher | null): void {
  activeFetcher = fetcher ?? nativeIconFetcher;
}

/** Clears the shared loader cache and restores the native fetcher adapter. */
export function resetIconLoader(): void {
  defaultLoader.clear();
  activeFetcher = nativeIconFetcher;
}

/** Returns a cached icon result synchronously without starting a bridge request. */
export function peekIcon(ref: IconRef | null): IconResult | null {
  return defaultLoader.peek(ref);
}

/** Resolves one icon once per reference, deduping concurrent mounts. */
export function loadIcon(ref: IconRef): Promise<IconResult> {
  return defaultLoader.load(ref);
}

/** Reactive path helper shared by every icon slot component. */
export function useIconPath(ref: () => IconRef | null): () => string | null {
  const cached = signal<string | null>(null);
  let currentPath: string | null = null;
  const apply = (next: string | null): void => {
    if (next === currentPath) return;
    currentPath = next;
    cached.set(next);
  };
  effect(() => {
    const current = ref();
    if (!current) {
      apply(null);
      return;
    }
    // Re-read on every run: a parent rerender invalidates the previous
    // listener even when the icon reference key is unchanged.
    const known = peekIcon(current);
    apply(known?.status === "ready" ? known.path : null);
    if (known) return;
    let active = true;
    loadIcon(current)
      .then((result) => {
        if (active) {
          apply(result.status === "ready" ? result.path : null);
        }
      })
      .catch(() => {
        if (active) apply(null);
      });
    return () => {
      active = false;
    };
  });
  return cached;
}
