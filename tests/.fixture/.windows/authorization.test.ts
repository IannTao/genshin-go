import { expect, open, test } from "nsh/test";

test("Windows keyboard reaches removal in reading order, traps Tab, cancels on Enter/Esc, and restores focus", async () => {
  const app = await open("../nsh.json", { width: 1000, height: 960 });
  await app.press("id:nav-account");
  await app.press("扫码添加米哈游账号");
  await app.press("模拟扫码确认");
  await app.waitFor("米游社授权已保存");
  await app.press("管理授权");

  await app.keyboard.press("tab");
  await app.keyboard.press("tab");

  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  expect(app.texts()).toContain("移除米哈游账号 10001？");

  // The default focus is 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  expect(app.texts()).toContain("米哈游账号：10001");

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);

  // Tab stays trapped between 取消 and 确认; two Tabs return to 取消 and Enter cancels.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  expect(app.texts()).toContain("米哈游账号：10001");

  // Escape cancels without removing the account.
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  expect(app.texts()).toContain("米哈游账号：10001");

  // Tab moves to 确认; Enter removes the account.
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("尚未保存米哈游账号");
  expect(app.texts()).toContain("已移除米游社授权，已保留 UID 数据");
});
