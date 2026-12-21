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
  stageNumber: number | null;
  stageBadge: string | null;
  hidden: boolean;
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
  checked?: "true" | "false" | "mixed";
  toggleLabel?: string;
  toggleTestId?: string;
  toggleIds?: number[];
  toggleCompleted?: boolean;
  groupTestId?: string;
  rows: AchievementRowProjection[];
}

export interface AchievementFilterProjection {
  selected: "all" | "incomplete" | "complete";
  counts: { total: number; completed: number; incomplete: number };
  hiddenOnly: boolean;
  version: string | null;
  versionLabel: string;
  versions: { value: string; label: string }[];
}

export interface AchievementOverviewProjection {
  category: string;
  categoryName: string;
  completed: number;
  total: number;
  percent: number;
  earnedReward: number;
  totalReward: number;
  hiddenCompleted: number;
  hiddenTotal: number;
  allCompleted: boolean;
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

export interface AchievementCollectionItem {
  key: string;
  id?: number;
  name: string;
  label: string;
  selected: boolean;
  testId: string;
}

export interface AchievementCollectionsProjection {
  page: number;
  pageCount: number;
  pageSize: number;
  total: number;
  status: string;
  statusTestId: string;
  prevTestId: string;
  nextTestId: string;
  all: AchievementCollectionItem;
  items: AchievementCollectionItem[];
  outside: AchievementCollectionItem | null;
}

export interface AchievementBrowseResponse {
  available: boolean;
  uid?: string | null;
  error?: string;
  warning?: string;
  heading?: { uid: string; title: string; catalogText: string };
  hasRecords?: boolean;
  overview?: AchievementOverviewProjection;
  filters?: AchievementFilterProjection;
  batch?: AchievementBatchProjection | null;
  page?: AchievementPageProjection;
  groups?: AchievementGroupProjection[];
  listStats?: { completed: number; total: number };
  collections?: AchievementCollectionsProjection;
  selector?: AchievementCollectionsProjection;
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
