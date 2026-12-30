//! Local UI state types for the wishes page; bridge contracts come from `genshin-go/native`.

import type { Notice } from "../design/tone";

export type PoolKey = "standard" | "character" | "weapon" | "chronicled" | "beginner";
export type RarityKey = "five" | "four" | "three" | "unknown";
export type TierKey = "good" | "mid" | "high";

export type { NoticeTone } from "../design/tone";

export type BridgeNotice = Notice;