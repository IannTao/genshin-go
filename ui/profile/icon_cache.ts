//! Shared profile icon request cache with bounded LRU retention and in-flight dedupe.

import { loadProfileIcon, type ProfileIconResult } from "./bridge";
import type { IconRef } from "./types";

const MAX_CACHE_ENTRIES = 2048;
const NEGATIVE_TTL_MS = 60_000;

interface IconCacheEntry {
  result: ProfileIconResult;
  expiresAt: number;
}

const entries = new Map<string, IconCacheEntry>();
const inflight = new Map<string, Promise<ProfileIconResult>>();

/** Stable key for one icon reference independent of object property insertion order. */
export function profileIconRefKey(ref: IconRef | null): string {
  if (!ref) return "";
  const record = ref as unknown as Record<string, unknown>;
  const ordered: Record<string, unknown> = {};
  for (const key of Object.keys(record).sort()) {
    if (record[key] !== undefined) ordered[key] = record[key];
  }
  return JSON.stringify(ordered);
}

function readEntry(key: string, now: number): ProfileIconResult | null {
  const entry = entries.get(key);
  if (!entry) return null;
  if (entry.expiresAt <= now) {
    entries.delete(key);
    return null;
  }
  entries.delete(key);
  entries.set(key, entry);
  return entry.result;
}

function writeEntry(key: string, result: ProfileIconResult, now: number): void {
  entries.delete(key);
  entries.set(key, {
    result,
    expiresAt:
      result.status === "ready"
        ? Number.POSITIVE_INFINITY
        : now + NEGATIVE_TTL_MS,
  });
  while (entries.size > MAX_CACHE_ENTRIES) {
    const oldest = entries.keys().next().value;
    if (oldest === undefined) break;
    entries.delete(oldest);
  }
}

/** Returns a cached icon result synchronously without starting a bridge request. */
export function peekProfileIcon(ref: IconRef | null): ProfileIconResult | null {
  if (!ref) return null;
  return readEntry(profileIconRefKey(ref), Date.now());
}

/** Resolves one icon once per reference, deduping concurrent mounts. */
export function requestProfileIcon(ref: IconRef): Promise<ProfileIconResult> {
  const key = profileIconRefKey(ref);
  const cached = readEntry(key, Date.now());
  if (cached) return Promise.resolve(cached);
  const pending = inflight.get(key);
  if (pending) return pending;
  const request = loadProfileIcon(ref)
    .catch<ProfileIconResult>(() => ({
      status: "failed",
      path: null,
      reason: "unavailable",
    }))
    .then((result) => {
      writeEntry(key, result, Date.now());
      inflight.delete(key);
      return result;
    });
  inflight.set(key, request);
  return request;
}
