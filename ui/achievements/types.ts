//! Typed projections crossed between the Rust achievements bridge and TSX.

import type { EncyclopediaCategoryKey } from "../encyclopedia/types";

export interface AchievementNotice {
  tone: "neutral" | "accent" | "warning" | "danger";
  message: string;
}

export interface AchievementLinkRef {
  category: EncyclopediaCategoryKey;
  slug: string;
  name: string;
  trailName: string;
  testId: string;
}

export interface AchievementRowProjection {
  id: number;
  title: string;
  displayName: string;
  description: string | null;
  completed: boolean;
  badgeLabel: string | null;
  progressLabel: string | null;
  metaLine: string | null;
  completionDetails: string | null;
  completionTime: string | null;
  completionSource: string | null;
  stageNumber: number | null;
  stageBadge: string | null;
  hidden: boolean;
  commission: boolean;
  reward: number | null;
  version: string | null;
  toggleTestId: string;
  toggleLabel: string;
  toggleIds: number[];
  rowTestId: string;
  link: AchievementLinkRef | null;
  missingText: string | null;
}

export interface AchievementGroupProjection {
  id: number;
  multiStage: boolean;
  title?: string;
  headerText?: string;
  completed?: number;
  total?: number;
  totalReward?: number;
  allCompleted?: boolean;
  hidden?: boolean;
  commission?: boolean;
  checked?: "true" | "false" | "mixed";
  toggleLabel?: string;
  toggleTestId?: string;
  toggleIds?: number[];
  toggleCompleted?: boolean;
  groupTestId?: string;
  rows: AchievementRowProjection[];
  stageRows?: AchievementRowProjection[];
}

export interface AchievementFilterProjection {
  selected: "all" | "incomplete" | "complete";
  counts: { total: number; completed: number; incomplete: number };
  hiddenOnly: boolean;
  commissionOnly: boolean;
  version: string | null;
  versionLabel: string;
  versions: { value: string; label: string }[];
  sort: "catalog" | "incomplete" | "rewardDesc" | "versionDesc";
}

export interface AchievementOverviewProjection {
  category: string;
  categoryName: string;
  completed: number;
  total: number;
  percent: number;
  earnedReward: number;
  totalReward: number;
  remainingReward: number;
  pulls: number;
  hiddenCompleted: number;
  hiddenTotal: number;
  hiddenPercent: number;
  allCompleted: boolean;
}

export interface AchievementFilteredProjection {
  total: number;
  completed: number;
  totalReward: number;
  earnedReward: number;
  remainingReward: number;
  pulls: number;
}

export interface AchievementCatalogProjection {
  version: string;
  totalAchievements: number;
  totalGroups: number;
  lastSync: string | null;
}

export interface AchievementBatchProjection {
  label: string;
  name: string;
  completed: boolean;
  targets: number[];
  count: number;
  toggleTestId: string;
}

export interface AchievementPageProjection {
  page: number;
  pageCount: number;
  pageSize: number;
  totalGroups: number;
  status: string | null;
  hasPrev: boolean;
  hasNext: boolean;
  prevTestId: string;
  nextTestId: string;
  statusTestId: string;
  hasGroups: boolean;
}

export interface AchievementCollectionReward {
  id: number;
  name: string;
  key: string;
  iconName: string;
}

export interface AchievementCollectionItem {
  key: string;
  id?: number;
  name: string;
  meta: string;
  selected: boolean;
  testId: string;
  completed?: number;
  total?: number;
  percent?: number;
  earnedReward?: number;
  totalReward?: number;
  remainingReward?: number;
  iconName?: string;
  reward?: AchievementCollectionReward | null;
  kind?: "region" | "challenge" | "other";
}

export interface AchievementCollectionsProjection {
  total: number;
  all: AchievementCollectionItem;
  items: AchievementCollectionItem[];
  outside: AchievementCollectionItem | null;
  quickGroups: { key: "all" | "incomplete" | "region" | "challenge"; count: number }[];
}

export interface AchievementBrowseResponse {
  available: boolean;
  uid?: string | null;
  error?: string;
  warning?: string;
  catalog?: AchievementCatalogProjection;
  hasRecords?: boolean;
  overview?: AchievementOverviewProjection;
  filters?: AchievementFilterProjection;
  filtered?: AchievementFilteredProjection;
  batch?: AchievementBatchProjection | null;
  page?: AchievementPageProjection;
  groups?: AchievementGroupProjection[];
  listStats?: { completed: number; total: number };
  collections?: AchievementCollectionsProjection;
  primogem?: { id: number; iconName: string };
}

export interface AchievementReadImportResponse {
  ok: boolean;
  token?: number;
  uid?: string | null;
  recordCount?: number;
  uids?: string[];
  declaredMissing?: boolean;
  autoTarget?: string | null;
  message?: AchievementNotice | null;
}

export interface AchievementPreviewImportResponse {
  ok: boolean;
  uid?: string;
  summary?: string;
  overlap?: string;
  hasChanges?: boolean;
  added?: number;
  updated?: number;
  unchanged?: number;
  duplicates?: number;
  conflicts?: number;
  message?: AchievementNotice | null;
}

export interface AchievementCommitImportResponse {
  ok: boolean;
  changed?: boolean;
  backupPath?: string;
  summary?: string;
  overlap?: string;
  message?: AchievementNotice | null;
}

export interface AchievementExportResponse {
  ok: boolean;
  path?: string;
  message?: AchievementNotice | null;
}

export interface AchievementPickResponse {
  path: string | null;
  error?: string;
}
