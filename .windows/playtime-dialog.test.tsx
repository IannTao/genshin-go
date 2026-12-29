// Real Windows window keyboard contract for the TSX Game Management playtime
// clear confirmation dialog, including hidden embedded Workbench keyboard
// pass-through while the TSX page owns the keyboard.
//
// Run with an isolated GENSHIN_GO_DATA_DIR seeded by:
//   cargo run --locked -p genshin-go-workbench --example seed_ui_fixture -- <dir>
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

function requiredLayout(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) throw new Error(`layout missing: ${selector}`);
  return layout;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

function findAccessibilityNode(
  app: TestApp,
  role: string,
  name: string,
): AccessibilityNode | undefined {
  return accessibilityNodes(app.accessibility()).find(
    (node) => node.role === role && node.name === name,
  );
}

test("TSX playtime clear dialog keeps the five Windows keyboard focus contracts", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("id:nav-game");
  await app.waitFor("id:playtime-section");
  if (app.shows("id:playtime-empty")) {
    throw new Error(
      "playtime clear contract requires an isolated data directory seeded by seed_ui_fixture",
    );
  }
  await app.waitFor("id:playtime-clear");
  expect(app.shows("id:playtime-metric-average")).toBe(true);
  expect(app.shows("id:playtime-session-filter-all >> text:全部 (7)")).toBe(true);
  expect(app.shows("id:playtime-session-filter-week >> text:近 7 天")).toBe(true);
  expect(app.shows("id:playtime-session-filter-cross >> text:跨日会话")).toBe(true);
  expect(app.texts()).toContain("跨日");

  // The clear action uses the shared Button ghost xs token contract rather
  // than a one-off 28/8/4 style: 28px tall, transparent surface/border,
  // 12px/500 ink label, trailing the sessions card.
  const clear = requiredLayout(app, "id:playtime-clear");
  expect(clear.height).toBe(28);
  const clearStyle = app.viewStyle("id:playtime-clear");
  expect(isTransparentColor(clearStyle?.backgroundColor)).toBe(true);
  expect(isTransparentColor(clearStyle?.borderColors?.[0])).toBe(true);
  const clearLabel = app.spanStyle("id:playtime-clear >> text:清空记录");
  expect(clearLabel.fontSize).toBe(12);
  expect(clearLabel.fontWeight).toBe(500);
  expect(clearLabel.color.toLowerCase()).toBe(`${LIGHT.ink.toLowerCase()}ff`);

  // Session filters are a ToolbarGroup row using shared 28px FilterChips,
  // aligned to the sessions title and with the total count in the All chip.
  const sessions = requiredLayout(app, "id:playtime-sessions");
  const title = requiredLayout(app, "id:playtime-sessions-title");
  const filterRow = requiredLayout(app, "id:playtime-session-filters");
  const allChip = requiredLayout(app, "id:playtime-session-filter-all");
  const weekChip = requiredLayout(app, "id:playtime-session-filter-week");
  const crossChip = requiredLayout(app, "id:playtime-session-filter-cross");
  expect(allChip.height).toBe(28);
  expect(weekChip.height).toBe(28);
  expect(crossChip.height).toBe(28);
  expect(Math.abs(title.x - filterRow.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(allChip.x - title.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(weekChip.x - (allChip.x + allChip.width) - 8)).toBeLessThanOrEqual(1);
  expect(Math.abs(crossChip.x - (weekChip.x + weekChip.width) - 8)).toBeLessThanOrEqual(1);
  for (const chip of [weekChip, crossChip]) {
    expect(Math.abs(centerY(chip) - centerY(allChip))).toBeLessThanOrEqual(1);
  }
  expect(clear.x + clear.width).toBeLessThanOrEqual(sessions.x + sessions.width + 0.5);
  const selectedChip = app.viewStyle("id:playtime-session-filter-all");
  expect(selectedChip?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.navActiveBg.toLowerCase()}ff`,
  );
  expect(
    app.spanStyle("id:playtime-session-filter-all >> text:全部 (7)").color.toLowerCase(),
  ).toBe(`${LIGHT.navActiveInk.toLowerCase()}ff`);

  // Dark theme keeps the same shared token contract.
  await app.setColorScheme("dark");
  await app.wait(120);
  expect(
    app.spanStyle("id:playtime-clear >> text:清空记录").color.toLowerCase(),
  ).toBe(`${DARK.ink.toLowerCase()}ff`);
  expect(
    app.viewStyle("id:playtime-session-filter-all")?.backgroundColor?.toLowerCase(),
  ).toBe(`${DARK.navActiveBg.toLowerCase()}ff`);
  expect(
    app.spanStyle("id:playtime-session-filter-all >> text:全部 (7)").color.toLowerCase(),
  ).toBe(`${DARK.navActiveInk.toLowerCase()}ff`);
  await app.setColorScheme("light");
  await app.wait(120);
  await app.press("id:playtime-session-filter-cross");
  expect(app.shows("id:playtime-sessions-table")).toBe(true);
  await app.press("id:playtime-session-filter-all");
  const playtimeTable = findAccessibilityNode(app, "table", "近期游玩会话");
  expect(playtimeTable?.role).toBe("table");
  const playtimeNodes = accessibilityNodes(playtimeTable ?? null);
  for (const column of ["开始时间", "结束时间", "持续时长"]) {
    expect(
      playtimeNodes.some(
        (node) => node.role === "columnheader" && node.name === column,
      ),
    ).toBe(true);
  }
  expect(
    playtimeNodes.some(
      (node) =>
        node.role === "row" &&
        accessibilityNodes(node).some((cell) => cell.role === "cell"),
    ),
  ).toBe(true);
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  expect(app.texts()).toContain("确认清空全部游玩记录？");
  expect(findAccessibilityNode(app, "header", "确认清空全部游玩记录？")?.level).toBe(2);

  // Default focus lands on 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  await app.waitFor("id:playtime-clear-dialog", { state: "gone" });

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);

  // Two Tabs stay trapped between 取消 and 清空 and wrap back to 取消.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:playtime-clear-dialog", { state: "gone" });

  // Escape cancels too and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:playtime-clear-dialog", { state: "gone" });

  // Tab moves from 取消 to 清空, and Enter performs the clear.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("暂无游玩记录");
  await app.waitFor("id:playtime-clear-dialog", { state: "gone" });
});
