//! Pure QueryState reducer and invariants for the inventory workspace.
//!
//! Every piece of inventory query/view/selection/dialog/async state lives in
//! one immutable `QueryState`. The workspace owns exactly one UID-linked
//! signal holding this state; the reducer centralizes derived invalidation so
//! adding a filter only needs the filter key and its default value here.

import type {
  InventoryArtifactAnalysisResponse,
  InventoryEnhanceResponse,
  InventoryImportMetadata,
  InventoryImportPreviewResponse,
} from "genshin-go/native";
import type {
  InventoryArtifactViewKey,
  InventoryCategoryKey,
  InventoryItemViewKey,
  InventoryNotice,
  InventoryTabKey,
} from "./types";

export type InventoryEnhanceSort = "expectedGain" | "probability";

export interface PendingImportState {
  metadata: InventoryImportMetadata;
  timestamp: string;
  omittedConfirmed: boolean;
  preview: InventoryImportPreviewResponse | null;
}

export interface InventoryFilters {
  rarity: string;
  slot: string;
  set: string;
  weaponType: string;
  locked: string;
  equipped: string;
}

export type InventoryFilterKey = keyof InventoryFilters;

export interface InventoryTriageState {
  filter: string;
  page: number;
  revision: number;
  data: InventoryArtifactAnalysisResponse | null;
}

export interface InventoryEnhanceState {
  target: string;
  sort: InventoryEnhanceSort;
  page: number;
  excluded: string[];
  data: InventoryEnhanceResponse | null;
}

export interface InventoryExpandedState {
  historyOpen: boolean;
  setPopoverOpen: boolean;
}

export interface InventoryImportFlowState {
  open: boolean;
  path: string;
  message: InventoryNotice | null;
  pending: PendingImportState | null;
}

export interface InventorySyncState {
  open: boolean;
  syncing: boolean;
  message: InventoryNotice | null;
}

export interface QueryState {
  tab: InventoryTabKey;
  itemView: InventoryItemViewKey;
  artifactView: InventoryArtifactViewKey;
  order: string;
  query: string;
  filters: InventoryFilters;
  page: number;
  historyIndex: number;
  historyPage: number;
  expanded: InventoryExpandedState;
  selectedItemIndex: number | null;
  compareBaseId: number | null;
  compareTargetId: number | null;
  revision: number;
  triage: InventoryTriageState;
  conclusionData: InventoryArtifactAnalysisResponse | null;
  enhance: InventoryEnhanceState;
  importFlow: InventoryImportFlowState;
  sync: InventorySyncState;
  exporting: boolean;
  exportConfirmOpen: boolean;
  triageResetOpen: boolean;
}

export const RARITY_FILTERS = [
  { value: "all", label: "全部星级" },
  { value: "5", label: "5 星" },
  { value: "4", label: "4 星" },
  { value: "3", label: "3 星" },
] as const;

export const SLOT_FILTERS = [
  { value: "all", label: "全部位" },
  { value: "flower", label: "生之花" },
  { value: "plume", label: "死之羽" },
  { value: "sands", label: "时之沙" },
  { value: "goblet", label: "空之杯" },
  { value: "circlet", label: "理之冠" },
] as const;

export const WEAPON_TYPE_FILTERS = [
  { value: "all", label: "全类型", query: "all" },
  { value: "sword", label: "单手剑", query: "单手剑" },
  { value: "claymore", label: "双手剑", query: "双手剑" },
  { value: "polearm", label: "长柄武器", query: "长柄武器" },
  { value: "bow", label: "弓", query: "弓" },
  { value: "catalyst", label: "法器", query: "法器" },
] as const;

export const INVENTORY_FILTER_KEYS: readonly InventoryFilterKey[] = [
  "rarity",
  "slot",
  "set",
  "weaponType",
  "locked",
  "equipped",
];

function createInitialFilters(): InventoryFilters {
  const filters = {} as InventoryFilters;
  for (const key of INVENTORY_FILTER_KEYS) {
    filters[key] = "all";
  }
  return filters;
}

export function createInitialQueryState(): QueryState {
  return {
    tab: "weapons",
    itemView: "grid",
    artifactView: "all",
    order: "rarity",
    query: "",
    filters: createInitialFilters(),
    page: 0,
    historyIndex: 0,
    historyPage: 0,
    expanded: {
      historyOpen: false,
      setPopoverOpen: false,
    },
    selectedItemIndex: null,
    compareBaseId: null,
    compareTargetId: null,
    revision: 0,
    triage: {
      filter: "all",
      page: 0,
      revision: 0,
      data: null,
    },
    conclusionData: null,
    enhance: {
      target: "all",
      sort: "expectedGain",
      page: 0,
      excluded: [],
      data: null,
    },
    importFlow: {
      open: false,
      path: "",
      message: null,
      pending: null,
    },
    sync: {
      open: false,
      syncing: false,
      message: null,
    },
    exporting: false,
    exportConfirmOpen: false,
    triageResetOpen: false,
  };
}

export type QueryAction =
  | { type: "tab"; tab: InventoryTabKey }
  | { type: "itemView"; view: InventoryItemViewKey }
  | { type: "artifactView"; view: InventoryArtifactViewKey }
  | { type: "order"; order: string }
  | { type: "query"; query: string }
  | { type: "filter"; key: InventoryFilterKey; value: string }
  | { type: "resetFilters" }
  | { type: "page"; page: number }
  | { type: "selectItem"; index: number }
  | { type: "historyOpen"; open: boolean }
  | { type: "historyPage"; page: number }
  | { type: "selectHistory"; index: number }
  | { type: "setPopoverOpen"; open: boolean }
  | { type: "compareBase"; id: number }
  | { type: "compareTarget"; id: number }
  | { type: "refresh" }
  | { type: "triageFilter"; filter: string }
  | { type: "triagePage"; page: number }
  | { type: "triageSettingsReset"; reset: boolean }
  | { type: "triageResetOpen"; open: boolean }
  | { type: "triageResult"; response: InventoryArtifactAnalysisResponse }
  | { type: "conclusionResult"; response: InventoryArtifactAnalysisResponse }
  | { type: "enhanceTarget"; target: string }
  | { type: "enhanceSort"; sort: InventoryEnhanceSort }
  | { type: "enhancePage"; page: number }
  | { type: "enhanceRemove"; artifactId: string }
  | { type: "enhanceRestore" }
  | { type: "enhanceResult"; response: InventoryEnhanceResponse }
  | { type: "importOpen" }
  | { type: "importClose" }
  | { type: "importPath"; path: string }
  | { type: "importReadFailed"; message: InventoryNotice | null }
  | { type: "importReady"; pending: PendingImportState }
  | { type: "importClear" }
  | { type: "importTimestamp"; value: string }
  | { type: "importToggleOmitted" }
  | {
      type: "importPreview";
      preview: InventoryImportPreviewResponse | null;
      message: InventoryNotice | null;
    }
  | { type: "importMessage"; message: InventoryNotice | null }
  | { type: "importCancelled" }
  | { type: "importCommitted" }
  | { type: "importCommitFailed"; message: InventoryNotice | null }
  | { type: "syncOpen" }
  | { type: "syncClose" }
  | { type: "syncStart" }
  | { type: "syncFinish"; ok: boolean; notice: InventoryNotice | null }
  | { type: "syncCancel"; notice: InventoryNotice | null }
  | { type: "syncFail"; notice: InventoryNotice }
  | { type: "exportStart" }
  | { type: "exportFinish" }
  | { type: "exportConfirmOpen"; open: boolean };

/**
 * Applies a query-criteria mutation (search, filter, sort, category tab,
 * reset). Every criteria change derives the same invalidation in one place:
 * page returns to first page, explicit item selection clears and the set-filter
 * popover collapses. Adding a filter to `InventoryFilters` therefore inherits
 * the reset behavior without touching any invalidation list.
 */
function withCriteriaChange(
  state: QueryState,
  patch: Partial<QueryState>,
): QueryState {
  return {
    ...state,
    ...patch,
    page: 0,
    selectedItemIndex: null,
    expanded: {
      ...(patch.expanded ?? state.expanded),
      setPopoverOpen: false,
    },
  };
}

function clearSelection(
  state: QueryState,
  patch: Partial<QueryState>,
): QueryState {
  return {
    ...state,
    ...patch,
    selectedItemIndex: null,
  };
}

function withRefresh(state: QueryState): QueryState {
  return {
    ...state,
    revision: state.revision + 1,
    selectedItemIndex: null,
    compareBaseId: null,
    compareTargetId: null,
  };
}

function resetMainFilters(filters: InventoryFilters): InventoryFilters {
  const next = { ...filters };
  for (const key of INVENTORY_FILTER_KEYS) {
    next[key] = "all";
  }
  return next;
}

function selectTabState(
  state: QueryState,
  next: InventoryTabKey,
): QueryState {
  let filters = state.filters;
  if (next !== "artifacts") {
    filters = {
      ...filters,
      rarity: "all",
      slot: "all",
      set: "all",
      locked: "all",
      equipped: "all",
    };
  }
  if (next !== "weapons") {
    filters = { ...filters, weaponType: "all" };
  }
  let order = state.order;
  if (next === "materials" && order === "level") {
    order = "rarity";
  } else if ((next === "weapons" || next === "compare") && order === "quantity") {
    order = "rarity";
  }
  return withCriteriaChange(state, {
    tab: next,
    filters,
    order,
    triage: { ...state.triage, data: null },
    enhance: { ...state.enhance, data: null },
  });
}

export function reduceQueryState(state: QueryState, action: QueryAction): QueryState {
  switch (action.type) {
    case "tab":
      return selectTabState(state, action.tab);
    case "itemView":
      return {
        ...state,
        itemView: action.view === "table" ? "table" : "grid",
      };
    case "artifactView":
      return clearSelection(state, {
        artifactView: action.view,
        triage: { ...state.triage, page: 0, data: null },
        enhance: { ...state.enhance, page: 0, data: null },
        expanded: { ...state.expanded, setPopoverOpen: false },
      });
    case "order":
      return withCriteriaChange(state, { order: action.order });
    case "query":
      return withCriteriaChange(state, { query: action.query });
    case "filter":
      if (state.filters[action.key] === action.value) return state;
      return withCriteriaChange(state, {
        filters: { ...state.filters, [action.key]: action.value },
      });
    case "resetFilters":
      return withCriteriaChange(state, {
        filters: resetMainFilters(state.filters),
        query: "",
      });
    case "page":
      return clearSelection(state, { page: action.page });
    case "selectItem":
      return { ...state, selectedItemIndex: action.index };
    case "historyOpen":
      return {
        ...state,
        expanded: { ...state.expanded, historyOpen: action.open },
      };
    case "historyPage":
      return { ...state, historyPage: action.page };
    case "selectHistory":
      return clearSelection(state, {
        historyIndex: action.index,
        page: 0,
        triage: { ...state.triage, page: 0, data: null },
        conclusionData: null,
        enhance: { ...state.enhance, page: 0, excluded: [], data: null },
      });
    case "setPopoverOpen":
      return {
        ...state,
        expanded: { ...state.expanded, setPopoverOpen: action.open },
      };
    case "compareBase":
      return { ...state, compareBaseId: action.id };
    case "compareTarget":
      return { ...state, compareTargetId: action.id };
    case "refresh":
      return withRefresh(state);
    case "triageFilter":
      return clearSelection(state, {
        triage: { ...state.triage, filter: action.filter, page: 0, data: null },
      });
    case "triagePage":
      return clearSelection(state, {
        triage: { ...state.triage, page: action.page },
      });
    case "triageSettingsReset": {
      const next: QueryState = {
        ...state,
        triage: {
          ...state.triage,
          revision: state.triage.revision + 1,
        },
        selectedItemIndex: null,
      };
      if (action.reset) {
        return {
          ...next,
          triage: { ...next.triage, data: null },
          conclusionData: null,
          triageResetOpen: false,
        };
      }
      return next;
    }
    case "triageResetOpen":
      return { ...state, triageResetOpen: action.open };
    case "triageResult":
      return {
        ...state,
        triage: { ...state.triage, data: action.response },
      };
    case "conclusionResult":
      return { ...state, conclusionData: action.response };
    case "enhanceTarget":
      return clearSelection(state, {
        enhance: { ...state.enhance, target: action.target, page: 0, data: null },
      });
    case "enhanceSort":
      return clearSelection(state, {
        enhance: {
          ...state.enhance,
          sort: action.sort === "probability" ? "probability" : "expectedGain",
          page: 0,
          data: null,
        },
      });
    case "enhancePage":
      return clearSelection(state, {
        enhance: { ...state.enhance, page: action.page },
      });
    case "enhanceRemove":
      if (state.enhance.excluded.includes(action.artifactId)) return state;
      return clearSelection(state, {
        enhance: {
          ...state.enhance,
          excluded: [...state.enhance.excluded, action.artifactId],
          page: 0,
          data: null,
        },
      });
    case "enhanceRestore":
      return clearSelection(state, {
        enhance: { ...state.enhance, excluded: [], page: 0, data: null },
      });
    case "enhanceResult":
      return {
        ...state,
        enhance: { ...state.enhance, data: action.response },
      };
    case "importOpen":
      return {
        ...state,
        importFlow: { ...state.importFlow, open: true, message: null },
      };
    case "importClose":
      return { ...state, importFlow: { ...state.importFlow, open: false } };
    case "importPath":
      return {
        ...state,
        importFlow: {
          ...state.importFlow,
          path: action.path,
          message: null,
          pending: null,
        },
      };
    case "importReadFailed":
      return {
        ...state,
        importFlow: { ...state.importFlow, message: action.message, pending: null },
      };
    case "importReady":
      return {
        ...state,
        importFlow: { ...state.importFlow, message: null, pending: action.pending },
      };
    case "importClear":
      return {
        ...state,
        importFlow: { ...state.importFlow, message: null, pending: null },
      };
    case "importTimestamp": {
      const pending = state.importFlow.pending;
      if (!pending) return state;
      return {
        ...state,
        importFlow: {
          ...state.importFlow,
          message: null,
          pending: { ...pending, timestamp: action.value, preview: null },
        },
      };
    }
    case "importToggleOmitted": {
      const pending = state.importFlow.pending;
      if (!pending) return state;
      return {
        ...state,
        importFlow: {
          ...state.importFlow,
          message: null,
          pending: {
            ...pending,
            omittedConfirmed: !pending.omittedConfirmed,
            preview: null,
          },
        },
      };
    }
    case "importPreview": {
      const pending = state.importFlow.pending;
      if (!pending) {
        return { ...state, importFlow: { ...state.importFlow, message: action.message } };
      }
      return {
        ...state,
        importFlow: {
          ...state.importFlow,
          message: action.message,
          pending: { ...pending, preview: action.preview },
        },
      };
    }
    case "importMessage":
      return {
        ...state,
        importFlow: { ...state.importFlow, message: action.message },
      };
    case "importCancelled":
      return {
        ...state,
        importFlow: { ...state.importFlow, open: false, message: null, pending: null },
      };
    case "importCommitted":
      return withRefresh({
        ...state,
        importFlow: {
          ...state.importFlow,
          open: false,
          path: "",
          message: null,
          pending: null,
        },
      });
    case "importCommitFailed":
      return {
        ...state,
        importFlow: { ...state.importFlow, message: action.message },
      };
    case "syncOpen":
      return {
        ...state,
        sync: { ...state.sync, open: true, message: null },
      };
    case "syncClose":
      return { ...state, sync: { ...state.sync, open: false } };
    case "syncStart":
      return {
        ...state,
        sync: { ...state.sync, syncing: true, message: null },
      };
    case "syncFinish": {
      const next: QueryState = {
        ...state,
        sync: {
          ...state.sync,
          open: false,
          syncing: false,
          message: action.notice ?? state.sync.message,
        },
      };
      return action.ok ? withRefresh(next) : next;
    }
    case "syncCancel":
      return {
        ...state,
        sync: {
          ...state.sync,
          syncing: false,
          message: action.notice ?? state.sync.message,
        },
      };
    case "syncFail":
      return {
        ...state,
        sync: { ...state.sync, open: false, syncing: false, message: action.notice },
      };
    case "exportStart":
      return { ...state, exporting: true };
    case "exportFinish":
      return { ...state, exporting: false };
    case "exportConfirmOpen":
      return { ...state, exportConfirmOpen: action.open };
    default:
      return state;
  }
}

export function categoryOf(tab: InventoryTabKey): InventoryCategoryKey {
  return tab === "compare" ? "weapons" : tab;
}

export function hasActiveFilters(state: QueryState): boolean {
  return (
    state.query.trim() !== "" ||
    Object.values(state.filters).some((value) => value !== "all")
  );
}

/** Returns human-readable invariant violations; empty means consistent. */
export function queryStateInvariantViolations(state: QueryState): string[] {
  const violations: string[] = [];
  const nonNegative = (label: string, value: number) => {
    if (!Number.isInteger(value) || value < 0) {
      violations.push(`${label} must be a non-negative integer (got ${value})`);
    }
  };
  nonNegative("page", state.page);
  nonNegative("historyIndex", state.historyIndex);
  nonNegative("historyPage", state.historyPage);
  nonNegative("revision", state.revision);
  nonNegative("triage.page", state.triage.page);
  nonNegative("triage.revision", state.triage.revision);
  nonNegative("enhance.page", state.enhance.page);
  if (state.selectedItemIndex !== null) {
    nonNegative("selectedItemIndex", state.selectedItemIndex);
  }
  if (
    state.compareBaseId !== null &&
    (!Number.isInteger(state.compareBaseId) || state.compareBaseId < 0)
  ) {
    violations.push(`compareBaseId must be a non-negative integer or null`);
  }
  if (
    state.compareTargetId !== null &&
    (!Number.isInteger(state.compareTargetId) || state.compareTargetId < 0)
  ) {
    violations.push(`compareTargetId must be a non-negative integer or null`);
  }
  const validTabs: InventoryTabKey[] = ["weapons", "artifacts", "materials", "compare"];
  if (!validTabs.includes(state.tab)) {
    violations.push(`unknown tab ${String(state.tab)}`);
  }
  if (state.itemView !== "grid" && state.itemView !== "table") {
    violations.push(`unknown itemView ${String(state.itemView)}`);
  }
  const validArtifactViews: InventoryArtifactViewKey[] = [
    "all",
    "triage",
    "filters",
    "enhance",
  ];
  if (!validArtifactViews.includes(state.artifactView)) {
    violations.push(`unknown artifactView ${String(state.artifactView)}`);
  }
  if (state.enhance.sort !== "expectedGain" && state.enhance.sort !== "probability") {
    violations.push(`unknown enhance sort ${String(state.enhance.sort)}`);
  }
  for (const key of INVENTORY_FILTER_KEYS) {
    if (typeof state.filters[key] !== "string" || state.filters[key].length === 0) {
      violations.push(`filter ${key} must be a non-empty string`);
    }
  }
  return violations;
}

export function assertQueryStateInvariants(state: QueryState): void {
  const violations = queryStateInvariantViolations(state);
  if (violations.length > 0) {
    throw new Error(`QueryState invariant violation: ${violations.join("; ")}`);
  }
}
