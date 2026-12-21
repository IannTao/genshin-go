// Real Windows window keyboard contract for the TSX Game Management playtime
// clear confirmation dialog, including hidden embedded Workbench keyboard
// pass-through while the TSX page owns the keyboard.
//
// Run with an isolated GENSHIN_GO_DATA_DIR seeded by:
//   cargo run --locked -p genshin-go-workbench --example seed_ui_fixture -- <dir>
import { expect, open, test } from "nsh/test";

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
  await app.waitFor("id:playtime-details-toggle");
  await app.press("id:playtime-details-toggle");
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  expect(app.texts()).toContain("确认清空全部游玩记录？");

  // Default focus lands on 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);

  // Two Tabs stay trapped between 取消 and 清空 and wrap back to 取消.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);

  // Escape cancels too and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);

  // Tab moves from 取消 to 清空, and Enter performs the clear.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("暂无游玩记录");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);
});
