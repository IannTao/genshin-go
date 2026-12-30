//! Inventory workspace deep module: one QueryState signal (UID-linked reset),
//! derived selectors, unified async request lanes and bridge-facing actions.

import {
  cleanup,
  computed,
  effect,
  linkedSignal,
  type ViewRef,
} from "nsh";
import { noticeTone } from "../design/components/internal";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { LinkRef } from "../encyclopedia/types";
import { pushNotification } from "../shell/notifications";
import {
  browseInventory,
  cancelInventoryImport,
  cancelInventorySync,
  commitInventoryImport,
  diffInventorySnapshots,
  exportInventorySnapshot,
  loadInventoryEnhance,
  loadInventoryTriage,
  pickInventoryFile,
  previewInventoryImport,
  readInventoryImport,
  resetInventoryTriageSettings,
  saveInventoryTriageSettings,
  syncInventoryMaterials,
  type InventoryBrowseRequest,
  type InventoryEnhanceRequest,
  type InventoryTriageRequest,
} from "./bridge";
import {
  INVENTORY_FILTER_KEYS,
  WEAPON_TYPE_FILTERS,
  categoryOf,
  createInitialQueryState,
  reduceQueryState,
  type InventoryFilterKey,
  type PendingImportState,
  type QueryAction,
  type QueryState,
} from "./query-state";
import { createRequestGuard, type RequestGuard, type RequestTicket } from "./request-guard";
import type {
  InventoryArtifactAnalysisResponse,
  InventoryArtifactViewKey,
  InventoryBrowseResponse,
  InventoryCategoryKey,
  InventoryDiffResponse,
  InventoryEnhanceResponse,
  InventoryEnhanceRow,
  InventoryExportResponse,
  InventoryImportCommitResponse,
  InventoryImportPreviewResponse,
  InventoryImportReadResponse,
  InventoryInspectorItem,
  InventoryItemViewKey,
  InventoryNotice,
  InventoryPickResponse,
  InventoryRow,
  InventoryTabKey,
  InventoryTriageConclusion,
  InventoryTriageRow,
  InventoryTriageSettings,
  InventoryTriageSettingsResponse,
} from "./types";

const PAGE_SIZE = 30;

export interface InventoryWorkspaceProps {
  active: () => boolean;
  uid: () => string | null;
  onOpenAccount: () => void;
}

export interface InventoryWorkspaceRefs {
  importToggle: Array<ViewRef | null>;
  exportTrigger: Array<ViewRef | null>;
  syncToggle: Array<ViewRef | null>;
  resetTrigger: Array<ViewRef | null>;
}

/** Thin adapter over the native InventoryBridge; tests inject a memory stub. */
export interface InventoryAdapter {
  browse(request: InventoryBrowseRequest): InventoryBrowseResponse;
  diff(request: Parameters<typeof diffInventorySnapshots>[0]): InventoryDiffResponse;
  triage(request: InventoryTriageRequest): Promise<InventoryArtifactAnalysisResponse>;
  enhance(request: InventoryEnhanceRequest): Promise<InventoryEnhanceResponse>;
  saveTriageSettings(
    request: Partial<InventoryTriageSettings>,
  ): InventoryTriageSettingsResponse;
  resetTriageSettings(): InventoryTriageSettingsResponse;
  exportSnapshot(): Promise<InventoryExportResponse>;
  pickFile(kind: "inventory" | "uiaf"): Promise<InventoryPickResponse>;
  readImport(path: string): InventoryImportReadResponse;
  previewImport(request: Parameters<typeof previewInventoryImport>[0]): InventoryImportPreviewResponse;
  commitImport(request: Parameters<typeof commitInventoryImport>[0]): Promise<InventoryImportCommitResponse>;
  cancelImport(): { message?: InventoryNotice | null };
  syncMaterials(): Promise<InventoryImportCommitResponse>;
  cancelSync(): { message?: InventoryNotice | null };
}

export const inventoryAdapter: InventoryAdapter = {
  browse: (request) => browseInventory(request),
  diff: (request) => diffInventorySnapshots(request),
  triage: (request) => loadInventoryTriage(request),
  enhance: (request) => loadInventoryEnhance(request),
  saveTriageSettings: (request) => saveInventoryTriageSettings(request),
  resetTriageSettings: () => resetInventoryTriageSettings(),
  exportSnapshot: () => exportInventorySnapshot(),
  pickFile: (kind) => pickInventoryFile(kind),
  readImport: (path) => readInventoryImport(path),
  previewImport: (request) => previewInventoryImport(request),
  commitImport: (request) => commitInventoryImport(request),
  cancelImport: () => cancelInventoryImport(),
  syncMaterials: () => syncInventoryMaterials(),
  cancelSync: () => cancelInventorySync(),
};

export interface InventoryRequestSink {
  triage(response: InventoryArtifactAnalysisResponse): void;
  conclusion(response: InventoryArtifactAnalysisResponse): void;
  enhance(response: InventoryEnhanceResponse): void;
}

export interface InventoryRequests {
  triage(request: InventoryTriageRequest, uid: string): () => void;
  conclusion(request: InventoryTriageRequest, uid: string): () => void;
  enhance(request: InventoryEnhanceRequest, uid: string): () => void;
  dispose(): void;
}

interface RequestLane {
  guard: RequestGuard;
  uid: string | null;
}

function createRequestLane(): RequestLane {
  return { guard: createRequestGuard(), uid: null };
}

function runLane<T extends { uid?: string | null }>(
  lane: RequestLane,
  uid: string,
  request: () => Promise<T>,
  onValue: (value: T) => void,
  onError: () => void,
): () => void {
  lane.uid = uid;
  const ticket: RequestTicket = lane.guard.begin();
  request().then(
    (response) => {
      if (!lane.guard.isCurrent(ticket) || lane.uid !== uid) return;
      if (response.uid != null && response.uid !== uid) return;
      onValue(response);
    },
    () => {
      if (!lane.guard.isCurrent(ticket) || lane.uid !== uid) return;
      onError();
    },
  );
  return () => {
    lane.guard.cancel(ticket);
  };
}

/**
 * Owns the three inventory async lanes (triage, conclusion, enhance) behind
 * one token/generation guard implementation. Each starter supersedes the
 * previous request in its lane and returns its unsubscribe/cleanup function.
 */
export function createInventoryRequests(
  adapter: InventoryAdapter,
  sink: InventoryRequestSink,
): InventoryRequests {
  const triageLane = createRequestLane();
  const conclusionLane = createRequestLane();
  const enhanceLane = createRequestLane();
  return {
    triage: (request, uid) =>
      runLane(
        triageLane,
        uid,
        () => adapter.triage(request),
        (response) => sink.triage(response),
        () => sink.triage({ available: false, error: "无法读取整理分析" }),
      ),
    conclusion: (request, uid) =>
      runLane(
        conclusionLane,
        uid,
        () => adapter.triage(request),
        (response) => sink.conclusion(response),
        () => sink.conclusion({ available: false, error: "无法读取整理分析" }),
      ),
    enhance: (request, uid) =>
      runLane(
        enhanceLane,
        uid,
        () => adapter.enhance(request),
        (response) => sink.enhance(response),
        () => sink.enhance({ available: false, error: "无法读取强化推荐" }),
      ),
    dispose() {
      triageLane.guard.dispose();
      conclusionLane.guard.dispose();
      enhanceLane.guard.dispose();
    },
  };
}

function pushReceipt(
  notice: InventoryNotice,
  successTitle: string,
  failureTitle: string,
  testID: string,
) {
  pushNotification({
    tone: noticeTone(notice.tone),
    title: notice.tone === "danger" || notice.tone === "warning" ? failureTitle : successTitle,
    message: notice.message,
    source: "inventory",
    testID,
  });
}

export interface InventoryWorkspaceActions {
  openAccount(): void;
  selectTab(next: string): void;
  setItemView(next: string): void;
  toggleHistory(): void;
  setHistoryPage(next: number): void;
  selectHistory(index: number): void;
  setPopoverOpen(open: boolean): void;
  selectItem(index: number): void;
  setOrder(next: string): void;
  setQuery(value: string): void;
  setPage(next: number): void;
  setFilter(key: InventoryFilterKey, value: string): void;
  resetFilters(): void;
  setArtifactView(next: string): void;
  selectTriageFilter(next: string): void;
  setTriagePage(next: number): void;
  updateTriageSettings(patch: Partial<InventoryTriageSettings>): void;
  requestResetTriage(): void;
  cancelTriageReset(): void;
  confirmTriageReset(): void;
  selectEnhanceTarget(next: string): void;
  selectEnhanceSort(next: string): void;
  setEnhancePage(next: number): void;
  removeEnhanceCandidate(artifactId: string): void;
  restoreEnhanceCandidates(): void;
  setCompareBase(id: number): void;
  setCompareTarget(id: number): void;
  openDetail(link: LinkRef): void;
  openImport(): void;
  setImportPath(value: string): void;
  pickFile(): void;
  readImport(): void;
  updateImportTimestamp(value: string): void;
  toggleOmitted(): void;
  previewImport(uid: string): void;
  cancelImport(): void;
  commitImport(): void;
  openExportConfirm(): void;
  cancelExportConfirm(): void;
  confirmExport(): void;
  openSync(): void;
  closeSync(): void;
  runSync(): void;
  cancelSync(): void;
}

export interface InventoryWorkspaceController {
  refs: InventoryWorkspaceRefs;
  actions: InventoryWorkspaceActions;
  tab: () => InventoryTabKey;
  category: () => InventoryCategoryKey;
  itemView: () => InventoryItemViewKey;
  artifactView: () => InventoryArtifactViewKey;
  order: () => string;
  queryText: () => string;
  page: () => number;
  historyIndex: () => number;
  historyPage: () => number;
  historyOpen: () => boolean;
  setPopoverOpen: () => boolean;
  selectedItemIndex: () => number | null;
  compareBaseId: () => number | null;
  compareTargetId: () => number | null;
  triageFilter: () => string;
  triagePage: () => number;
  triageData: () => InventoryArtifactAnalysisResponse | null;
  enhanceTarget: () => string;
  enhanceSort: () => "expectedGain" | "probability";
  enhancePage: () => number;
  enhanceExcluded: () => string[];
  enhanceData: () => InventoryEnhanceResponse | null;
  importOpen: () => boolean;
  importPath: () => string;
  importMessage: () => InventoryNotice | null;
  importPending: () => PendingImportState | null;
  syncOpen: () => boolean;
  syncing: () => boolean;
  syncMessage: () => InventoryNotice | null;
  exporting: () => boolean;
  exportConfirmOpen: () => boolean;
  triageResetOpen: () => boolean;
  rarityFilter: () => string;
  slotFilter: () => string;
  setFilter: () => string;
  weaponTypeFilter: () => string;
  lockedFilter: () => string;
  equippedFilter: () => string;
  data: () => InventoryBrowseResponse | null;
  diff: () => InventoryDiffResponse | null;
  inspectorItem: () => InventoryInspectorItem | null;
  selectedItemValue: () => number;
  emptyPrimaryVisible: () => boolean;
  modalOpen: () => boolean;
  headerImportVariant: () => "secondary" | "primary";
  hasActiveFilters: () => boolean;
}

export function createInventoryWorkspaceController(
  props: InventoryWorkspaceProps,
  adapter: InventoryAdapter = inventoryAdapter,
): InventoryWorkspaceController {
  const query = linkedSignal<QueryState>(() => {
    props.uid();
    return createInitialQueryState();
  });
  const dispatch = (action: QueryAction) => {
    query.update((state) => reduceQueryState(state, action));
  };

  const field = <K extends keyof QueryState>(key: K) =>
    computed(() => query()[key]);

  const tab = field("tab");
  const category = computed<InventoryCategoryKey>(() => categoryOf(tab()));
  const itemView = field("itemView");
  const artifactView = field("artifactView");
  const order = field("order");
  const queryText = field("query");
  const page = field("page");
  const historyIndex = field("historyIndex");
  const historyPage = field("historyPage");
  const expanded = field("expanded");
  const historyOpen = computed(() => expanded().historyOpen);
  const setPopoverOpen = computed(() => expanded().setPopoverOpen);
  const selectedItemIndex = field("selectedItemIndex");
  const compareBaseId = field("compareBaseId");
  const compareTargetId = field("compareTargetId");
  const revision = field("revision");
  const filters = field("filters");
  const rarityFilter = computed(() => filters().rarity);
  const slotFilter = computed(() => filters().slot);
  const setFilterValue = computed(() => filters().set);
  const weaponTypeFilter = computed(() => filters().weaponType);
  const lockedFilter = computed(() => filters().locked);
  const equippedFilter = computed(() => filters().equipped);
  const triage = field("triage");
  const triageFilter = computed(() => triage().filter);
  const triagePage = computed(() => triage().page);
  const triageRevision = computed(() => triage().revision);
  const triageData = computed(() => triage().data);
  const conclusionData = field("conclusionData");
  const enhance = field("enhance");
  const enhanceTarget = computed(() => enhance().target);
  const enhanceSort = computed(() => enhance().sort);
  const enhancePage = computed(() => enhance().page);
  const enhanceExcluded = computed(() => enhance().excluded);
  const enhanceData = computed(() => enhance().data);
  const importFlow = field("importFlow");
  const importOpen = computed(() => importFlow().open);
  const importPath = computed(() => importFlow().path);
  const importMessage = computed(() => importFlow().message);
  const importPending = computed(() => importFlow().pending);
  const sync = field("sync");
  const syncOpen = computed(() => sync().open);
  const syncing = computed(() => sync().syncing);
  const syncMessage = computed(() => sync().message);
  const exporting = field("exporting");
  const exportConfirmOpen = field("exportConfirmOpen");
  const triageResetOpen = field("triageResetOpen");

  const data = computed<InventoryBrowseResponse | null>(() => {
    if (!props.active()) return null;
    props.uid();
    revision();
    const weaponTypeValue = weaponTypeFilter();
    const weaponType =
      weaponTypeValue === "all"
        ? undefined
        : WEAPON_TYPE_FILTERS.find((item) => item.value === weaponTypeValue)?.query ??
          weaponTypeValue;
    return adapter.browse({
      category: category(),
      order: order(),
      query: queryText(),
      page: page(),
      pageSize: PAGE_SIZE,
      selectedIndex: historyIndex(),
      historyPage: historyPage(),
      rarity: rarityFilter() === "all" ? null : Number(rarityFilter()),
      slot: slotFilter(),
      set: setFilterValue(),
      locked: lockedFilter(),
      equipped: equippedFilter(),
      weaponType,
    });
  });

  const diffData = computed<InventoryDiffResponse | null>(() => {
    props.active();
    const uid = props.uid();
    if (uid == null || tab() !== "compare") return null;
    revision();
    return adapter.diff({
      baseId: compareBaseId() ?? undefined,
      targetId: compareTargetId() ?? undefined,
    });
  });

  const refs: InventoryWorkspaceRefs = {
    importToggle: [],
    exportTrigger: [],
    syncToggle: [],
    resetTrigger: [],
  };

  const requests = createInventoryRequests(adapter, {
    triage: (response) => dispatch({ type: "triageResult", response }),
    conclusion: (response) => dispatch({ type: "conclusionResult", response }),
    enhance: (response) => dispatch({ type: "enhanceResult", response }),
  });
  cleanup(() => requests.dispose());

  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view === "all") {
      return;
    }
    const selected = historyIndex();
    const filter = triageFilter();
    const currentPage = triagePage();
    revision();
    triageRevision();
    return requests.triage(
      {
        selectedIndex: selected,
        view: view === "filters" ? "filters" : "triage",
        filter,
        page: currentPage,
      },
      uid,
    );
  });

  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    if (uid == null || tab() !== "artifacts") return;
    const selected = historyIndex();
    revision();
    triageRevision();
    return requests.conclusion(
      {
        selectedIndex: selected,
        view: "triage",
        filter: "all",
        page: 0,
      },
      uid,
    );
  });

  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view !== "enhance") {
      return;
    }
    const selected = historyIndex();
    const target = enhanceTarget();
    const sort = enhanceSort();
    const excluded = enhanceExcluded();
    const currentPage = enhancePage();
    revision();
    return requests.enhance(
      {
        selectedIndex: selected,
        targetId: target,
        sort,
        excludedIds: excluded,
        page: currentPage,
      },
      uid,
    );
  });

  const selectedMainRow = computed<InventoryRow | null>(() => {
    const list = data()?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });

  const selectedTriageRow = computed<InventoryTriageRow | null>(() => {
    const list = triageData()?.triage?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });

  const selectedEnhanceRow = computed<InventoryEnhanceRow | null>(() => {
    const list = enhanceData()?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });

  const conclusionAt = (index: number): InventoryTriageConclusion | null => {
    const mainRows =
      artifactView() === "triage" && triageFilter() === "all" && triagePage() === 0
        ? triageData()?.triage?.rows ?? []
        : conclusionData()?.triage?.rows ?? [];
    const match =
      mainRows.find((row) => row.index === index) ??
      (conclusionData()?.triage?.rows ?? []).find((row) => row.index === index) ??
      (triageData()?.triage?.rows ?? []).find((row) => row.index === index);
    if (!match) return null;
    return {
      label: match.categoryLabel,
      tone: match.categoryTone,
      targetLabel: match.targetLabel,
      scoreText: match.scoreText,
      rules: match.rules,
    };
  };

  // Explicit item selection only. Inspector preview never falls back to list[0].
  const inspectorItem = computed<InventoryInspectorItem | null>(() => {
    if (tab() !== "artifacts" || artifactView() === "all") {
      const row = selectedMainRow();
      if (!row) return null;
      return {
        key: `${row.kind}-${row.key}-${row.index}`,
        kind: row.kind,
        name: row.name,
        subtitle: row.subtitle,
        detail: row.detail,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel ?? null,
        mainStatText: row.mainStatText ?? null,
        artifact: row.artifact,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: row.kind === "artifact" ? conclusionAt(row.index) : null,
      };
    }
    if (artifactView() === "triage") {
      const row = selectedTriageRow();
      if (!row) return null;
      return {
        key: `artifact-${row.key}-${row.index}`,
        kind: "artifact",
        name: row.name,
        subtitle: row.subtitle,
        detail: row.mainStatText ?? null,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel ?? null,
        mainStatText: row.mainStatText ?? null,
        artifact: row.artifact ?? null,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: {
          label: row.categoryLabel,
          tone: row.categoryTone,
          targetLabel: row.targetLabel,
          scoreText: row.scoreText,
          rules: row.rules,
        },
      };
    }
    if (artifactView() === "enhance") {
      const row = selectedEnhanceRow();
      if (!row) return null;
      return {
        key: `artifact-${row.key}-${row.index}`,
        kind: "artifact",
        name: row.name,
        subtitle: row.subtitle,
        detail: row.mainStatText,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel,
        mainStatText: row.mainStatText,
        artifact: row.artifact,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: conclusionAt(row.index),
      };
    }
    const row = selectedMainRow();
    if (!row) return null;
    return {
      key: `artifact-${row.key}-${row.index}`,
      kind: "artifact",
      name: row.name,
      subtitle: row.subtitle,
      detail: row.detail,
      rarity: row.rarity,
      icon: row.icon,
      link: row.link,
      missingText: row.missingText,
      slotLabel: row.slotLabel ?? null,
      mainStatText: row.mainStatText ?? null,
      artifact: row.artifact,
      equipped: row.equipped ?? false,
      ownerName: row.ownerName ?? null,
      ownerIcon: row.ownerIcon ?? null,
      conclusion: conclusionAt(row.index),
    };
  });

  const selectedItemValue = computed(() => {
    if (tab() === "artifacts" && artifactView() === "triage") {
      return selectedTriageRow()?.index ?? -1;
    }
    if (tab() === "artifacts" && artifactView() === "enhance") {
      return selectedEnhanceRow()?.index ?? -1;
    }
    return selectedMainRow()?.index ?? -1;
  });

  const emptyPrimaryVisible = computed(() => {
    if (props.uid() == null) return true;
    const current = data();
    if (!current || current.available === false) return false;
    if (current.hasHistory === false) return true;
    if (tab() === "compare") {
      return diffData()?.available !== false && diffData()?.enough === false;
    }
    if (category() === "artifacts") {
      const view = artifactView();
      if (view === "all") return current.emptyKind != null;
      if (view === "triage") {
        return (
          triageData()?.error == null &&
          triageData()?.triage != null &&
          (triageData()?.triage?.total ?? 0) === 0
        );
      }
      if (view === "enhance") {
        return (
          enhanceData() != null &&
          enhanceData()?.error == null &&
          (enhanceData()?.total ?? 0) === 0
        );
      }
    }
    if (current.emptyKind != null) return true;
    return false;
  });

  const modalOpen = computed(
    () =>
      importOpen() ||
      syncOpen() ||
      exportConfirmOpen() ||
      triageResetOpen(),
  );

  const headerImportVariant = computed(() =>
    emptyPrimaryVisible() || modalOpen() ? "secondary" : "primary",
  );

  const hasActiveFiltersComputed = computed(() => {
    if (queryText().trim() !== "") return true;
    const current = filters();
    for (const key of INVENTORY_FILTER_KEYS) {
      if (current[key] !== "all") return true;
    }
    return false;
  });

  const readFile = (path: string) => {
    dispatch({ type: "importClear" });
    const response = adapter.readImport(path);
    if (!response.ok || !response.metadata) {
      dispatch({ type: "importReadFailed", message: response.message ?? null });
      if (response.message) {
        pushReceipt(
          response.message,
          "背包快照文件已读取",
          "读取背包快照文件失败",
          "notification-inventory-import-read",
        );
      }
      return;
    }
    const metadata = response.metadata;
    dispatch({
      type: "importReady",
      pending: {
        metadata,
        timestamp: metadata.suggestedTime,
        omittedConfirmed: false,
        preview: null,
      },
    });
  };

  const exportSnapshot = () => {
    if (query().exporting) return;
    dispatch({ type: "exportStart" });
    adapter
      .exportSnapshot()
      .then((response) => {
        dispatch({ type: "exportFinish" });
        if (response.message) {
          if (response.status === "cancelled") {
            pushReceipt(
              response.message,
              "已取消导出背包快照",
              "已取消导出背包快照",
              "notification-inventory-export",
            );
          } else {
            pushReceipt(
              response.message,
              "背包快照已导出",
              "导出背包快照失败",
              "notification-inventory-export",
            );
          }
        }
      })
      .catch(() => {
        dispatch({ type: "exportFinish" });
        pushReceipt(
          { tone: "danger", message: "导出背包快照失败" },
          "背包快照已导出",
          "导出背包快照失败",
          "notification-inventory-export",
        );
      });
  };

  const runSync = () => {
    if (query().sync.syncing) return;
    dispatch({ type: "syncStart" });
    adapter
      .syncMaterials()
      .then((response) => {
        if (response.message) {
          pushReceipt(
            response.message,
            "材料同步完成",
            "材料同步失败",
            "notification-inventory-sync",
          );
        }
        dispatch({
          type: "syncFinish",
          ok: response.ok,
          notice: response.message ?? null,
        });
        refs.syncToggle[0]?.focus();
      })
      .catch(() => {
        const notice: InventoryNotice = { tone: "danger", message: "米游社材料同步失败" };
        dispatch({ type: "syncFail", notice });
        refs.syncToggle[0]?.focus();
        pushReceipt(
          notice,
          "材料同步完成",
          "材料同步失败",
          "notification-inventory-sync",
        );
      });
  };

  const cancelSync = () => {
    if (!query().sync.syncing) return;
    const response = adapter.cancelSync();
    dispatch({ type: "syncCancel", notice: response.message ?? null });
    if (response.message) {
      pushReceipt(
        response.message,
        "已取消材料同步",
        "已取消材料同步",
        "notification-inventory-sync",
      );
    }
  };

  const cancelImport = () => {
    const response = adapter.cancelImport();
    if (response.message) {
      pushReceipt(
        response.message,
        "已取消导入背包快照",
        "已取消导入背包快照",
        "notification-inventory-import-cancel",
      );
    }
    dispatch({ type: "importCancelled" });
    refs.importToggle[0]?.focus();
  };

  const commitImport = () => {
    const current = query().importFlow.pending;
    const preview = current?.preview;
    if (!current || !preview || preview.previewToken == null) return;
    adapter
      .commitImport({
        token: current.metadata.token,
        previewToken: preview.previewToken,
      })
      .then((response) => {
        if (!response.ok) {
          dispatch({
            type: "importCommitFailed",
            message: response.message ?? null,
          });
          if (response.message) {
            pushReceipt(
              response.message,
              "背包快照已导入",
              "导入背包快照失败",
              "notification-inventory-import",
            );
          }
          return;
        }
        if (response.message) {
          pushReceipt(
            response.message,
            "背包快照已导入",
            "导入背包快照失败",
            "notification-inventory-import",
          );
        }
        dispatch({ type: "importCommitted" });
        refs.importToggle[0]?.focus();
      })
      .catch(() => {
        const notice: InventoryNotice = { tone: "danger", message: "导入背包快照失败" };
        dispatch({ type: "importCommitFailed", message: notice });
        pushReceipt(
          notice,
          "背包快照已导入",
          "导入背包快照失败",
          "notification-inventory-import",
        );
      });
  };

  const actions: InventoryWorkspaceActions = {
    openAccount: () => props.onOpenAccount(),
    selectTab: (next) => dispatch({ type: "tab", tab: next as InventoryTabKey }),
    setItemView: (next) =>
      dispatch({ type: "itemView", view: next === "table" ? "table" : "grid" }),
    toggleHistory: () =>
      dispatch({ type: "historyOpen", open: !query().expanded.historyOpen }),
    setHistoryPage: (next) => dispatch({ type: "historyPage", page: next }),
    selectHistory: (index) => dispatch({ type: "selectHistory", index }),
    setPopoverOpen: (open) => dispatch({ type: "setPopoverOpen", open }),
    selectItem: (index) => dispatch({ type: "selectItem", index }),
    setOrder: (next) => dispatch({ type: "order", order: next }),
    setQuery: (value) => dispatch({ type: "query", query: value }),
    setPage: (next) => dispatch({ type: "page", page: next }),
    setFilter: (key, value) => dispatch({ type: "filter", key, value }),
    resetFilters: () => dispatch({ type: "resetFilters" }),
    setArtifactView: (next) =>
      dispatch({ type: "artifactView", view: next as InventoryArtifactViewKey }),
    selectTriageFilter: (next) => dispatch({ type: "triageFilter", filter: next }),
    setTriagePage: (next) => dispatch({ type: "triagePage", page: next }),
    updateTriageSettings: (patch) => {
      const response = adapter.saveTriageSettings(patch);
      if (!response.ok) {
        if (response.message) {
          pushReceipt(
            response.message,
            "整理设置已保存",
            "整理设置保存失败",
            "notification-inventory-triage-settings",
          );
        }
        return;
      }
      dispatch({ type: "triageSettingsReset", reset: false });
    },
    requestResetTriage: () => dispatch({ type: "triageResetOpen", open: true }),
    cancelTriageReset: () => {
      dispatch({ type: "triageResetOpen", open: false });
      refs.resetTrigger[0]?.focus();
    },
    confirmTriageReset: () => {
      dispatch({ type: "triageResetOpen", open: false });
      const response = adapter.resetTriageSettings();
      if (!response.ok) {
        if (response.message) {
          pushReceipt(
            response.message,
            "整理设置已恢复默认",
            "恢复默认整理设置失败",
            "notification-inventory-triage-reset",
          );
        }
        return;
      }
      dispatch({ type: "triageSettingsReset", reset: true });
    },
    selectEnhanceTarget: (next) =>
      dispatch({ type: "enhanceTarget", target: next }),
    selectEnhanceSort: (next) =>
      dispatch({
        type: "enhanceSort",
        sort: next === "probability" ? "probability" : "expectedGain",
      }),
    setEnhancePage: (next) => dispatch({ type: "enhancePage", page: next }),
    removeEnhanceCandidate: (artifactId) =>
      dispatch({ type: "enhanceRemove", artifactId }),
    restoreEnhanceCandidates: () => dispatch({ type: "enhanceRestore" }),
    setCompareBase: (id) => dispatch({ type: "compareBase", id }),
    setCompareTarget: (id) => dispatch({ type: "compareTarget", id }),
    openDetail: (link) => {
      openEncyclopediaDetail(
        { category: link.category, slug: link.slug },
        { origin: "inventory", trailName: link.trailName ?? link.name },
      );
    },
    openImport: () => dispatch({ type: "importOpen" }),
    setImportPath: (value) => dispatch({ type: "importPath", path: value }),
    pickFile: () => {
      adapter
        .pickFile("inventory")
        .then((response) => {
          if (response.error) {
            dispatch({
              type: "importMessage",
              message: { tone: "danger", message: response.error },
            });
            return;
          }
          if (!response.path) return;
          dispatch({ type: "importPath", path: response.path });
          readFile(response.path);
        })
        .catch(() => {});
    },
    readImport: () => readFile(query().importFlow.path),
    updateImportTimestamp: (value) =>
      dispatch({ type: "importTimestamp", value }),
    toggleOmitted: () => dispatch({ type: "importToggleOmitted" }),
    previewImport: (uid) => {
      const current = query().importFlow.pending;
      if (!current) return;
      const response = adapter.previewImport({
        token: current.metadata.token,
        uid,
        timestamp: current.timestamp,
        omittedConfirmed: current.omittedConfirmed,
      });
      if (!response.ok) {
        dispatch({
          type: "importPreview",
          preview: null,
          message: response.message ?? null,
        });
        return;
      }
      dispatch({ type: "importPreview", preview: response, message: null });
    },
    cancelImport,
    commitImport,
    openExportConfirm: () => dispatch({ type: "exportConfirmOpen", open: true }),
    cancelExportConfirm: () => {
      dispatch({ type: "exportConfirmOpen", open: false });
      refs.exportTrigger[0]?.focus();
    },
    confirmExport: () => {
      dispatch({ type: "exportConfirmOpen", open: false });
      refs.exportTrigger[0]?.focus();
      exportSnapshot();
    },
    openSync: () => dispatch({ type: "syncOpen" }),
    closeSync: () => {
      if (query().sync.syncing) cancelSync();
      dispatch({ type: "syncClose" });
      refs.syncToggle[0]?.focus();
    },
    runSync,
    cancelSync,
  };

  return {
    refs,
    actions,
    tab,
    category,
    itemView,
    artifactView,
    order,
    queryText,
    page,
    historyIndex,
    historyPage,
    historyOpen,
    setPopoverOpen,
    selectedItemIndex,
    compareBaseId,
    compareTargetId,
    triageFilter,
    triagePage,
    triageData,
    enhanceTarget,
    enhanceSort,
    enhancePage,
    enhanceExcluded,
    enhanceData,
    importOpen,
    importPath,
    importMessage,
    importPending,
    syncOpen,
    syncing,
    syncMessage,
    exporting,
    exportConfirmOpen,
    triageResetOpen,
    rarityFilter,
    slotFilter,
    setFilter: setFilterValue,
    weaponTypeFilter,
    lockedFilter,
    equippedFilter,
    data,
    diff: diffData,
    inspectorItem,
    selectedItemValue,
    emptyPrimaryVisible,
    modalOpen,
    headerImportVariant,
    hasActiveFilters: hasActiveFiltersComputed,
  };
}
