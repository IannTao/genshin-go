//! Thin typed wrapper around the Rust profile-domain modules
//! (`docs/architecture/profile-domain.md`: NativeProfile / NativePlanner / NativeGrowth).

import { NativeGrowth, NativePlanner, NativeProfile } from "genshin-go/native";
import type {
  GrowthDashboardResponse,
  GrowthEditorResponse,
  GrowthKind,
  GrowthPlansResponse,
  GrowthPreviewResponse,
  GrowthSaveResponse,
  GrowthSearchResponse,
  ProfileSnapshot,
  ProfileSubscription,
  PresetWearPreview,
} from "./types";

function asSnapshotPromise(value: unknown): Promise<ProfileSnapshot> {
  return value as Promise<ProfileSnapshot>;
}

export function subscribeProfile(
  listener: (snapshot: ProfileSnapshot) => void,
): Promise<ProfileSubscription> {
  return NativeProfile.subscribe((value: unknown) => {
    listener(value as ProfileSnapshot);
  }) as Promise<ProfileSubscription>;
}

export function unsubscribeProfile(token: number): void {
  NativeProfile.unsubscribe(token);
}

export function selectProfileCharacter(identity: string): Promise<ProfileSnapshot> {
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
): Promise<GrowthSaveResponse> {
  return NativeGrowth.delete(kind, key, uid) as Promise<GrowthSaveResponse>;
}

export function growthDashboard(uid: string): GrowthDashboardResponse {
  return NativeGrowth.dashboard(uid) as GrowthDashboardResponse;
}

export function growthPlans(kind: GrowthKind, uid: string): GrowthPlansResponse {
  return NativeGrowth.plans(kind, uid) as GrowthPlansResponse;
}

export function growthSearch(
  kind: GrowthKind,
  query: string,
  page: number,
): GrowthSearchResponse {
  return NativeGrowth.search(kind, query, page) as GrowthSearchResponse;
}

export function growthEditor(
  kind: GrowthKind,
  key: string,
  uid: string,
): GrowthEditorResponse {
  return NativeGrowth.editor(kind, key, uid) as GrowthEditorResponse;
}

export function growthPreview(request: {
  uid: string;
  kind: GrowthKind;
  itemKey: string;
  current: string[];
  target: string[];
}): GrowthPreviewResponse {
  return NativeGrowth.preview(request) as GrowthPreviewResponse;
}

export function growthSave(request: {
  uid: string;
  kind: GrowthKind;
  itemKey: string;
  current: string[];
  target: string[];
}): Promise<GrowthSaveResponse> {
  return NativeGrowth.save(request) as Promise<GrowthSaveResponse>;
}

export interface PlannerRunRequest {
  selectedScenarioId: string | null;
  equipment: string;
  allocation: string;
  objective: string;
}

export function plannerAddTarget(identity: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.addTarget({ identity }));
}

export function plannerUpdateTarget(request: Record<string, unknown>): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.updateTarget(request));
}

export function plannerSetTargetEnabled(
  targetId: string,
  enabled: boolean,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.setTargetEnabled({ targetId, enabled }));
}

export function plannerMoveTarget(
  targetId: string,
  direction: "up" | "down",
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.moveTarget({ targetId, direction }));
}

export function plannerDeleteTarget(targetId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.deleteTarget({ targetId }));
}

export function plannerAddScenario(request: {
  name: string;
  equipment: string;
  allocation: string;
}): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.addScenario(request));
}

export function plannerUpdateScenario(request: {
  scenarioId: string;
  name: string;
  equipment: string;
  allocation: string;
}): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.updateScenario(request));
}

export function plannerDeleteScenario(scenarioId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.deleteScenario({ scenarioId }));
}

export function plannerRun(request: PlannerRunRequest): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.run(request));
}

export function plannerCancel(): void {
  plannerCancelCall(NativePlanner.cancel());
}

function plannerCancelCall(value: unknown): void {
  const pending = value as { catch?: (handler: () => void) => void };
  if (typeof pending?.catch === "function") {
    pending.catch(() => {});
  }
}

export function plannerSavePreset(targetId: string): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.savePreset({ targetId }));
}

export function plannerSavePresetConfirm(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.savePresetConfirm());
}

export function plannerSavePresetCancel(): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.savePresetCancel());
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
  return asSnapshotPromise(NativePlanner.resourceRefresh(request));
}

export function plannerResourceSave(
  request: PlannerResourceSaveRequest,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.resourceSave(request));
}

export function plannerResourceLong(
  request: PlannerResourceLongRequest,
): Promise<ProfileSnapshot> {
  return asSnapshotPromise(NativePlanner.resourceLong(request));
}

export function plannerResourceCancel(): void {
  plannerCancelCall(NativePlanner.resourceCancel());
}

export function plannerResourceProgress(): Promise<{ active: boolean; progress: number }> {
  return NativePlanner.resourceProgress() as Promise<{
    active: boolean;
    progress: number;
  }>;
}
