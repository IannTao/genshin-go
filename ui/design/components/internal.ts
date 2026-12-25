import { p, type Tone } from "../tokens";

export function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

export function noticeTone(tone: string): Tone {
  switch (tone) {
    case "accent":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}
