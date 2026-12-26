// Headless TSX contract for the wave-2 shared primitives (TextInput,
// SelectControl groups, Popover, ToastStack/AlertBanner, PageTabs,
// DisclosureSection, DataTable and SubtleCell).
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT, alertColors } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

function channelLuminance(hex: string): number {
  const value = hex.replace("#", "");
  const channels = [0, 2, 4].map((index) => {
    const channel = parseInt(value.slice(index, index + 2), 16) / 255;
    return channel <= 0.03928
      ? channel / 12.92
      : Math.pow((channel + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function contrastRatio(foreground: string, background: string): number {
  const a = channelLuminance(foreground);
  const b = channelLuminance(background);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return (
    normalized === "transparent" ||
    normalized === "00000000" ||
    normalized === "0"
  );
}

function requiredLayout(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`probe layout missing: ${selector}`);
  }
  return layout;
}

test("wave-2 shared primitives keep their visual and accessibility contracts", async () => {
  const app = await open("./PrimitivesWave2Probe.tsx", {
    width: 1200,
    height: 1600,
    colorScheme: "light",
  });
  await app.wait(80);

  // P-05 TextInput: 36/28px shells, leading icon, clear button and invalid edge.
  expect(requiredLayout(app, "id:uid-input-shell").height).toBe(36);
  expect(requiredLayout(app, "id:dense-input-shell").height).toBe(28);
  expect(app.shows("id:uid-input-icon")).toBe(true);
  expect(app.value("id:uid-input")).toBe("100012345");
  expect(app.shows("id:uid-input-clear")).toBe(true);
  expect(app.viewStyle("id:invalid-input-shell")?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.dangerInk),
    resolvedColor(LIGHT.dangerInk),
    resolvedColor(LIGHT.dangerInk),
    resolvedColor(LIGHT.dangerInk),
  ]);
  await app.press("id:uid-input-clear");
  expect(app.value("id:uid-input")).toBe("");
  expect(app.shows("id:uid-input-clear")).toBe(false);

  // P-05 SelectControl: 28px dense trigger, grouped popup, selected 14px check
  // and chevron state.
  expect(requiredLayout(app, "id:fps-select").height).toBe(28);
  expect(app.shows("id:pool-select-chevron")).toBe(true);
  await app.press("id:pool-select");
  await app.waitFor("id:pool-menu");
  expect(app.shows("id:pool-menu >> text:限定卡池")).toBe(true);
  expect(app.shows("id:pool-menu >> text:常规与集录")).toBe(true);
  expect(app.shows("id:pool-menu >> id:pool-select-character-check")).toBe(true);
  expect(app.shows("id:pool-menu >> id:pool-select-weapon-check")).toBe(false);
  expect(app.viewStyle("id:pool-select")?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.focusRing),
    resolvedColor(LIGHT.focusRing),
    resolvedColor(LIGHT.focusRing),
    resolvedColor(LIGHT.focusRing),
  ]);
  await app.press("id:pool-select-weapon");
  expect(app.shows("id:pool-menu")).toBe(false);
  expect(app.shows("id:pool-value >> text:weapon")).toBe(true);
  await app.press("id:pool-select");
  await app.waitFor("id:pool-menu");
  expect(app.shows("id:pool-menu >> id:pool-select-weapon-check")).toBe(true);
  await app.press("id:pool-select-character");
  expect(app.shows("id:pool-menu")).toBe(false);

  // P-08 Popover: flat 1px panel, Esc/outside close and focus return to anchor.
  const popoverAnchor = app.accessibility("id:popover-anchor");
  expect(popoverAnchor?.expanded).toBe(false);
  await app.press("id:popover-anchor");
  await app.waitFor("id:popover-panel");
  await app.wait(200);
  expect(app.accessibility("id:popover-anchor")?.expanded).toBe(true);
  const panel = app.viewStyle("id:popover-panel");
  expect(panel?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.dialogSurface));
  expect(panel?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
  ]);
  expect(panel?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(panel?.boxShadow ?? []).toEqual([]);
  expect(panel?.effectiveOpacity).toBeGreaterThan(0.95);
  expect(app.accessibility("id:popover-panel")?.role).toBe("dialog");
  expect(app.accessibility("id:popover-panel")?.name).toBe("通知中心");
  await app.press("id:popover-action");
  expect(app.shows("id:popover-action >> text:计数 1")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:popover-panel", { state: "gone" });
  await app.wait(150);
  await app.keyboard.press("enter");
  await app.waitFor("id:popover-panel");
  await app.press("id:popover-outside");
  await app.waitFor("id:popover-panel", { state: "gone" });
  await app.wait(150);
  await app.keyboard.press("enter");
  await app.waitFor("id:popover-panel");
  await app.keyboard.press("escape");
  await app.waitFor("id:popover-panel", { state: "gone" });

  // P-08 Toast stack: bottom-right max three entries, manual close, clear.
  await app.press("id:toast-clear-btn");
  await app.press("id:toast-positive-btn");
  await app.waitFor("id:toast-positive");
  await app.wait(200);
  expect(app.viewStyle("id:toast-positive")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dialogSurface),
  );
  expect(app.viewStyle("id:toast-positive")?.boxShadow ?? []).toEqual([]);
  await app.press("id:toast-warning-btn");
  await app.press("id:toast-danger-btn");
  await app.waitFor("id:toast-danger");
  expect(app.viewStyle("id:toast-warning")?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.warningBorder),
    resolvedColor(LIGHT.warningBorder),
    resolvedColor(LIGHT.warningBorder),
    resolvedColor(LIGHT.warningBorder),
  ]);
  expect(app.viewStyle("id:toast-danger")?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.dangerBorder),
    resolvedColor(LIGHT.dangerBorder),
    resolvedColor(LIGHT.dangerBorder),
    resolvedColor(LIGHT.dangerBorder),
  ]);
  await app.press("id:toast-extra-btn");
  expect(app.shows("id:toast-positive")).toBe(false);
  expect(app.shows("id:toast-warning")).toBe(true);
  expect(app.shows("id:toast-danger")).toBe(true);
  expect(app.shows("id:toast-extra")).toBe(true);
  await app.press("id:toast-warning-dismiss");
  expect(app.shows("id:toast-warning")).toBe(false);
  expect(app.shows("id:toast-danger")).toBe(true);
  const stackLayout = requiredLayout(app, "id:wave2-toasts");
  expect(stackLayout.x).toBeGreaterThanOrEqual(1200 - 24 - 348 - 1);
  expect(stackLayout.x + stackLayout.width).toBeLessThanOrEqual(1200 - 24 + 1);
  expect(stackLayout.y + stackLayout.height).toBeLessThanOrEqual(1600 - 24 + 1);
  await app.press("id:toast-clear-btn");
  expect(app.shows("id:toast-danger")).toBe(false);
  expect(app.shows("id:toast-extra")).toBe(false);

  // P-08 AlertBanner: restrained positive surface + trailing compact action.
  expect(app.viewStyle("id:alert-positive")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.viewStyle("id:alert-positive")?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
  ]);
  expect(alertColors(LIGHT, "accent")).toEqual({
    background: LIGHT.card,
    border: LIGHT.border,
    foreground: LIGHT.ink,
  });
  expect(alertColors(DARK, "accent")).toEqual({
    background: DARK.card,
    border: DARK.border,
    foreground: DARK.ink,
  });
  expect(contrastRatio(LIGHT.ink, LIGHT.card)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(DARK.ink, DARK.card)).toBeGreaterThanOrEqual(4.5);
  expect(app.spanStyle("id:alert-positive >> text:祈愿同步完成")?.color?.toLowerCase()).toBe(
    resolvedColor(LIGHT.ink),
  );
  expect(app.spanStyle("id:alert-positive >> text:新增 142 条记录 · UID 100012345")?.color?.toLowerCase()).toBe(
    resolvedColor(LIGHT.bodyInk),
  );
  expect(requiredLayout(app, "id:alert-positive-action").height).toBeLessThanOrEqual(29);
  await app.press("id:alert-positive-action");
  expect(app.shows("id:alert-count >> text:1")).toBe(true);
  await app.press("id:alert-warning-action");
  expect(app.shows("id:alert-count >> text:2")).toBe(true);
  expect(app.viewStyle("id:alert-warning")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.warningBg),
  );
  expect(app.viewStyle("id:alert-danger")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dangerBg),
  );

  // P-09 PageTabs: fine accent underline indicator only (no track box).
  expect(app.viewStyle("id:probe-tab-indicator-roster")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.accent),
  );
  expect(isTransparentColor(app.viewStyle("id:probe-tab-indicator-planner")?.backgroundColor)).toBe(true);
  await app.press("id:probe-tab-planner");
  expect(app.shows("id:tab-value >> text:planner")).toBe(true);
  expect(app.accessibility("id:probe-tab-planner")?.selected).toBe(true);
  expect(app.accessibility("id:probe-tab-roster")?.selected).toBe(false);
  await app.wait(220);
  expect(app.viewStyle("id:probe-tab-indicator-planner")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.accent),
  );
  expect(isTransparentColor(app.viewStyle("id:probe-tab-indicator-roster")?.backgroundColor)).toBe(true);
  expect(app.spanStyle("id:probe-tab-planner >> text:养成计划")?.fontWeight).toBe(500);
  expect(app.spanStyle("id:probe-tab-roster >> text:已拥有角色")?.fontWeight).toBe(400);

  // P-09 DisclosureSection: CARD title bar, rotating chevron, tabular badge.
  expect(app.viewStyle("id:probe-disclosure-toggle")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.shows("id:probe-disclosure-toggle-chevron")).toBe(true);
  expect(app.shows("id:probe-disclosure-toggle-summary >> text:14 小时 25 分")).toBe(true);
  expect(app.viewStyle("id:probe-disclosure-toggle-summary")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.shows("id:probe-disclosure-content")).toBe(false);
  await app.press("id:probe-disclosure-toggle");
  expect(app.shows("id:probe-disclosure-content >> text:2026-12-26 · 2 小时 18 分")).toBe(true);
  expect(app.accessibility("id:probe-disclosure-toggle")?.expanded).toBe(true);
  await app.press("id:probe-disclosure-toggle");
  expect(app.shows("id:probe-disclosure-content")).toBe(false);

  // P-10 DataTable: 6px frame, 36px header, 38px rows, numeric alignment,
  // controlled sort toggle, selected navActive surface and no leading bar.
  const frame = app.viewStyle("id:probe-table");
  expect(frame?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(frame?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
  ]);
  expect(frame?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(requiredLayout(app, "id:probe-table-head").height).toBe(36);
  expect(app.viewStyle("id:probe-table-head")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.tableHeader),
  );
  for (const id of [1, 2, 3]) {
    expect(requiredLayout(app, `id:probe-table-row-${id}`).height).toBe(38);
  }
  expect(app.viewStyle("id:probe-table-row-1")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(isTransparentColor(app.viewStyle("id:probe-table-row-2")?.backgroundColor)).toBe(true);
  expect(app.accessibility("id:probe-table-row-1")?.selected).toBe(true);
  expect(app.accessibility("id:probe-table-row-2")?.selected).toBe(false);
  expect(app.viewStyle("id:probe-table-row-1")?.borderWidths?.[3] ?? 0).toBe(0);
  expect(app.spanStyle("id:probe-table-cell-1-name >> text:芙宁娜")?.color?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveInk),
  );
  expect(app.spanStyle("id:probe-table-cell-1-pity >> text:74 抽")?.color?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveInk),
  );
  const headerPity = requiredLayout(app, "id:probe-table-header-pity");
  const cellPity = requiredLayout(app, "id:probe-table-cell-1-pity");
  expect(Math.abs(headerPity.x + headerPity.width - (cellPity.x + cellPity.width))).toBeLessThanOrEqual(0.5);
  // Initial desc pity order: 刻晴(78), 芙宁娜(74), 那维莱特(31).
  expect(requiredLayout(app, "id:probe-table-row-3").y).toBeLessThan(
    requiredLayout(app, "id:probe-table-row-1").y,
  );
  expect(requiredLayout(app, "id:probe-table-row-1").y).toBeLessThan(
    requiredLayout(app, "id:probe-table-row-2").y,
  );
  expect(app.accessibility("id:probe-table-sort-pity")?.pressed).toBe("true");
  await app.press("id:probe-table-sort-pity");
  expect(app.shows("id:probe-table-row-2")).toBe(true);
  expect(requiredLayout(app, "id:probe-table-row-2").y).toBeLessThan(
    requiredLayout(app, "id:probe-table-row-1").y,
  );
  expect(requiredLayout(app, "id:probe-table-row-1").y).toBeLessThan(
    requiredLayout(app, "id:probe-table-row-3").y,
  );
  await app.press("id:probe-table-row-2");
  expect(app.viewStyle("id:probe-table-row-2")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(isTransparentColor(app.viewStyle("id:probe-table-row-1")?.backgroundColor)).toBe(true);
  expect(app.accessibility("id:probe-table-row-2")?.selected).toBe(true);
  expect(app.viewStyle("id:probe-table-row-2")?.borderWidths?.[3] ?? 0).toBe(0);
  expect(app.shows("id:probe-table-row-2 >> text:限定 UP")).toBe(true);

  // P-10 SubtleCell: borderless SUBTLE_CELL_BG metric/group cell, flat press
  // state, selected navActive surface, and Card nested shares the primitive.
  const metricA = app.viewStyle("id:subtle-metric-a");
  expect(metricA?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.subtleCellBg));
  expect(metricA?.borderWidths ?? null).toBe(null);
  expect(metricA?.boxShadow ?? []).toEqual([]);
  expect(metricA?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(app.shows("id:subtle-metric-a >> text:五星角色")).toBe(true);
  expect(app.shows("id:subtle-metric-a >> text:18")).toBe(true);
  expect(app.shows("id:subtle-metric-c >> text:不歪率")).toBe(true);
  expect(app.viewStyle("id:subtle-metric-c")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(app.spanStyle("id:subtle-metric-c >> text:66.7%")?.color?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveInk),
  );
  await app.press("id:subtle-metric-b");
  expect(app.shows("id:subtle-count >> text:1")).toBe(true);
  expect(app.viewStyle("id:card-nested-wave2")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleCellBg),
  );
  expect(app.viewStyle("id:card-nested-wave2")?.borderWidths ?? null).toBe(null);
});

test("wave-2 shared primitives honor reduced motion", async () => {
  const app = await open("./PrimitivesWave2Probe.tsx", {
    width: 1200,
    height: 1600,
    colorScheme: "light",
    reducedMotion: true,
  });
  await app.wait(60);
  await app.press("id:popover-anchor");
  await app.waitFor("id:popover-panel");
  await app.keyboard.press("escape");
  await app.waitFor("id:popover-panel", { state: "gone" });
  await app.press("id:toast-clear-btn");
  await app.press("id:toast-positive-btn");
  await app.waitFor("id:toast-positive");
  expect(app.viewStyle("id:toast-positive")?.effectiveOpacity).toBe(1);
  await app.press("id:toast-clear-btn");
  await app.press("id:pool-select");
  await app.waitFor("id:pool-menu");
  await app.press("id:pool-select-standard");
  expect(app.shows("id:pool-menu")).toBe(false);
  await app.press("id:probe-tab-planner");
  expect(app.shows("id:tab-value >> text:planner")).toBe(true);
});
