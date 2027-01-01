// Real Windows wide-desktop contract for the achievements Plan A v2 redesign:
// three-part catalogue workbench, official iconography, structured commission
// filter and always-confirmed UIAF imports with a keyboard-safe safety dialog.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";
import { shouldResolveAchievementIcon } from "../ui/achievements/iconPolicy";
import { expectPageHeaderActionRow } from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

async function createUidSpace(app: TestApp, uid: string) {
  await app.press("id:nav-account");
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
    }
  } else if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
  }
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

async function openImportFileDialog(app: TestApp) {
  if (app.shows("id:achievement-import-file-dialog")) return;
  if (app.shows("id:achievement-uiaf-import")) {
    await app.press("id:achievement-uiaf-import");
  } else {
    await app.press("id:achievements-no-records-cta");
  }
  await app.waitFor("id:achievement-import-file-dialog");
}

async function startImport(app: TestApp, path: string) {
  await openImportFileDialog(app);
  await app.clear("uiaf-file");
  await app.type("uiaf-file", path);
  await app.press("id:achievement-uiaf-read");
  await app.waitFor("id:uiaf-import-dialog");
}

function checked(app: TestApp, id: number): boolean {
  return app.accessibility(`id:achievement-row-toggle-${id}`)?.checked === "true";
}

function requireLayout(app: TestApp, testID: string) {
  const layout = app.layout(testID);
  if (!layout) throw new Error(`missing layout: ${testID}`);
  return layout;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

function expectInsideMain(app: TestApp, testID: string) {
  const main = requireLayout(app, "id:achievement-main");
  const rect = requireLayout(app, testID);
  expect(rect.x).toBeGreaterThanOrEqual(main.x - 0.5);
  expect(rect.x + rect.width).toBeLessThanOrEqual(main.x + main.width + 0.5);
  expect(rect.y).toBeGreaterThanOrEqual(main.y - 0.5);
  expect(rect.y + rect.height).toBeLessThanOrEqual(main.y + main.height + 0.5);
  return rect;
}

test("keeps the achievements Plan A v2 redesign contracts in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450305");
  await app.press("id:nav-achievements");
  await app.waitFor("id:achievements-no-records-empty");
  expect(app.shows("id:uiaf-file")).toBe(false);
  expect(app.texts()).toContain("暂无成就进度");
  expect(app.shows("id:achievements-no-records-cta >> text:导入 UIAF")).toBe(true);
  expect(app.shows("id:achievements-no-records-capture")).toBe(true);

  // Path selection is a modal, never a persistent page path bar.
  await app.press("id:achievements-no-records-cta");
  await app.waitFor("id:achievement-import-file-dialog");
  expect(app.shows("id:uiaf-file-label >> text:UIAF 文件路径")).toBe(true);
  await app.press("id:achievement-import-file-cancel");
  await app.waitFor("id:achievement-import-file-dialog", { state: "gone" });
  expect(app.shows("id:uiaf-file")).toBe(false);

  // Every UIAF import opens the safety dialog with diff counts and backup notice.
  await startImport(app, "tests/data/uiaf-v1.1-declared-123450305.json");
  expect(app.shows("id:uiaf-import-dialog")).toBe(true);
  expect(app.texts()).toContain("导入前会自动备份 UID 123450305 的当前成就进度。");
  expect(app.shows("id:uiaf-import-added >> text:2")).toBe(true);
  expect(app.shows("id:uiaf-import-updated >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-conflicts >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-unchanged >> text:0")).toBe(true);

  // Default focus is Cancel: Enter cancels without writing or creating a receipt.
  await app.keyboard.press("enter");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("导入前备份：");

  // Escape also cancels; Tab moves to 备份并导入 and imports.
  await startImport(app, "tests/data/uiaf-v1.1-declared-123450305.json");
  await app.keyboard.press("escape");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  await startImport(app, "tests/data/uiaf-v1.1-declared-123450305.json");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.waitUntil(() => app.shows("id:achievement-workbench"));

  // Header actions are deduplicated into the PageHeader: one solid primary import.
  expect(app.shows("id:achievement-uiaf-import")).toBe(true);
  expect(app.shows("id:achievement-uiaf-export")).toBe(true);
  expect(app.shows("id:achievement-uiaf-spec")).toBe(true);
  expectPageHeaderActionRow(app, [
    "achievement-uiaf-import",
    "achievement-uiaf-export",
    "achievement-uiaf-spec",
  ]);
  expect(app.shows("id:uiaf-file")).toBe(false);
  expect(
    app.viewStyle("id:achievement-uiaf-import")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg.toLowerCase()}ff`);
  expect(
    app.viewStyle("id:achievement-uiaf-export")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.subtleBadgeBg.toLowerCase()}ff`);
  expect(app.shows("id:achievement-import-message")).toBe(false);
  expect(app.shows("id:achievement-operation-message")).toBe(false);
  expect(app.shows("id:achievement-progress-message")).toBe(false);
  expect(app.shows("id:achievement-page-alert")).toBe(false);
  expect(app.texts()).not.toContain("数据空间");
  expect(app.texts()).not.toContain("进度未记录");

  // Three-part workbench geometry: 296px directory, 88px-class KPI strip, bounded search.
  expect(shouldResolveAchievementIcon("group", 0)).toBe(true);
  expect(shouldResolveAchievementIcon("group", 1)).toBe(true);
  expect(shouldResolveAchievementIcon("group", -1)).toBe(false);
  expect(shouldResolveAchievementIcon("item", 0)).toBe(false);
  expect(shouldResolveAchievementIcon("item", 201)).toBe(true);
  expect(app.shows("id:achievement-collection-0")).toBe(true);
  expect(app.shows("id:achievement-collection-0-icon")).toBe(true);
  expect(app.shows("id:achievement-collection-0 >> text:天地万象")).toBe(true);
  const sidebar = app.layout("id:achievement-collection-sidebar");
  const kpi = app.layout("id:achievement-kpi-strip");
  const toolbar = app.layout("id:achievement-toolbar");
  const collectionScroll = app.layout("id:achievement-collection-scroll");
  const search = app.layout("id:achievement-search");
  if (!sidebar || !kpi || !toolbar || !collectionScroll || !search) {
    throw new Error("achievements workbench geometry missing");
  }
  expect(sidebar.width).toBe(296);
  expect(kpi.height).toBeGreaterThanOrEqual(80);
  expect(kpi.height).toBeLessThanOrEqual(112);
  expect(toolbar.x + toolbar.width).toBeLessThanOrEqual(
    app.layout("id:launcher-page-shell")!.x +
      app.layout("id:launcher-page-shell")!.width +
      0.5,
  );
  expect(collectionScroll.height).toBeGreaterThan(240);
  expect(search.width).toBeLessThanOrEqual(300.5);

  // AC-06 single-row toolbar-card contract: card surface/border/radius/padding,
  // left/right groups, no wrapped chip row and inline label/control alignment.
  const toolbarStyle = app.viewStyle("id:achievement-toolbar");
  expect(toolbarStyle?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.card.toLowerCase()}ff`,
  );
  expect(
    toolbarStyle?.borderColors?.every(
      (color) => color.toLowerCase() === `${LIGHT.border.toLowerCase()}ff`,
    ),
  ).toBe(true);
  expect(toolbarStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const toolbarLeft = requireLayout(app, "id:achievement-toolbar-left");
  const toolbarRight = requireLayout(app, "id:achievement-toolbar-right");
  expect(Math.abs(toolbarLeft.x - toolbar.x - 15)).toBeLessThanOrEqual(2);
  expect(
    Math.abs(toolbar.x + toolbar.width - (toolbarRight.x + toolbarRight.width) - 15),
  ).toBeLessThanOrEqual(2);
  expect(Math.abs(toolbarLeft.y - toolbar.y - 11)).toBeLessThanOrEqual(2);
  expect(toolbarRight.x).toBeGreaterThan(toolbarLeft.x + toolbarLeft.width);

  const statusFilter = requireLayout(app, "id:achievement-status-filter");
  const hideChip = requireLayout(app, "id:achievement-hide-filter");
  const commissionChip = requireLayout(app, "id:achievement-commission-filter");
  const versionSelect = requireLayout(app, "id:achievement-version-select");
  const sortSelect = requireLayout(app, "id:achievement-sort-select");
  const searchShell = requireLayout(app, "id:achievement-search-shell");
  expect(hideChip.height).toBe(28);
  expect(commissionChip.height).toBe(28);
  expect(versionSelect.height).toBe(32);
  expect(sortSelect.height).toBe(32);
  expect(searchShell.height).toBe(32);
  expect(versionSelect.width).toBe(128);
  expect(sortSelect.width).toBe(148);
  expect(Math.abs(searchShell.width - 210)).toBeLessThanOrEqual(1.5);
  const toolbarRow = [
    statusFilter,
    hideChip,
    commissionChip,
    versionSelect,
    sortSelect,
    searchShell,
  ];
  for (const control of toolbarRow) {
    expect(Math.abs(centerY(control) - centerY(statusFilter))).toBeLessThanOrEqual(2);
  }
  expect(Math.abs(hideChip.y - commissionChip.y)).toBeLessThanOrEqual(1);
  expect(app.shows("id:achievement-hide-filter-icon")).toBe(true);
  expect(app.shows("id:achievement-commission-filter-icon")).toBe(true);
  expect(
    Math.abs(requireLayout(app, "id:achievement-hide-filter-icon").width - 14),
  ).toBeLessThanOrEqual(1);
  expect(
    Math.abs(requireLayout(app, "id:achievement-commission-filter-icon").height - 14),
  ).toBeLessThanOrEqual(1);
  expect(app.spanStyle("id:achievement-hide-filter >> text:仅隐藏").fontSize).toBe(12);
  expect(app.spanStyle("id:achievement-hide-filter >> text:仅隐藏").fontWeight).toBe(500);

  const versionLabel = requireLayout(app, "id:achievement-version-label");
  const sortLabel = requireLayout(app, "id:achievement-sort-label");
  const searchLabel = requireLayout(app, "id:achievement-search-label");
  for (const [label, control] of [
    [versionLabel, versionSelect],
    [sortLabel, sortSelect],
    [searchLabel, searchShell],
  ] as const) {
    expect(Math.abs(centerY(label) - centerY(control))).toBeLessThanOrEqual(1);
    expect(Math.abs(control.x - (label.x + label.width) - 6)).toBeLessThanOrEqual(1);
  }
  expect(app.shows("id:achievement-version-label >> text:版本")).toBe(true);
  expect(app.shows("id:achievement-sort-label >> text:排序")).toBe(true);
  expect(app.shows("id:achievement-search-label >> text:搜索")).toBe(true);
  expect(app.shows("id:achievement-sort-select >> text:默认目录序")).toBe(true);
  expect(app.shows("id:achievement-version-select >> text:全部版本 (53)")).toBe(true);
  expect(app.shows("text:名称、描述或编号")).toBe(true);

  expect(app.shows("id:achievement-collection-0")).toBe(true);
  expect(app.shows("id:achievement-collection-74")).toBe(true);
  expect(app.shows("id:achievement-collection-all")).toBe(true);
  expect(app.shows("id:achievement-collection-kind-all >> text:全部 75")).toBe(true);
  expect(app.shows("id:achievement-collection-kind-incomplete >> text:未满 75")).toBe(true);
  expect(app.shows("id:achievement-collection-kind-region >> text:地区 34")).toBe(true);
  expect(app.shows("id:achievement-collection-kind-challenge >> text:挑战 21")).toBe(true);
  expect(app.shows("id:achievement-collection-switch")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:0/1046")).toBe(true);
  expect(app.shows("id:achievement-kpi-earned-value-icon")).toBe(true);

  // Structured commission-only filter: 81 commission achievements, stackable and one-click reset.
  await app.press("id:achievement-commission-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 81 项")).toBe(true);
  expect(app.accessibility("id:achievement-filtered-remaining")?.name).toBe("原石 405");
  expect(app.shows("id:achievement-reset-filters")).toBe(true);
  expect(app.viewStyle("id:achievement-commission-filter")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.navActiveBg.toLowerCase()}ff`,
  );
  expect(
    app.spanStyle("id:achievement-commission-filter >> text:仅委托任务").color.toLowerCase(),
  ).toBe(`${LIGHT.navActiveInk.toLowerCase()}ff`);
  const reset = requireLayout(app, "id:achievement-reset-filters");
  expect(reset.height).toBe(28);
  expect(isTransparentColor(app.viewStyle("id:achievement-reset-filters")?.backgroundColor)).toBe(
    true,
  );
  expect(isTransparentColor(app.viewStyle("id:achievement-reset-filters")?.borderColors?.[0])).toBe(
    true,
  );
  expect(app.spanStyle("id:achievement-reset-filters >> text:重置").fontSize).toBe(12);
  expect(app.spanStyle("id:achievement-reset-filters >> text:重置").fontWeight).toBe(500);
  expect(Math.abs(centerY(requireLayout(app, "id:achievement-search-shell")) - centerY(requireLayout(app, "id:achievement-reset-filters")))).toBeLessThanOrEqual(2);
  await app.press("id:achievement-hide-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 69 项")).toBe(true);
  await app.press("id:achievement-hide-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 81 项")).toBe(true);
  await app.type("achievement-search", "委托");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.shows("id:achievement-row-commission-84503 >> text:委托任务")).toBe(true);
  await app.press("id:achievement-row-84503");
  await app.waitFor("id:achievement-detail-drawer");
  const drawer = app.layout("id:achievement-detail-drawer");
  expect(drawer?.width).toBe(368);
  expect(app.shows("id:achievement-detail-commission >> text:委托任务")).toBe(true);
  expect(app.shows("id:achievement-detail-drawer >> text:v1.0")).toBe(true);
  expect(app.shows("id:achievement-detail-done")).toBe(false);
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });
  expect(app.shows("id:achievement-detail-backdrop")).toBe(false);
  await app.clear("achievement-search");
  await app.type("achievement-search", "84054");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.shows("id:achievement-row-84054")).toBe(true);
  await app.clear("achievement-search");
  await app.type("achievement-search", "84501");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.shows("id:achievement-row-84501")).toBe(true);
  await app.clear("achievement-search");
  await app.type("achievement-search", "80126");
  expect(app.shows("id:achievement-list-summary >> text:显示 0 项")).toBe(true);
  expect(app.shows("id:achievement-empty-results")).toBe(true);
  await app.press("id:achievement-reset-filters");
  await app.waitUntil(() => app.shows("id:achievement-reset-filters") === false);
  expect(app.accessibility("id:achievement-commission-filter")?.selected).toBe(false);
  expect(app.shows("id:achievement-list-summary >> text:显示 1923 项")).toBe(true);

  // Directory selection, reward namecard summary, completed neutral row and row rewards.
  await app.type("achievement-collection-search", "尘世巡游·第一辑");
  await app.waitFor("id:achievement-collection-1");
  await app.press("id:achievement-collection-1");
  await app.clear("achievement-collection-search");
  expect(app.shows("id:achievement-collection-1 >> text:尘世巡游·第一辑")).toBe(true);
  expect(app.shows("id:achievement-collection-reward-icon")).toBe(true);
  expect(app.shows("id:achievement-collection-reward >> text:成就·游遍")).toBe(true);
  expect(app.shows("id:achievement-collection-reward-name")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:共 6 项 · 16%")).toBe(true);
  expect(app.shows("id:achievement-list-summary >> text:显示 6 项")).toBe(true);
  expect(app.shows("id:achievement-row-80001 >> text:v1.0")).toBe(true);
  expect(
    app.viewStyle("id:achievement-row-surface-80001")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.subtleCellBg.toLowerCase()}ff`);
  expect(
    app.viewStyle("id:achievement-row-surface-80002")?.backgroundColor?.toLowerCase(),
  ).not.toBe(`${LIGHT.subtleCellBg.toLowerCase()}ff`);
  expect(app.shows("id:achievement-row-reward-icon-80001")).toBe(true);
  expect(app.shows("id:achievement-row-reward-80001 >> text:5")).toBe(true);
  expect(checked(app, 80001)).toBe(true);
  expect(checked(app, 80002)).toBe(false);
  expect(app.shows("id:achievement-row-80001 >> text:来源：UIAF 导入 · 2020-09-24 00:00:00 (UTC+8)")).toBe(true);

  // Multi-stage group: stage pills, tri-state cascade, collapse/expand and drawer linkage.
  await app.press("id:achievement-collection-all");
  await app.type("achievement-search", "寒冬的冒险家·其二");
  expect(app.shows("id:achievement-group-86102")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-1 >> text:I")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-2 >> text:II")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-3 >> text:III")).toBe(true);
  expect(app.shows("id:achievement-row-86102")).toBe(true);
  expect(app.accessibility("id:achievement-group-toggle-86102")?.checked).toBe("false");
  await app.press("标记完成：寒冬的冒险家·其二 · 第 2 阶段");
  await app.waitUntil(() => checked(app, 86103));
  expect(checked(app, 86102)).toBe(true);
  expect(checked(app, 86104)).toBe(false);
  expect(app.accessibility("id:achievement-group-toggle-86102")?.checked).toBe("mixed");
  await app.press("id:achievement-group-toggle-86102");
  await app.waitUntil(
    () => app.accessibility("id:achievement-group-toggle-86102")?.checked === "true",
  );
  await app.waitUntil(() => app.shows("id:achievement-row-86102") === false);
  await app.press("id:achievement-group-expand-86102");
  await app.waitFor("id:achievement-row-86102");
  await app.press("id:achievement-row-86102");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 1 阶段")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86103")).toBe(true);
  await app.press("id:achievement-detail-stage-86103");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 2 阶段")).toBe(true);
  expect(app.shows("id:achievement-detail-source >> text:手动标记")).toBe(true);
  await app.press("id:achievement-detail-close");

  // Dark theme keeps the same workbench contract.
  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:achievement-workbench")).toBe(true);
  expect(app.shows("id:achievement-kpi-strip")).toBe(true);
}, 90000);

test("keeps the 368px detail drawer in the wide three-column workbench and falls back to a masked overlay only when narrow", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450306");
  await app.press("id:nav-achievements");
  await app.waitFor("id:achievements-no-records-empty");
  await startImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450306");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.waitUntil(() => app.shows("id:achievement-workbench"));
  expect(app.shows("id:achievement-collection-0-icon")).toBe(true);
  expect(app.shows("id:achievement-collection-0 >> text:天地万象")).toBe(true);

  // Wide layout: searching keeps reset/batch actions visible; the drawer is a
  // flexible right column so the main column reflows instead of being covered.
  await app.type("achievement-search", "寒冬的冒险家·其二");
  await app.waitFor("id:achievement-row-86102");
  await app.press("id:achievement-row-86102");
  await app.waitFor("id:achievement-detail-drawer");
  const workbench = requireLayout(app, "id:achievement-workbench");
  const sidebar = requireLayout(app, "id:achievement-collection-sidebar");
  const main = requireLayout(app, "id:achievement-main");
  const drawer = requireLayout(app, "id:achievement-detail-drawer");
  expect(drawer.width).toBe(368);
  expect(main.width).toBeGreaterThanOrEqual(560);
  expect(sidebar.x + sidebar.width).toBeLessThanOrEqual(main.x + 0.5);
  expect(drawer.x).toBeGreaterThanOrEqual(main.x + main.width - 0.5);
  expect(drawer.x + drawer.width).toBeLessThanOrEqual(workbench.x + workbench.width + 0.5);
  expect(drawer.height).toBeGreaterThanOrEqual(workbench.height - 1);
  expect(app.shows("id:achievement-detail-backdrop")).toBe(false);

  for (const kpi of [
    "achievement-kpi-progress",
    "achievement-kpi-earned",
    "achievement-kpi-remaining",
    "achievement-kpi-hidden",
  ]) {
    expectInsideMain(app, kpi);
  }
  expectInsideMain(app, "achievement-toolbar");
  expectInsideMain(app, "achievement-search");
  expect(app.shows("id:achievement-reset-filters")).toBe(true);
  expectInsideMain(app, "achievement-reset-filters");
  expect(app.shows("id:achievement-batch-toggle")).toBe(true);
  expectInsideMain(app, "achievement-batch-toggle");
  expectInsideMain(app, "achievement-group-stages-86102");
  for (const stage of ["1", "2", "3"]) {
    expectInsideMain(app, `achievement-stage-pill-86102-${stage}`);
  }
  expectInsideMain(app, "achievement-group-expand-86102");
  expectInsideMain(app, "achievement-row-reward-86102");

  const openMainWidth = main.width;
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });
  const closedMain = requireLayout(app, "id:achievement-main");
  expect(closedMain.width).toBeGreaterThan(openMainWidth + 350);

  // Completed rows keep reward and source lines inside the reflowed main column.
  await app.clear("achievement-search");
  await app.type("achievement-search", "风与异乡人");
  await app.waitFor("id:achievement-row-80001");
  await app.press("id:achievement-row-80001");
  await app.waitFor("id:achievement-detail-drawer");
  expect(requireLayout(app, "id:achievement-detail-drawer").x).toBeGreaterThanOrEqual(
    requireLayout(app, "id:achievement-main").x +
      requireLayout(app, "id:achievement-main").width -
      0.5,
  );
  expectInsideMain(app, "achievement-row-reward-80001");
  expectInsideMain(app, "achievement-row-source-80001");
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });

  // Narrow viewport falls back to a masked overlay drawer that stays in bounds.
  await app.setViewport(760, 600);
  await app.wait(200);
  await app.waitFor("id:achievement-row-80001");
  await app.press("id:achievement-row-80001");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-backdrop")).toBe(true);
  const narrowWorkbench = requireLayout(app, "id:achievement-workbench");
  const narrowBackdrop = requireLayout(app, "id:achievement-detail-backdrop");
  const narrowDrawer = requireLayout(app, "id:achievement-detail-drawer");
  expect(narrowDrawer.width).toBe(368);
  expect(narrowBackdrop.x).toBeLessThanOrEqual(narrowWorkbench.x + 0.5);
  expect(narrowBackdrop.width).toBeGreaterThanOrEqual(narrowWorkbench.width - 1);
  expect(narrowDrawer.x).toBeGreaterThanOrEqual(narrowWorkbench.x - 0.5);
  expect(narrowDrawer.x + narrowDrawer.width).toBeLessThanOrEqual(
    narrowWorkbench.x + narrowWorkbench.width + 0.5,
  );
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });
  expect(app.shows("id:achievement-detail-backdrop")).toBe(false);
}, 90000);
