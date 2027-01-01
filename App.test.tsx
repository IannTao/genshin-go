// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT } from "./ui/design/tokens";
import { WorkbenchDriver, accessibilityNodes, findAccessibilityNode, openAccountSpaces, readReceiptLine, expectReceiptContains, createUidSpace, switchUidSpace, achievementChecked, startAchievementImport } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("navigates the ten workbench pages from the sidebar", async () => {
  const driver = await WorkbenchDriver.open(".", { width: 1040, height: 720 });
  const app = driver.app;
  expect(
    accessibilityNodes(app.accessibility()).some(
      (node) => node.role === "navigation" && node.name === "主导航",
    ),
  ).toBe(true);
  expect(
    accessibilityNodes(app.accessibility()).some(
      (node) => node.role === "region" && node.name === "主内容",
    ),
  ).toBe(true);
  expect(findAccessibilityNode(app, "header", "首页")?.level).toBe(1);
  expect(findAccessibilityNode(app, "header", "每日签到")?.level).toBe(2);
  expect(findAccessibilityNode(app, "header", "当前数据空间")?.level).toBe(2);
  // Account management stays on the bottom account card instead of the main nav list.
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-account")).toBe(true);
  expect(app.shows("id:launcher-sidebar-nav >> id:nav-account")).toBe(false);
  expect(findAccessibilityNode(app, "link", "账号管理")).toBeDefined();
  const pages = ["首页", "游戏管理", "已拥有角色", "祈愿分析", "背包仓库", "成就管理", "游戏资料库", "插件管理", "系统设置"];
  expect(app.texts().filter(text => pages.includes(text))).toEqual([...pages, "首页", "游戏资料库"]);
  for (const page of pages) {
    await app.press(`id:launcher-sidebar >> text:${page}`);
    expect(app.shows(`id:launcher-page-title >> text:${page}`)).toBe(true);
    expect(findAccessibilityNode(app, "header", page)?.level).toBe(1);
    for (const item of pages) {
      expect(app.spanStyle(`id:launcher-sidebar >> text:${item}`).fontWeight)
        .toBe(item === page ? 500 : 400);
    }
  }
  // Before any UID exists, the achievement actions stay hidden behind the centered empty state.
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievements-empty-state")).toBe(true);
  expect(app.shows("id:achievement-operation-bar")).toBe(false);
  expect(app.shows("id:achievement-uiaf-import")).toBe(false);
  expect(app.texts()).toContain("尚未选择游戏 UID");
  expect(app.texts()).toContain("前往账号管理");

  await app.press("id:nav-account");
  expect(app.shows("id:launcher-page-title >> text:账号管理")).toBe(true);
  expect(findAccessibilityNode(app, "header", "尚未保存米哈游账号")?.level).toBe(2);

  // Before any UID exists, the wishes page guides to the account page without old tabs.
  await app.press("id:nav-wishes");
  expect(app.texts()).toContain("尚未选择游戏 UID");
  expect(app.texts()).toContain("前往账号管理");
  expect(app.shows("id:wish-sync")).toBe(false);
  expect(app.shows("id:wish-tabs")).toBe(false);
  await app.press("id:wish-open-account");
  expect(app.shows("id:launcher-page-title >> text:账号管理")).toBe(true);
});

test("opens the launcher home and reaches installation controls", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  expect(app.texts()).toContain("Windows · 国服官服");
  expect(app.texts()).not.toContain("原神启动器");
  expect(app.shows("id:home-empty-install") || app.shows("id:home-manage-game")).toBe(true);
  expect(app.shows("id:home-task-summary")).toBe(false);
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-account")).toBe(true);
  expect(app.shows("id:launcher-sidebar-nav >> id:nav-account")).toBe(false);
  if (app.shows("id:home-empty-install")) {
    await app.press("id:home-empty-install");
  } else {
    await app.press("管理游戏");
  }
  expect(app.shows("id:game-first-use")).toBe(true);
  expect(app.texts()).not.toContain("选择游戏目录");
  await app.press("id:game-first-use-locate");
  expect(app.texts()).toContain("选择游戏目录");
  expect(app.texts()).not.toContain("普通启动");
});

windowsTest("renders Home and Game Management with the TSX design system and validates a manual directory", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  expect(app.shows("id:home-launch-bar")).toBe(true);
  expect(app.shows("id:home-launch-info")).toBe(true);
  expect(app.shows("id:launcher-home-hero")).toBe(false);
  expect(app.shows("id:launcher-home-landscape")).toBe(false);
  expect(app.shows("id:home-playtime-card")).toBe(true);
  expect(app.shows("id:home-signin-card")).toBe(true);
  expect(app.shows("id:home-current-space-card")).toBe(true);
  expect(app.shows("id:home-preset-card")).toBe(true);
  expect(app.shows("id:home-playtime-summary")).toBe(true);
  expect(app.shows("id:home-task-summary")).toBe(false);
  expect(app.shows("id:home-empty-install") || app.shows("id:home-manage-game")).toBe(true);
  await app.waitFor("id:home-preset-auto-wear");
  expect(app.texts()).toContain("Windows · 国服官服");

  if (app.shows("id:home-empty-install")) {
    await app.press("id:home-empty-install");
  } else {
    await app.press("管理游戏");
  }
  await app.waitFor("id:game-first-use");
  expect(app.shows("id:launcher-page-title >> text:游戏管理")).toBe(true);
  expect(app.shows("id:launcher-game")).toBe(true);
  expect(app.shows("id:game-first-use-locate >> text:定位已有游戏目录")).toBe(true);
  expect(app.shows("id:game-first-use-download >> text:全新下载国服官服")).toBe(true);
  expect(app.shows("id:playtime-section")).toBe(false);
  expect(app.shows("id:game-maintenance")).toBe(false);
  expect(app.shows("id:game-directory-card")).toBe(true);
  expect(app.shows("id:game-directory-card >> text:未配置目录")).toBe(true);
  await app.press("id:game-first-use-locate");
  expect(app.texts()).toContain("收起目录设置");
  expect(app.texts()).toContain("选择游戏目录");
  expect(app.shows("id:game-directory-cancel")).toBe(true);
  await app.press("id:game-directory-cancel");
  expect(app.texts()).not.toContain("选择游戏目录");
  expect(app.shows("id:game-first-use")).toBe(true);
  await app.press("id:game-first-use-locate");
  expect(app.texts()).toContain("选择游戏目录");
  expect(app.texts()).toContain("目录路径");
  expect(app.shows("id:game-directory-label >> text:目录路径")).toBe(true);
  expect(app.shows("id:game-directory-field >> label:目录路径")).toBe(true);
  await app.type("game-directory", "Z:/not-a-game");
  await app.press("使用此目录");
  await app.waitUntil(() => app.texts().some(text => text.includes("无法选择目录")));
  expect(app.shows("id:game-directory-invalid-banner")).toBe(false);

  await app.press("id:nav-home");
  expect(app.shows("id:launcher-page-title >> text:首页")).toBe(true);
  expect(app.shows("id:home-task-summary")).toBe(false);
  await app.press("id:home-playtime-summary");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
});

windowsTest("keeps visible field labels and bounded inputs aligned at the 760px narrow viewport", async () => {
  const app = await open(".", { width: 760, height: 600 });
  await createUidSpace(app, "123450275");
  await openAccountSpaces(app);
  expect(app.shows("id:game-uid-label >> text:新建本地 UID")).toBe(true);
  expect(app.shows("id:game-uid-field >> label:新建本地 UID")).toBe(true);
  const uidLabel = app.layout("id:game-uid-label");
  const uidField = app.layout("id:game-uid-field");
  const uidInput = app.layout("id:game-uid");
  const accountShell = app.layout("id:launcher-page-shell");
  if (!uidLabel || !uidField || !uidInput || !accountShell) {
    throw new Error("account UID field layout missing at 760x600");
  }
  // The UID create form follows the account design's inline form row: label
  // and input share one centered line, while the input stays width-bounded.
  expect(uidField.x).toBeGreaterThanOrEqual(uidLabel.x - 0.5);
  expect(uidInput.x).toBeGreaterThanOrEqual(uidLabel.x + uidLabel.width - 0.5);
  expect(Math.abs(uidInput.y - uidLabel.y + (uidInput.height - uidLabel.height) / 2)).toBeLessThanOrEqual(1.5);
  expect(uidInput.x + uidInput.width).toBeLessThanOrEqual(uidField.x + uidField.width + 0.5);
  expect(uidInput.width).toBeLessThanOrEqual(420.5);
  expect(uidField.x + uidField.width).toBeLessThanOrEqual(
    accountShell.x + accountShell.width + 0.5,
  );

  await app.press("id:nav-encyclopedia");
  expect(app.shows("id:encyclopedia-search-label >> text:搜索资料")).toBe(true);
  expect(app.shows("id:encyclopedia-search-field >> label:搜索资料")).toBe(true);
  const search = app.layout("id:encyclopedia-search");
  const encyclopediaShell = app.layout("id:launcher-page-shell");
  if (!search || !encyclopediaShell) {
    throw new Error("encyclopedia search layout missing at 760x600");
  }
  expect(search.width).toBeLessThanOrEqual(320.5);
  expect(search.x + search.width).toBeLessThanOrEqual(
    encyclopediaShell.x + encyclopediaShell.width + 0.5,
  );
}, 60000);

windowsTest("clears only the chosen UID history through the confirmation dialog while preserving other UIDs and export files", async () => {
  const driver = await WorkbenchDriver.open(".", { width: 1100, height: 1000 });
  const app = driver.app;
  await driver.createUidSpace("123450582");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450582");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.press("标记完成：千嶂万仞");
  await app.waitUntil(() => achievementChecked(app, 80002));

  await createUidSpace(app, "123450581");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450581");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.press("标记完成：千嶂万仞");
  await app.waitUntil(() => achievementChecked(app, 80002));
  await app.press("导出 UIAF");
  const exportPrefix = "UID 123450581 的 UIAF 已导出：";
  const exportLine = await readReceiptLine(app, exportPrefix);
  const exportPath = exportLine.slice(exportPrefix.length);
  expect(exportPath).not.toBe("");

  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-123450581");
  await app.waitFor("id:profile-history-delete-dialog");
  expect(app.texts()).toContain("清除 UID 123450581 的本地记录？");
  expect(app.texts()).toContain(
    "将清除 UID 123450581 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。",
  );
  expect(app.texts().join("\n")).not.toContain("手填库存");
  expect(app.texts().join("\n")).not.toContain("备份文件");
  expect(app.texts()).not.toContain("已清除 UID 123450581 的本机历史记录");

  // 取消只关闭弹窗，不写入；确认后才清除该 UID 的历史记录。
  await app.press("profile-history-delete-cancel");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 123450581 的本机历史记录");

  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-123450581");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.press("profile-history-delete-confirm");
  await driver.waitReceipt("已清除 UID 123450581 的本机历史记录");
  expect(app.shows("id:account-active-uid >> text:UID 123450581")).toBe(true);

  // Target UID records are cleared, while the exported UIAF file remains readable.
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);

  // The exported UIAF file remains readable and still goes through the safety confirmation.
  await startAchievementImport(app, exportPath);
  expect(app.texts()).toContain("导入至 UID 123450581");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "已导入 UID 123450581 的成就进度。导入前备份：");

  // Other UID's records remain intact.
  await switchUidSpace(app, "123450582");
  await app.press("id:nav-achievements");
  expect(achievementChecked(app, 80001)).toBe(true);
  expect(achievementChecked(app, 80002)).toBe(true);
  await app.press("id:achievement-row-80002");
  expect(app.shows("id:achievement-detail-source >> text:手动标记")).toBe(true);
}, 60000);
