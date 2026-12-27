//! Typed projections crossed between the Rust wishes bridge and TSX.

export type PoolKey = "standard" | "character" | "weapon" | "chronicled" | "beginner";
export type RarityKey = "five" | "four" | "three" | "unknown";
export type TierKey = "good" | "mid" | "high";
export type NoticeTone = "neutral" | "accent" | "warning" | "danger";

export interface BridgeNotice {
  tone: NoticeTone;
  message: string;
}

export interface LinkProjection {
  category: string;
  slug: string;
  name: string;
  trailName?: string;
}

export interface ProgressRecord {
  itemId: string;
  kind: "character" | "weapon" | "unknown";
  kindLabel: string;
  name: string;
  draws: number;
  drawsLabel: string;
  ratio: number;
  tier: TierKey;
  upLabel: string | null;
  target: LinkProjection | null;
}

export interface PoolStatisticsProjection {
  dateRange: string;
  averageTitle: string;
  averageLabel: string;
  fiveLabel: string;
  fourLabel: string;
  threeLabel: string;
  unknownLabel: string | null;
  smallPityRate: string | null;
  smallPityWins: number;
  smallPityAttempts: number;
  guaranteeState: "small" | "large" | "unknown";
  guaranteeLabel: string;
}

export interface PityProjection {
  label: string;
  short: string;
  ratio: number;
  tier: TierKey;
}

export interface PoolCard {
  key: PoolKey;
  label: string;
  cardTestId: string;
  filterLabel: string;
  filterTestId: string;
  fiveToggleTestId: string;
  fourToggleTestId: string;
  progressTestId: string;
  total: number;
  stats: PoolStatisticsProjection;
  pity: {
    five: PityProjection;
    four: PityProjection;
  };
  fiveRecords: ProgressRecord[];
  fourRecords: ProgressRecord[];
}

export interface WishesOverview {
  uid: string;
  total: number;
  pools: PoolCard[];
}

export interface PoolCount {
  key: PoolKey;
  label: string;
  testId: string;
  count: number;
}

export interface WishesSnapshot {
  revision: number;
  dataRevision: number;
  activeUid: string | null;
  uids: string[];
  poolOrder: string[];
  lastSync: string | null;
  error: string | null;
  hasRecords: boolean;
  totalRecords: number;
  overviewError: string | null;
  overview: WishesOverview | null;
  poolCounts: PoolCount[];
  sync: WishSyncProgress;
}

export interface WishSyncProgress {
  running: boolean;
  cancelling: boolean;
  stage: "idle" | "cache" | "fetching";
  poolKey: string;
  poolLabel: string;
  poolIndex: number;
  poolTotal: number;
  fetched: number;
}

export interface WishSyncOutcome {
  status: "completed" | "cancelled" | "error" | "busy";
  code?: string | null;
  cachedUid?: string | null;
  notice: BridgeNotice | null;
  added?: number;
  uid?: string | null;
  snapshot?: WishesSnapshot;
}

export interface PoolOrderOutcome {
  ok: boolean;
  notice: BridgeNotice | null;
  snapshot?: WishesSnapshot;
}

export interface ClearWishesOutcome {
  status: "cleared" | "error";
  backup?: string;
  removed?: number;
  notice: BridgeNotice | null;
  snapshot?: WishesSnapshot;
}

export interface SwitchUidOutcome {
  ok: boolean;
  notice: BridgeNotice | null;
  snapshot?: WishesSnapshot;
}

export interface WishesSubscription {
  token: number;
  snapshot: WishesSnapshot;
}

export interface DetailRow {
  id: string;
  itemId: string;
  name: string;
  kind: "character" | "weapon" | "unknown";
  kindLabel: string;
  poolKey: string;
  poolLabel: string;
  rarityKey: RarityKey;
  rarityLabel: string;
  rarity: number;
  watermark: string;
  timeUtc8: string;
  target: LinkProjection | null;
}

export interface DetailRequest {
  pool?: string | null;
  rarity?: string | null;
  kind?: string | null;
  query?: string;
  page?: number;
}

export interface DetailResponse {
  ok: boolean;
  error: string | null;
  total: number;
  page: number;
  pageCount: number;
  pageSize: number;
  rows: DetailRow[];
}

export interface PendingGroup {
  index: number;
  label: string;
  selected: boolean;
  timezoneLabel: string;
}

export interface PendingTargetOption {
  uid: string;
  selected: boolean;
}

export interface PendingPlan {
  hasTarget: boolean;
  summary: string | null;
  added: number;
  duplicate: number;
  conflict: number;
  conflicts: boolean;
  hasChanges: boolean;
  error: string | null;
  note: string | null;
}

export interface PendingImport {
  sourcePath: string;
  skipped: string[];
  groups: PendingGroup[];
  timezoneLabel: string;
  targetMode: "fixed" | "needs-space" | "no-spaces" | "choose" | "missing";
  targetUid: string | null;
  targetText: string;
  targetOptions: PendingTargetOption[];
  plan: PendingPlan;
}

export interface PendingSelection {
  ok: boolean;
  pending: PendingImport | null;
}

export interface ImportOutcome {
  status: "message" | "imported" | "closed" | "cancelled" | "pending" | "none";
  notice: BridgeNotice | null;
  pending?: PendingImport | null;
  snapshot?: WishesSnapshot;
}

export interface PickFileResponse {
  path: string | null;
  error: string | null;
}

export interface ExportOutcome {
  cancelled?: boolean;
  notice: BridgeNotice | null;
}
