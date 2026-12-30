//! Pure local UI state aliases and empty fallbacks for the profile pages.
//!
//! Bridge contracts come from the NSH-generated `genshin-go/native` module.

import type {
  GrowthDashboardResponse,
  NoticeSnapshot,
  PlannerResourceSnapshot,
  PlannerSnapshot,
  ProfileIconRef,
  ProfileSnapshot,
} from "genshin-go/native";

export type IconRef = ProfileIconRef;

export type ProfileNotice = NoticeSnapshot;

export type PlannerNotice = NoticeSnapshot;

export type PlannerSetKind = "any" | "fourPiece" | "twoPlusTwo";

export type GrowthKind = "character" | "weapon";

export function emptyPlannerResourceSnapshot(): PlannerResourceSnapshot {
  return {
    targetId: null,
    onlyInitialFour: false,
    elixirBudget: 0,
    dustBudget: 0,
    elixirBudgetSource: "missing",
    dustBudgetSource: "missing",
    elixirInventoryQuantity: null,
    dustInventoryQuantity: null,
    progress: 0,
    stage: 0,
    nextGuarantee: 3,
    days: 30,
    dailyResin: 180,
    resinPerRun: 20,
    slotCosts: { elixir: [], dust: [] },
    report: null,
    longRun: { running: false, progress: 0, result: null, error: null },
    error: null,
  };
}

export function emptyPlannerSnapshot(): PlannerSnapshot {
  return {
    state: "noUid",
    uid: null,
    hasSnapshot: false,
    hasRoster: false,
    capturedText: null,
    roster: [],
    targets: [],
    scenarios: [],
    meta: {
      setOptions: [],
      mainStatOptions: [],
      substatOptions: [],
      equipmentOptions: [],
      allocationOptions: [],
      objectiveOptions: [],
    },
    result: null,
    resource: emptyPlannerResourceSnapshot(),
    error: null,
    notice: null,
    saveConfirm: null,
  };
}

export function emptyProfileSnapshot(): ProfileSnapshot {
  return {
    loadError: null,
    activeUid: null,
    proxy: { writable: false, label: "离线", detail: "", readOnlyHint: null },
    roleData: { roster: 0, growth: 0, inventory: 0 },
    counts: { growth: 0, presets: 0 },
    roster: { state: "noUid", cards: [] },
    detail: null,
    planner: emptyPlannerSnapshot(),
  };
}

export function emptyGrowthDashboard(): GrowthDashboardResponse {
  return {
    ok: true,
    plans: { character: [], weapon: [] },
    upgradeable: [],
    summary: { rows: [] },
    today: { weekday: 0, weekdays: [], open: [] },
  };
}
