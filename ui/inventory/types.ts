//! Typed projections crossed between the Rust inventory bridge and TSX.

import type { EncyclopediaCategoryKey } from "../encyclopedia/types";

export type InventoryCategoryKey = "weapons" | "artifacts" | "materials";
export type InventoryOrderKey = "rarity" | "name" | "level" | "quantity";

export interface InventoryNotice {
  tone: "neutral" | "accent" | "warning" | "danger";
  message: string;
}

export interface InventoryIconRequest {
  category: EncyclopediaCategoryKey;
  key: string;
  slot: string | null;
}

export interface InventoryLinkRef {
  category: EncyclopediaCategoryKey;
  slug: string;
  name: string;
  trailName: string;
  testId: string;
}

export interface InventoryRow {
  position: number;
  index: number;
  kind: "weapon" | "artifact" | "material";
  key: string;
  name: string;
  subtitle: string;
  detail: string;
  typeLabel: string;
  tag: string;
  rarity: number;
  level: number;
  quantity: number;
  icon: InventoryIconRequest | null;
  link: InventoryLinkRef | null;
  missingText: string | null;
  titleTestId: string;
  subtitleTestId: string;
  detailTestId: string;
  cardTestId: string;
  iconTestId: string;
}

export interface InventoryOrderOption {
  key: InventoryOrderKey;
  label: string;
  testId: string;
}

export interface InventoryStatusProjection {
  index: number;
  id: number;
  uid: string;
  capturedDisplay: string;
  capturedRelative: string | null;
  stale: boolean;
  sourceLabel: string;
  kind: string;
  coverage: number;
  coverageLabel: string;
}

export interface InventoryHistoryItem {
  index: number;
  id: number;
  label: string;
  capturedDisplay: string;
  sourceLabel: string;
  coverage: number;
  coverageLabel: string;
  isLatest: boolean;
}

export interface InventoryHistoryPage {
  page: number;
  pageCount: number;
  pageSize: number;
  total: number;
  status: string;
  items: InventoryHistoryItem[];
}

export interface InventorySyncProjection {
  available: boolean;
  unavailableText?: string;
  accountUid?: string;
  description?: string;
  running: boolean;
  message: InventoryNotice | null;
}

export interface InventoryBrowseResponse {
  available: boolean;
  error?: string;
  uid?: string | null;
  hasHistory?: boolean;
  historyTotal?: number;
  history?: InventoryHistoryPage;
  category?: InventoryCategoryKey;
  categoryLabel?: string;
  orders?: InventoryOrderOption[];
  order?: InventoryOrderKey;
  selectedIndex?: number;
  status?: InventoryStatusProjection;
  missingText?: string | null;
  categoryRecordsMissing?: boolean;
  summary?: string | null;
  total?: number;
  page?: number;
  pageCount?: number;
  pageSize?: number;
  rows?: InventoryRow[];
  emptyKind?: "no-records" | "no-match" | null;
  emptyTitle?: string | null;
  emptyMessage?: string | null;
  sync?: InventorySyncProjection;
}

export interface InventoryImportCaptured {
  display: string;
  relative: string | null;
  text: string;
}

export interface InventoryImportMetadata {
  token: number;
  sourceLabel: string;
  sourceText: string;
  declaredUid: string | null;
  uids: string[];
  targetLabel: string;
  missingTarget: boolean;
  coverage: number;
  coverageLabel: string;
  coverageText: string;
  partialCoverage: boolean;
  partialText: string;
  omittedCategories: string[];
  omittedText: string | null;
  captured: InventoryImportCaptured | null;
  hasCapturedAt: boolean;
  suggestedTime: string;
  counts: { weapons: number; artifacts: number; materials: number };
  timezone: string;
}

export interface InventoryImportReadResponse {
  ok: boolean;
  token?: number;
  metadata?: InventoryImportMetadata;
  message?: InventoryNotice | null;
}

export interface InventoryImportPreviewResponse {
  ok: boolean;
  previewToken?: number;
  uid?: string;
  summary?: string;
  timeText?: string;
  currentSummary?: string | null;
  effect?: "latest" | "historical" | "duplicate";
  effectText?: string;
  canConfirm?: boolean;
  confirmLabel?: string;
  confirmHint?: string;
  message?: InventoryNotice | null;
}

export interface InventoryImportCommitResponse {
  ok: boolean;
  message?: InventoryNotice | null;
  backups?: string[];
}

export interface InventoryPickResponse {
  path: string | null;
  error?: string;
}
