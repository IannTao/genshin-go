import { expect, open, test } from "nsh/test";

test("Windows playtime clearing focuses cancel by default, closes on Escape, and clears only on confirm", async () => {
  const app = await open("../nsh.json", { width: 1000, height: 960 });
  await app.press("fixture-playtime-controls");
  await app.press("fixture-playtime-start");
  await app.press("游戏管理");
  await app.waitFor("游戏中 · 本次已玩 0 分钟");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分钟");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");
  await app.waitFor("1 分钟");

  const pause = "等待 Windows 键盘输入";
  app.onDialog(() => { throw new Error(pause); });
  await expect(app.press("id:playtime-clear")).rejects.toThrow(pause);
  expect(app.dialogs()).toHaveLength(1);
  expect(app.dialogs()[0]).toMatchObject({
    title: "确认清空全部游玩记录？",
    buttons: ["取消", "确认清空"],
    cancelable: false,
  });

  // The Windows default focus is the first button, 取消: Enter cancels.
  await expect(app.keyboard.press("enter")).rejects.toThrow(pause);
  expect(app.texts()).toContain("1 次");

  // Escape closes it without clearing.
  await expect(app.press("id:playtime-clear")).rejects.toThrow(pause);
  expect(app.dialogs()).toHaveLength(2);
  await expect(app.keyboard.press("escape")).rejects.toThrow(pause);
  expect(app.texts()).toContain("1 次");

  // Tab moves to 确认清空; Enter clears all history.
  app.onDialog(() => { throw new Error(pause); });
  await expect(app.press("id:playtime-clear")).rejects.toThrow(pause);
  expect(app.dialogs()).toHaveLength(3);
  await expect(app.keyboard.press("tab")).rejects.toThrow(pause);
  await expect(app.keyboard.press("enter")).rejects.toThrow(pause);
  await app.waitFor("暂无游玩记录");
  expect(app.texts()).toContain("0 次");
});
