//! Thin typed wrapper around the Rust `NativeProfile` service module.

import { NativeProfile } from "genshin-go/native";
import type {
  GrowthDashboardResponse,
  GrowthEditorResponse,
  GrowthKind,
  GrowthPlansResponse,
  GrowthPreviewResponse,
  GrowthSaveResponse,
  GrowthSearchResponse,
  IconRef,
  ProfileSnapshot,
  ProfileSubscription,
  PresetWearPreview,
} from "./types";

function asSnapshotPromise(value: unknown): Promise<ProfileSnapshot> {
  return value as Promise<ProfileSnapshot>;
}

export function subscribeProfile(
  listener: (snapshot: ProfileSnapshot) => void,
): ProfileSubscription {
  return NativeProfile.subscribe((value: unknown) => {
    listener(value as ProfileSnapshot);
  }) as ProfileSubscription;
}

export function unsubscribeProfile(token: number): void {
  NativeProfile.unsubscribe(token);
}

export type ProfileIconStatus = "ready" | "missing" | "failed";

let profileIconRequests = 0;
let growthPlansRequests = 0;
let growthDashboardRequests = 0;
let selectCharacterRequests = 0;

export interface ProfileBridgeCounters {
  icon: number;
  growthPlans: number;
  growthDashboard: number;
  selectCharacter: number;
}

/** Test-facing bridge call counters for profile performance probes. */
export function profileBridgeCounters(): ProfileBridgeCounters {
  return {
    icon: profileIconRequests,
    growthPlans: growthPlansRequests,
    growthDashboard: growthDashboardRequests,
    selectCharacter: selectCharacterRequests,
  };
}

/** Clears the profile bridge call counters for a new probe scenario. */
export function resetProfileBridgeCounters(): void {
  profileIconRequests = 0;
  growthPlansRequests = 0;
  growthDashboardRequests = 0;
  selectCharacterRequests = 0;
}

export interface ProfileIconResult {
  status: ProfileIconStatus;
  path: string | null;
  reason: string | null;
}

export async function loadProfileIcon(ref: IconRef): Promise<ProfileIconResult> {
  profileIconRequests += 1;
  const value = await (NativeProfile.icon(ref) as Promise<unknown>);
  if (typeof value === "string") {
    return { status: "ready", path: value, reason: null };
  }
  if (value && typeof value === "object") {
    const record = value as { status?: unknown; path?: unknown; reason?: unknown };
    if (record.status === "ready" || record.status === "missing" || record.status === "failed") {
      return {
        status: record.status,
        path: typeof record.path === "string" ? record.path : null,
        reason: typeof record.reason === "string" ? record.reason : null,
      };
    }
  }
  return { status: "failed", path: null, reason: "unavailable" };
}

export function selectProfileCharacter(identity: string): Promise<ProfileSnapshot> {
  selectCharacterRequests += 1;
  return asSnapshotPromise(NativeProfile.selectCharacter(identity));
}

export function backToRoster(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.backToRoster());
}

export function presetCreate(identity?: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(
    NativeProfile.presetCreate(identity ? { identity } : {}),
  );
}

export function presetEdit(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetEdit({ presetId }));
}

export function presetCloseEditor(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetCloseEditor());
}

export function presetSetName(name: string): void {
  NativeProfile.presetSetName({ name });
}

export function presetSlotWarehouse(slot: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSlotWarehouse({ slot }));
}

export function presetSlotCurrent(slot: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSlotCurrent({ slot }));
}

export function presetSlotClear(slot: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSlotClear({ slot }));
}

export function presetPickerFilter(setKey: string | null): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetPickerFilter({ setKey }));
}

export function presetPickerSort(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetPickerSort());
}

export function presetPickerSelect(index: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetPickerSelect({ index }));
}

export function presetPickerClose(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetPickerClose());
}

export function presetSave(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSave());
}

export function presetDeleteRequest(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetDeleteRequest({ presetId }));
}

export function presetDeleteCancel(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetDeleteCancel());
}

export function presetDeleteConfirm(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetDeleteConfirm());
}

export function presetWearOpen(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetWearOpen({ presetId }));
}

export function presetWearTarget(
  presetId: number,
  targetGuid: string,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetWearTarget({ presetId, targetGuid }));
}

export function presetWearPreview(
  presetId: number,
  targetGuid: string,
): Promise<PresetWearPreview> {
  return NativeProfile.presetWearPreview({
    presetId,
    targetGuid,
  }) as Promise<PresetWearPreview>;
}

export function presetWearCancel(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetWearCancel());
}

export function presetWearConfirm(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetWearConfirm());
}

export function presetAutoToggle(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetAutoToggle({ presetId }));
}

export function presetAutoConfig(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetAutoConfig({ presetId }));
}

export function presetSceneAddCurrent(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSceneAddCurrent({ presetId }));
}

export function presetSceneAdd(
  presetId: number,
  raw: string,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSceneAdd({ presetId, raw }));
}

export function presetSceneRemove(
  presetId: number,
  sceneId: string,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetSceneRemove({ presetId, sceneId }));
}

export function presetTeamToggle(
  presetId: number,
  memberGuid: string,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetTeamToggle({ presetId, memberGuid }));
}

export function presetTeamClear(presetId: number): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.presetTeamClear({ presetId }));
}

export function growthDelete(
  uid: string,
  kind: GrowthKind,
  key: string,
): GrowthSaveResponse {
  return NativeProfile.growthDelete(kind, key, uid) as GrowthSaveResponse;
}

export function growthDashboard(uid: string): GrowthDashboardResponse {
  growthDashboardRequests += 1;
  return NativeProfile.growthDashboard(uid) as GrowthDashboardResponse;
}

export function growthPlans(kind: GrowthKind, uid: string): GrowthPlansResponse {
  growthPlansRequests += 1;
  return NativeProfile.growthPlans(kind, uid) as GrowthPlansResponse;
}

export function growthSearch(
  kind: GrowthKind,
  query: string,
  page: number,
): GrowthSearchResponse {
  return NativeProfile.growthSearch(kind, query, page) as GrowthSearchResponse;
}

export function growthEditor(
  kind: GrowthKind,
  key: string,
  uid: string,
): GrowthEditorResponse {
  return NativeProfile.growthEditor(kind, key, uid) as GrowthEditorResponse;
}

export function growthPreview(request: {
  uid: string;
  kind: GrowthKind;
  itemKey: string;
  current: string[];
  target: string[];
}): GrowthPreviewResponse {
  return NativeProfile.growthPreview(request) as GrowthPreviewResponse;
}

export function growthSave(request: {
  uid: string;
  kind: GrowthKind;
  itemKey: string;
  current: string[];
  target: string[];
}): GrowthSaveResponse {
  return NativeProfile.growthSave(request) as GrowthSaveResponse;
}

export interface PlannerRunRequest {
  selectedScenarioId: string | null;
  equipment: string;
  allocation: string;
  objective: string;
}

export function plannerAddTarget(identity: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerAddTarget({ identity }));
}

export function plannerUpdateTarget(request: Record<string, unknown>): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerUpdateTarget(request));
}

export function plannerSetTargetEnabled(
  targetId: string,
  enabled: boolean,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerSetTargetEnabled({ targetId, enabled }));
}

export function plannerMoveTarget(
  targetId: string,
  direction: "up" | "down",
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerMoveTarget({ targetId, direction }));
}

export function plannerDeleteTarget(targetId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerDeleteTarget({ targetId }));
}

export function plannerAddScenario(request: {
  name: string;
  equipment: string;
  allocation: string;
}): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerAddScenario(request));
}

export function plannerUpdateScenario(request: {
  scenarioId: string;
  name: string;
  equipment: string;
  allocation: string;
}): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerUpdateScenario(request));
}

export function plannerDeleteScenario(scenarioId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerDeleteScenario({ scenarioId }));
}

export function plannerRun(request: PlannerRunRequest): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerRun(request));
}

export function plannerCancel(): void {
  plannerCancelCall(NativeProfile.plannerCancel());
}

function plannerCancelCall(value: unknown): void {
  const pending = value as { catch?: (handler: () => void) => void };
  if (typeof pending?.catch === "function") {
    pending.catch(() => {});
  }
}

export function plannerSavePreset(targetId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerSavePreset({ targetId }));
}

export function plannerSavePresetConfirm(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerSavePresetConfirm());
}

export function plannerSavePresetCancel(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerSavePresetCancel());
}

export interface PlannerResourceRefreshRequest {
  targetId: string;
  onlyInitialFour: boolean;
}

export interface PlannerResourceSaveRequest {
  targetId?: string | null;
  elixirBudget?: number | null;
  dustBudget?: number | null;
  progress?: number;
  stage?: number;
  days?: number;
  dailyResin?: number;
  resinPerRun?: number;
  onlyInitialFour?: boolean;
}

export interface PlannerResourceLongRequest {
  targetId: string;
  onlyInitialFour: boolean;
  progress: number;
  stage: number;
  days: number;
  dailyResin: number;
  resinPerRun?: number;
}

export function plannerResourceRefresh(
  request: PlannerResourceRefreshRequest,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerResourceRefresh(request));
}

export function plannerResourceSave(
  request: PlannerResourceSaveRequest,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerResourceSave(request));
}

export function plannerResourceLong(
  request: PlannerResourceLongRequest,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativeProfile.plannerResourceLong(request));
}

export function plannerResourceCancel(): void {
  plannerCancelCall(NativeProfile.plannerResourceCancel());
}

export function plannerResourceProgress(): Promise<{ active: boolean; progress: number }> {
  return NativeProfile.plannerResourceProgress() as Promise<{
    active: boolean;
    progress: number;
  }>;
}
