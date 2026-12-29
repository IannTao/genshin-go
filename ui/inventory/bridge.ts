//! Thin typed wrapper around the Rust `InventoryBridge` native module.

import { InventoryBridge } from "genshin-go/native";
import type {
  InventoryArtifactAnalysisResponse,
  InventoryBrowseResponse,
  InventoryDiffResponse,
  InventoryEnhanceResponse,
  InventoryExportResponse,
  InventoryIconRequest,
  InventoryImportCommitResponse,
  InventoryImportPreviewResponse,
  InventoryImportReadResponse,
  InventoryNotice,
  InventoryPickResponse,
  InventoryTriageSettings,
  InventoryTriageSettingsResponse,
} from "./types";

export interface InventoryBrowseRequest {
  category: string;
  order: string;
  query: string;
  page: number;
  pageSize?: number;
  /** Snapshot history index (0 = latest snapshot covering the category), not item selection. */
  selectedIndex: number;
  historyPage: number;
  rarity?: number | null;
  slot?: string;
  set?: string;
  locked?: string;
  equipped?: string;
  weaponType?: string;
}

export function browseInventory(request: InventoryBrowseRequest): InventoryBrowseResponse {
  return InventoryBridge.browse(request) as InventoryBrowseResponse;
}

export function loadInventoryIcon(request: InventoryIconRequest): Promise<string | null> {
  return InventoryBridge.icon(request) as Promise<string | null>;
}

export function pickInventoryFile(kind: "inventory" | "uiaf"): Promise<InventoryPickResponse> {
  return InventoryBridge.pickFile(kind) as Promise<InventoryPickResponse>;
}

export function readInventoryImport(path: string): InventoryImportReadResponse {
  return InventoryBridge.readImport({ path }) as InventoryImportReadResponse;
}

export function previewInventoryImport(request: {
  token: number;
  uid: string;
  timestamp: string;
  omittedConfirmed: boolean;
}): InventoryImportPreviewResponse {
  return InventoryBridge.previewImport(request) as InventoryImportPreviewResponse;
}

export function commitInventoryImport(request: {
  token: number;
  previewToken: number;
}): Promise<InventoryImportCommitResponse> {
  return InventoryBridge.commitImport(request) as Promise<InventoryImportCommitResponse>;
}

export function cancelInventoryImport(): { message?: InventoryNotice | null } {
  return InventoryBridge.cancelImport() as { message?: InventoryNotice | null };
}

export function syncInventoryMaterials(): Promise<InventoryImportCommitResponse> {
  return InventoryBridge.syncMaterials() as Promise<InventoryImportCommitResponse>;
}

export function cancelInventorySync(): { message?: InventoryNotice | null } {
  return InventoryBridge.cancelSync() as { message?: InventoryNotice | null };
}

export interface InventoryTriageRequest {
  /** Snapshot history index, not item selection. */
  selectedIndex: number;
  view: "triage" | "filters";
  filter: string;
  page: number;
}

export function loadInventoryTriage(
  request: InventoryTriageRequest,
): Promise<InventoryArtifactAnalysisResponse> {
  return InventoryBridge.triage(request) as Promise<InventoryArtifactAnalysisResponse>;
}

export interface InventoryEnhanceRequest {
  /** Snapshot history index, not item selection. */
  selectedIndex: number;
  targetId: string;
  sort: "expectedGain" | "probability";
  excludedIds: string[];
  page: number;
}

export function loadInventoryEnhance(
  request: InventoryEnhanceRequest,
): Promise<InventoryEnhanceResponse> {
  return InventoryBridge.enhance(request) as Promise<InventoryEnhanceResponse>;
}

export function saveInventoryTriageSettings(
  request: Partial<InventoryTriageSettings>,
): InventoryTriageSettingsResponse {
  return InventoryBridge.saveTriageSettings(request) as InventoryTriageSettingsResponse;
}

export function diffInventorySnapshots(
  request: { baseId?: number; targetId?: number },
): InventoryDiffResponse {
  return InventoryBridge.diffSnapshots(request) as InventoryDiffResponse;
}

export function resetInventoryTriageSettings(): InventoryTriageSettingsResponse {
  return InventoryBridge.resetTriageSettings() as InventoryTriageSettingsResponse;
}

export function exportInventorySnapshot(): Promise<InventoryExportResponse> {
  return InventoryBridge.exportSnapshot() as Promise<InventoryExportResponse>;
}
