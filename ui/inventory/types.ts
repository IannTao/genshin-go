//! Local UI state types for the inventory workspace; bridge contracts come from `genshin-go/native`.

import type { Notice } from "../design/tone";
import type {
  InventoryArtifactDetail,
  InventoryIconRequest,
  InventoryLinkRef,
} from "genshin-go/native";

export type InventoryCategoryKey = "weapons" | "artifacts" | "materials";
export type InventoryTabKey = InventoryCategoryKey | "compare";
export type InventoryOrderKey = "rarity" | "name" | "level" | "quantity";
export type InventoryArtifactViewKey = "all" | "triage" | "filters" | "enhance";
export type InventoryItemViewKey = "grid" | "table";
export type InventoryChoiceFilter = "all" | string;

export type InventoryNotice = Notice;

export type InventoryTriageCategoryKey =
  | "keep"
  | "suggestLock"
  | "suggestUnlock"
  | "material"
  | "protected";

export type InventoryTriageTone =
  | "neutral"
  | "accent"
  | "positive"
  | "negative"
  | "info"
  | "warning"
  | "highlight"
  | "danger";

export interface InventoryTriageConclusion {
  label: string;
  tone: string;
  targetLabel: string | null;
  scoreText: string | null;
  rules: { kind: string; text: string }[];
}

export interface InventoryInspectorItem {
  key: string;
  kind: string;
  name: string;
  subtitle: string;
  detail: string | null;
  rarity: number;
  icon: InventoryIconRequest | null;
  link: InventoryLinkRef | null;
  missingText: string | null;
  slotLabel: string | null;
  mainStatText: string | null;
  artifact: InventoryArtifactDetail | null;
  equipped: boolean;
  ownerName: string | null;
  ownerIcon: InventoryIconRequest | null;
  conclusion: InventoryTriageConclusion | null;
}
