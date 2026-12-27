//! Thin typed wrapper around the Rust `AchievementsBridge` native module.

import { AchievementsBridge } from "genshin-go/native";
import type {
  AchievementBrowseResponse,
  AchievementCommitImportResponse,
  AchievementExportResponse,
  AchievementNotice,
  AchievementPickResponse,
  AchievementPreviewImportResponse,
  AchievementReadImportResponse,
} from "./types";

export interface AchievementIconRequest {
  kind: "group" | "item";
  id: number;
}

export interface AchievementBrowseRequest {
  query: string;
  filters: {
    category: "all" | "outside" | number;
    version: string | null;
    completed: boolean | null;
    hiddenOnly: boolean;
    commissionOnly: boolean;
    sort: "catalog" | "incomplete" | "rewardDesc" | "versionDesc";
  };
  page: number;
  pageSize?: number;
}

export function browseAchievements(
  request: AchievementBrowseRequest,
): AchievementBrowseResponse {
  return AchievementsBridge.browse(request) as AchievementBrowseResponse;
}

export function loadAchievementIcon(request: AchievementIconRequest): Promise<string | null> {
  return AchievementsBridge.icon(request) as Promise<string | null>;
}

export function toggleAchievements(
  changes: { id: number; completed: boolean }[],
): Promise<{ ok: boolean; message?: AchievementNotice | null }> {
  return AchievementsBridge.toggle({ changes }) as Promise<{
    ok: boolean;
    message?: AchievementNotice | null;
  }>;
}

export function pickAchievementsFile(): Promise<AchievementPickResponse> {
  return AchievementsBridge.pickFile() as Promise<AchievementPickResponse>;
}

export function readAchievementsImport(path: string): AchievementReadImportResponse {
  return AchievementsBridge.readImport({ path }) as AchievementReadImportResponse;
}

export function previewAchievementsImport(
  token: number,
  uid: string,
): AchievementPreviewImportResponse {
  return AchievementsBridge.previewImport({ token, uid }) as AchievementPreviewImportResponse;
}

export function commitAchievementsImport(
  token: number,
  uid: string,
): Promise<AchievementCommitImportResponse> {
  return AchievementsBridge.commitImport({ token, uid }) as Promise<AchievementCommitImportResponse>;
}

export function cancelAchievementsImport(): { ok: boolean } {
  return AchievementsBridge.cancelImport() as { ok: boolean };
}

export function exportAchievementsUiaf(uid: string): AchievementExportResponse {
  return AchievementsBridge.exportUiaf({ uid }) as AchievementExportResponse;
}

export function openUiafSpec(): Promise<{ ok: boolean; message?: AchievementNotice }> {
  return AchievementsBridge.openSpec() as Promise<{
    ok: boolean;
    message?: AchievementNotice;
  }>;
}
