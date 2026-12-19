import { expect, open, test } from "nsh/test";

test("Windows playtime clearing focuses cancel by default, closes on Escape, and clears only on confirm", async () => {
  const app = await open("../nsh.json", { width: 1000, height: 960 });
  await app.press("fixture-playtime-controls");
  await app.press("fixture-playtime-start");
  await app.press("游戏管理");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");
  await app.waitFor("1 分");

  await app.press("id:playtime-details-toggle");
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  expect(app.texts()).toContain("确认清空全部游玩记录？");

  // The default focus is 取消: Enter cancels.
  await app.keyboard.press("enter");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);
  expect(app.texts()).toContain("1 次");

  // Escape closes it without clearing.
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);
  expect(app.texts()).toContain("1 次");

  // Tab moves to 清空; Enter clears all history.
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("暂无游玩记录");
  expect(app.texts()).toContain("0 次");
});
