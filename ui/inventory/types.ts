//! Typed projections crossed between the Rust inventory bridge and TSX.

import type { EncyclopediaCategoryKey } from "../encyclopedia/types";

export type InventoryCategoryKey = "weapons" | "artifacts" | "materials";
export type InventoryOrderKey = "rarity" | "name" | "level" | "quantity";
export type InventoryArtifactViewKey = "all" | "triage" | "filters" | "enhance";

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

export interface InventoryArtifactSubstatDetail {
  key: string;
  label: string;
  value: string;
  growthCount: number | null;
  text: string;
}

export interface InventoryArtifactDetail {
  initialLabel: string | null;
  substats: InventoryArtifactSubstatDetail[];
  unactivated: InventoryArtifactSubstatDetail[];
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
  artifact: InventoryArtifactDetail | null;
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

export interface InventoryTriageSettings {
  protectFourStar: boolean;
  protectHighLevel: boolean;
  highLevelMin: number;
  protectEquipped: boolean;
}

export interface InventoryTriageSummaryOption {
  key: "all" | InventoryTriageCategoryKey;
  label: string;
  count: number;
}

export interface InventoryTriageRule {
  kind: string;
  text: string;
}

export interface InventoryTriageRow {
  position: number;
  index: number;
  kind: "artifact";
  key: string;
  name: string;
  subtitle: string;
  rarity: number;
  level: number;
  categoryKey: InventoryTriageCategoryKey;
  categoryLabel: string;
  categoryTone: InventoryTriageTone;
  targetLabel: string | null;
  scoreText: string | null;
  rules: InventoryTriageRule[];
  icon: InventoryIconRequest | null;
  link: InventoryLinkRef | null;
  missingText: string | null;
  cardTestId: string;
  titleTestId: string;
  subtitleTestId: string;
  rulesTestId: string;
  iconTestId: string;
}

export interface InventoryTriagePage {
  filter: string;
  total: number;
  page: number;
  pageCount: number;
  pageSize: number;
  rows: InventoryTriageRow[];
}

export interface InventoryFilterTarget {
  targetId: string;
  label: string;
  priority: number;
}

export interface InventoryFilterSlot {
  slotKey: string;
  slotLabel: string;
  mainStats: string[];
  keySubstats: string[];
  mainText: string;
  substatText: string;
  targetsText: string;
  targets: InventoryFilterTarget[];
  cardTestId: string;
}

export interface InventoryFilterSet {
  setLabel: string;
  slots: InventoryFilterSlot[];
  targetsText: string;
  cardTestId: string;
}

export interface InventoryFilterProjection {
  targetCount: number;
  clauseCount: number;
  sets: InventoryFilterSet[];
}

export interface InventoryArtifactAnalysisResponse {
  available: boolean;
  error?: string;
  uid?: string | null;
  selectedIndex?: number;
  summary?: InventoryTriageSummaryOption[];
  settings?: InventoryTriageSettings;
  triage?: InventoryTriagePage | null;
  filters?: InventoryFilterProjection | null;
}

export interface InventoryTriageSettingsResponse {
  ok: boolean;
  settings?: InventoryTriageSettings;
  message?: InventoryNotice | null;
}

export interface InventoryEnhanceTarget {
  targetId: string;
  label: string;
  characterKey: string;
  purpose: string;
  priority: number;
  baselineAvailable: boolean;
  baselineScore: number | null;
  count: number;
}

export interface InventoryEnhanceRow {
  position: number;
  index: number;
  artifactId: string;
  kind: "artifact";
  key: string;
  name: string;
  subtitle: string;
  rarity: number;
  level: number;
  slotLabel: string;
  mainStatText: string;
  nextCheckpoint: number;
  maxLevel: number;
  exactRolls: boolean;
  missingRolls: boolean;
  starter: boolean;
  improvementProbability: number | null;
  expectedPositiveGain: number | null;
  starterProbability: number | null;
  starterThreshold: number | null;
  maxGain: number;
  targetLabel: string | null;
  otherTargetLabels: string[];
  targetLabels: string[];
  artifact: InventoryArtifactDetail | null;
  icon: InventoryIconRequest | null;
  link: InventoryLinkRef | null;
  missingText: string | null;
  cardTestId: string;
  titleTestId: string;
  subtitleTestId: string;
  probabilityTestId: string;
  gainTestId: string;
  checkpointTestId: string;
  targetsTestId: string;
  removeTestId: string;
  iconTestId: string;
}

export interface InventoryEnhanceResponse {
  available: boolean;
  error?: string;
  uid?: string | null;
  selectedIndex?: number;
  targetId?: string;
  sort?: "expectedGain" | "probability";
  targets?: InventoryEnhanceTarget[];
  total?: number;
  page?: number;
  pageCount?: number;
  pageSize?: number;
  excludedCount?: number;
  rows?: InventoryEnhanceRow[];
}

export interface InventoryExportResponse {
  ok: boolean;
  status?: "saved" | "cancelled" | "failed";
  path?: string;
  message?: InventoryNotice | null;
  weapons?: number;
  artifacts?: number;
  materials?: number;
}
