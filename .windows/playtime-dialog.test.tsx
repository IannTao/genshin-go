// Real Windows window keyboard contract for the TSX Game Management playtime
// clear confirmation dialog, including hidden embedded Workbench keyboard
// pass-through while the TSX page owns the keyboard.
//
// Run with an isolated GENSHIN_GO_DATA_DIR seeded by:
//   cargo run --locked -p genshin-go-workbench --example seed_ui_fixture -- <dir>
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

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
  expect(app.shows("id:playtime-session-filter-all")).toBe(true);
  expect(app.shows("id:playtime-session-filter-week")).toBe(true);
  expect(app.shows("id:playtime-session-filter-cross")).toBe(true);
  expect(app.texts()).toContain("跨日");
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
