//! Shared semantic tone and notice contracts for every TSX page and bridge.
//!
//! This is the only place that maps raw bridge tone keys onto UI tones.

export type Tone = "neutral" | "accent" | "warning" | "danger";

export type NoticeTone = Tone;

/** Structural notice shape shared by native bridge notice projections. */
export interface Notice {
  tone: string;
  message: string;
}

export type BadgeTone =
  | "neutral"
  | "accent"
  | "positive"
  | "negative"
  | "info"
  | "warning"
  | "highlight"
  | "danger"
  | "pending"
  | "limited"
  | "offBanner";

const TONE_TABLE: Record<string, Tone> = {
  neutral: "neutral",
  accent: "accent",
  positive: "accent",
  warning: "warning",
  danger: "danger",
  negative: "danger",
};

const BADGE_TONE_TABLE: Record<string, BadgeTone> = {
  neutral: "neutral",
  accent: "accent",
  positive: "positive",
  negative: "negative",
  info: "info",
  warning: "warning",
  highlight: "highlight",
  danger: "danger",
  pending: "pending",
  limited: "limited",
  offBanner: "offBanner",
};

/** Maps any bridge tone key onto the four semantic UI tones. */
export function asTone(tone: string | undefined): Tone {
  return TONE_TABLE[tone ?? ""] ?? "neutral";
}

/** Maps any bridge tone key onto the badge primitive tone set. */
export function asBadgeTone(tone: string | undefined): BadgeTone {
  return BADGE_TONE_TABLE[tone ?? ""] ?? "neutral";
}

/** Whether a raw tone is warning or danger for inline alert rendering. */
export function isAlertTone(tone: string | undefined): boolean {
  return asTone(tone) === "warning" || asTone(tone) === "danger";
}

export { asTone as noticeTone };
