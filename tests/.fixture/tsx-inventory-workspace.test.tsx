// Inventory workspace QueryState invariants and delayed memory-stub async race
// contracts: out-of-order replies, UID switches, tab switches/unsubscribe and
// disposal all converge on one token/generation request guard.
import { expect, test } from "nsh/test";
import {
  INVENTORY_FILTER_KEYS,
  assertQueryStateInvariants,
  createInitialQueryState,
  reduceQueryState,
  queryStateInvariantViolations,
  type QueryAction,
  type QueryState,
} from "../../ui/inventory/query-state";
import type { InventoryAdapter, InventoryRequestSink } from "../../ui/inventory/workspace";
import { createInventoryRequests } from "../../ui/inventory/workspace";
import type {
  InventoryArtifactAnalysisResponse,
  InventoryBrowseResponse,
  InventoryDiffResponse,
  InventoryEnhanceResponse,
  InventoryExportResponse,
  InventoryImportCommitResponse,
  InventoryImportPreviewResponse,
  InventoryImportReadResponse,
  InventoryPickResponse,
  InventoryTriageSettingsResponse,
} from "../../ui/inventory/types";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function currentState(actions: QueryAction[]): QueryState {
  let state = createInitialQueryState();
  for (const action of actions) {
    state = reduceQueryState(state, action);
    assertQueryStateInvariants(state);
  }
  return state;
}

test("query state starts unselected and centralizes invalidation for every criteria mutation", () => {
  const initial = createInitialQueryState();
  assertQueryStateInvariants(initial);
  expect(initial.selectedItemIndex).toBe(null);
  expect(initial.page).toBe(0);
  expect(initial.tab).toBe("weapons");
  expect(initial.filters.rarity).toBe("all");
  expect(initial.expanded.setPopoverOpen).toBe(false);

  const base = currentState([
    { type: "tab", tab: "artifacts" },
    { type: "page", page: 3 },
    { type: "setPopoverOpen", open: true },
    { type: "historyOpen", open: true },
    { type: "selectItem", index: 7 },
  ]);
  expect(base.selectedItemIndex).toBe(7);

  const criteriaActions: QueryAction[] = [
    { type: "query", query: "花" },
    { type: "order", order: "name" },
    { type: "tab", tab: "weapons" },
    { type: "resetFilters" },
    ...INVENTORY_FILTER_KEYS.map(
      (key): QueryAction => ({ type: "filter", key, value: "changed" }),
    ),
  ];
  for (const action of criteriaActions) {
    const next = reduceQueryState(base, action);
    expect(next.selectedItemIndex).toBe(null);
    expect(next.page).toBe(0);
    expect(next.expanded.setPopoverOpen).toBe(false);
    expect(next.expanded.historyOpen).toBe(true);
    assertQueryStateInvariants(next);
  }

  // Adding a filter key to InventoryFilters inherits the same reset helper:
  // every declared key clears selection/page/popover through one reducer path.
  for (const key of INVENTORY_FILTER_KEYS) {
    const next = reduceQueryState(base, { type: "filter", key, value: "v" });
    expect(next.filters[key]).toBe("v");
    expect(next.selectedItemIndex).toBe(null);
    expect(next.page).toBe(0);
    expect(next.expanded.setPopoverOpen).toBe(false);
  }
});

test("query state keeps explicit selection until navigation, paging or snapshot refresh invalidates it", () => {
  const base = currentState([
    { type: "tab", tab: "weapons" },
    { type: "page", page: 1 },
    { type: "selectItem", index: 12 },
  ]);
  expect(base.selectedItemIndex).toBe(12);

  // View mode and history pager are presentation-only; selection stays stable.
  const table = reduceQueryState(base, { type: "itemView", view: "table" });
  expect(table.selectedItemIndex).toBe(12);
  const historyPager = reduceQueryState(table, { type: "historyPage", page: 2 });
  expect(historyPager.selectedItemIndex).toBe(12);
  const popover = reduceQueryState(historyPager, { type: "setPopoverOpen", open: true });
  expect(popover.selectedItemIndex).toBe(12);

  // Paging, snapshot selection, triage/enhance controls and refresh clear it.
  const invalidating: QueryAction[] = [
    { type: "page", page: 2 },
    { type: "selectHistory", index: 1 },
    { type: "triageFilter", filter: "protected" },
    { type: "triagePage", page: 1 },
    { type: "enhanceTarget", target: "t" },
    { type: "enhanceSort", sort: "probability" },
    { type: "enhancePage", page: 1 },
    { type: "enhanceRemove", artifactId: "a" },
    { type: "enhanceRestore" },
    { type: "artifactView", view: "triage" },
    { type: "refresh" },
    { type: "triageSettingsReset", reset: false },
  ];
  for (const action of invalidating) {
    const next = reduceQueryState(base, action);
    expect(next.selectedItemIndex).toBe(null);
    assertQueryStateInvariants(next);
  }

  const refreshed = reduceQueryState(
    {
      ...base,
      compareBaseId: 1,
      compareTargetId: 2,
    },
    { type: "refresh" },
  );
  expect(refreshed.revision).toBe(1);
  expect(refreshed.compareBaseId).toBe(null);
  expect(refreshed.compareTargetId).toBe(null);
  expect(refreshed.selectedItemIndex).toBe(null);

  // Async responses only land their data lane and never disturb selection.
  const loaded = reduceQueryState(base, {
    type: "triageResult",
    response: { available: true },
  });
  expect(loaded.selectedItemIndex).toBe(12);
  expect(loaded.triage.data?.available).toBe(true);
  const enhanceLoaded = reduceQueryState(loaded, {
    type: "enhanceResult",
    response: { available: true },
  });
  expect(enhanceLoaded.selectedItemIndex).toBe(12);
});

test("query state enforces tab-scoped filter/order resets and invariant violations", () => {
  const artifactsLevel = currentState([
    { type: "tab", tab: "artifacts" },
    { type: "filter", key: "weaponType", value: "sword" },
    { type: "filter", key: "slot", value: "flower" },
    { type: "order", order: "level" },
    { type: "selectItem", index: 3 },
  ]);
  const materials = reduceQueryState(artifactsLevel, {
    type: "tab",
    tab: "materials",
  });
  expect(materials.order).toBe("rarity");
  expect(materials.filters.slot).toBe("all");
  expect(materials.filters.weaponType).toBe("all");
  expect(materials.selectedItemIndex).toBe(null);

  const weaponsQuantity = currentState([
    { type: "tab", tab: "weapons" },
    { type: "order", order: "quantity" },
  ]);
  expect(
    reduceQueryState(weaponsQuantity, { type: "tab", tab: "compare" }).order,
  ).toBe("rarity");
  const materialsLevel = currentState([
    { type: "tab", tab: "materials" },
    { type: "order", order: "level" },
  ]);
  const materialsAgain = reduceQueryState(materialsLevel, {
    type: "tab",
    tab: "materials",
  });
  expect(materialsAgain.order).toBe("rarity");

  const snapshot = reduceQueryState(
    currentState([
      { type: "tab", tab: "artifacts" },
      { type: "triageResult", response: { available: true } },
      { type: "conclusionResult", response: { available: true } },
      { type: "triageResetOpen", open: true },
    ]),
    { type: "triageSettingsReset", reset: true },
  );
  expect(snapshot.triage.revision).toBe(1);
  expect(snapshot.triage.data).toBe(null);
  expect(snapshot.conclusionData).toBe(null);
  expect(snapshot.triageResetOpen).toBe(false);

  const broken: QueryState = {
    ...createInitialQueryState(),
    page: -1,
    selectedItemIndex: -2,
  };
  expect(queryStateInvariantViolations(broken).length).toBeGreaterThan(0);
});

function createStubAdapter() {
  const calls: {
    triage: InventoryArtifactAnalysisResponse[];
    conclusion: InventoryArtifactAnalysisResponse[];
    enhance: InventoryEnhanceResponse[];
  } = { triage: [], conclusion: [], enhance: [] };
  const triageQueue: ReturnType<typeof deferred<InventoryArtifactAnalysisResponse>>[] = [];
  const enhanceQueue: ReturnType<typeof deferred<InventoryEnhanceResponse>>[] = [];

  const notUsed = () => {
    throw new Error("not used in request guard tests");
  };
  const adapter: InventoryAdapter = {
    browse: (): InventoryBrowseResponse => notUsed(),
    diff: (): InventoryDiffResponse => notUsed(),
    triage: () => {
      const next = deferred<InventoryArtifactAnalysisResponse>();
      triageQueue.push(next);
      return next.promise;
    },
    enhance: () => {
      const next = deferred<InventoryEnhanceResponse>();
      enhanceQueue.push(next);
      return next.promise;
    },
    saveTriageSettings: (): InventoryTriageSettingsResponse => notUsed(),
    resetTriageSettings: (): InventoryTriageSettingsResponse => notUsed(),
    exportSnapshot: (): Promise<InventoryExportResponse> => notUsed(),
    pickFile: (): Promise<InventoryPickResponse> => notUsed(),
    readImport: (): InventoryImportReadResponse => notUsed(),
    previewImport: (): InventoryImportPreviewResponse => notUsed(),
    commitImport: (): Promise<InventoryImportCommitResponse> => notUsed(),
    cancelImport: () => notUsed(),
    syncMaterials: (): Promise<InventoryImportCommitResponse> => notUsed(),
    cancelSync: () => notUsed(),
  };
  const sink: InventoryRequestSink = {
    triage: (response) => calls.triage.push(response),
    conclusion: (response) => calls.conclusion.push(response),
    enhance: (response) => calls.enhance.push(response),
  };
  return { adapter, sink, calls, triageQueue, enhanceQueue };
}

test("request guard drops out-of-order replies across triage, conclusion and enhance lanes", async () => {
  const { adapter, sink, calls, triageQueue, enhanceQueue } = createStubAdapter();
  const requests = createInventoryRequests(adapter, sink);
  const request = { selectedIndex: 0, view: "triage" as const, filter: "all", page: 0 };

  requests.triage(request, "1001");
  requests.triage({ ...request, page: 1 }, "1001");
  requests.conclusion(request, "1001");
  requests.conclusion({ ...request, selectedIndex: 1 }, "1001");
  requests.enhance(
    { selectedIndex: 0, targetId: "all", sort: "expectedGain", excludedIds: [], page: 0 },
    "1001",
  );
  requests.enhance(
    { selectedIndex: 0, targetId: "all", sort: "probability", excludedIds: [], page: 1 },
    "1001",
  );

  // Newest requests resolve first; older replies arrive later and are ignored.
  triageQueue[1].resolve({ available: true, uid: "1001", selectedIndex: 1 });
  triageQueue[0].resolve({ available: true, uid: "1001", selectedIndex: 0 });
  enhanceQueue[1].resolve({ available: true, uid: "1001", targetId: "all" });
  enhanceQueue[0].resolve({ available: true, uid: "1001", targetId: "old" });
  // Conclusion uses the same triage adapter queue; resolve those lanes too.
  triageQueue[3].resolve({ available: true, uid: "1001", selectedIndex: 1 });
  triageQueue[2].resolve({ available: true, uid: "1001", selectedIndex: 0 });
  await Promise.resolve();
  await Promise.resolve();

  expect(calls.triage).toHaveLength(1);
  expect(calls.triage[0].selectedIndex).toBe(1);
  expect(calls.conclusion).toHaveLength(1);
  expect(calls.conclusion[0].selectedIndex).toBe(1);
  expect(calls.enhance).toHaveLength(1);
  expect(calls.enhance[0].targetId).toBe("all");
});

test("request guard ignores replies after UID switch, tab switch and unsubscribe", async () => {
  const { adapter, sink, calls, triageQueue, enhanceQueue } = createStubAdapter();
  const requests = createInventoryRequests(adapter, sink);
  const request = { selectedIndex: 0, view: "triage" as const, filter: "all", page: 0 };

  // UID switch: effect cleanup cancels the old lane, new UID request wins.
  const cancelOldUid = requests.triage(request, "1001");
  const oldUidDeferred = triageQueue[0];
  cancelOldUid();
  requests.triage(request, "1002");
  const newUidDeferred = triageQueue[1];
  newUidDeferred.resolve({ available: true, uid: "1002", selectedIndex: 0 });
  oldUidDeferred.resolve({ available: true, uid: "1001", selectedIndex: 0 });
  await Promise.resolve();
  await Promise.resolve();
  expect(calls.triage).toEqual([{ available: true, uid: "1002", selectedIndex: 0 }]);

  // Mismatched response UID is dropped even when the ticket is current.
  requests.conclusion(request, "1003");
  triageQueue[2].resolve({ available: true, uid: "9999" });
  await Promise.resolve();
  expect(calls.conclusion).toHaveLength(0);

  // Tab switch/unsubscribe: cancelling both lanes drops late triage + enhance.
  const cancelTriage = requests.triage(request, "1004");
  const cancelEnhance = requests.enhance(
    { selectedIndex: 0, targetId: "all", sort: "expectedGain", excludedIds: [], page: 0 },
    "1004",
  );
  const lateTriage = triageQueue[3];
  const lateEnhance = enhanceQueue[0];
  cancelTriage();
  cancelEnhance();
  lateTriage.resolve({ available: true, uid: "1004" });
  lateEnhance.resolve({ available: true, uid: "1004" });
  await Promise.resolve();
  await Promise.resolve();
  expect(calls.triage).toHaveLength(1);
  expect(calls.enhance).toHaveLength(0);

  // Explicit disposal invalidates every lane, including a pending request.
  requests.triage(request, "1005");
  const pending = triageQueue[4];
  requests.dispose();
  pending.resolve({ available: true, uid: "1005" });
  await Promise.resolve();
  await Promise.resolve();
  expect(calls.triage).toHaveLength(1);
});
