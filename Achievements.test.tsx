// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT } from "./ui/design/tokens";
import { resolvedColor, findAccessibilityNode, openReceipts, closeReceipts, readReceiptLine, clearReceipts, expectReceiptContains, createUidSpace, switchUidSpace, deleteUidHistoryOnAccount, achievementChecked, startAchievementImport, selectAchievementCollection, ALERT_DIALOG_ROLE } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("opens a separate achievement tab from the launcher sidebar", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await createUidSpace(app, "123450001");
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievement-uiaf-import")).toBe(false);
  expect(app.shows("id:uiaf-file")).toBe(false);
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  expect(app.texts()).toContain("暂无成就进度");
  expect(app.texts().join("\n")).toContain("导入 UIAF");
  expect(app.shows("id:achievement-import-message")).toBe(false);
  expect(app.shows("id:achievement-operation-message")).toBe(false);
  expect(app.shows("id:achievement-progress-message")).toBe(false);
  await app.press("id:achievements-no-records-cta");
  await app.waitFor("id:achievement-import-file-dialog");
  expect(app.shows("id:uiaf-file-label >> text:UIAF 文件路径")).toBe(true);
  expect(app.shows("id:uiaf-file-field >> label:UIAF 文件路径")).toBe(true);
  await app.press("id:achievement-import-file-cancel");
  await app.waitFor("id:achievement-import-file-dialog", { state: "gone" });
});

windowsTest("shows the master-detail achievement workbench with iconography and receipts in the notification center", async () => {
  const app = await open(".", { width: 1280, height: 1000, colorScheme: "light" });
  await createUidSpace(app, "123450011");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450011");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "已导入 UID 123450011 的成就进度。导入前备份：");

  expect(app.shows("id:achievement-uiaf-import")).toBe(true);
  expect(app.shows("id:achievement-uiaf-export")).toBe(true);
  expect(app.shows("id:achievement-uiaf-spec")).toBe(true);
  expect(app.shows("id:uiaf-file")).toBe(false);
  expect(app.viewStyle("id:achievement-uiaf-import")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );
  expect(app.viewStyle("id:achievement-uiaf-export")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.shows("id:achievement-import-message")).toBe(false);
  expect(app.shows("id:achievement-operation-message")).toBe(false);
  expect(app.shows("id:achievement-progress-message")).toBe(false);
  expect(app.shows("id:achievement-page-alert")).toBe(false);
  expect(app.texts()).not.toContain("数据空间");
  expect(app.texts()).not.toContain("进度未记录");

  const sidebar = app.layout("id:achievement-collection-sidebar");
  expect(sidebar?.width).toBe(296);
  const kpi = app.layout("id:achievement-kpi-strip");
  expect(kpi?.height).toBeGreaterThanOrEqual(80);
  expect(kpi?.height).toBeLessThanOrEqual(112);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:共 1923 项 · 0%")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:0/1046")).toBe(true);
  expect(app.shows("id:achievement-kpi-earned-value-icon")).toBe(true);
  expect(app.shows("id:achievement-kpi-remaining-value-icon")).toBe(true);
  expect(app.texts()).toContain("原神 7.3 · 共 1923 项 · 最近同步 2020-09-25 00:00");

  expect(app.texts()).toContain("成就合辑");
  expect(app.texts().some((text) => text.includes("地区"))).toBe(true);
  expect(app.texts().some((text) => text.includes("挑战"))).toBe(true);
  expect(app.shows("id:achievement-collection-1-icon")).toBe(true);
  expect(app.shows("id:achievement-collection-all")).toBe(true);
  expect(app.shows("id:achievement-collection-1")).toBe(true);

  await selectAchievementCollection(app, 1, "尘世巡游·第一辑");
  expect(app.shows("id:achievement-collection-1 >> text:尘世巡游·第一辑")).toBe(true);
  expect(app.shows("id:achievement-collection-1-complete")).toBe(false);
  expect(app.shows("id:achievement-collection-reward-icon")).toBe(true);
  expect(app.shows("id:achievement-collection-reward >> text:成就·游遍")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:共 6 项 · 16%")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:0/0")).toBe(true);
  expect(app.shows("id:achievement-list-summary >> text:显示 6 项")).toBe(true);
  expect(app.shows("id:achievement-row-reward-icon-80001")).toBe(true);
  expect(app.shows("id:achievement-row-reward-80001 >> text:5")).toBe(true);
  expect(app.shows("id:achievement-row-80001 >> text:v1.0")).toBe(true);
  expect(app.shows("id:achievement-row-80001 >> text:来源：UIAF 导入 · 2020-09-25 00:00:00 (UTC+8)")).toBe(true);
  expect(achievementChecked(app, 80001)).toBe(true);
  expect(achievementChecked(app, 80002)).toBe(false);
}, 60000);

windowsTest("always confirms UIAF imports with diff counts and backup notice even for declared UIDs", async () => {
  const app = await open(".", { width: 1100, height: 900 });
  await createUidSpace(app, "123450012");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1-declared-uid.json");
  expect(findAccessibilityNode(app, ALERT_DIALOG_ROLE, "导入 UIAF")?.role).toBe(ALERT_DIALOG_ROLE);
  expect(findAccessibilityNode(app, "header", "导入 UIAF")?.level).toBe(2);
  expect(app.texts()).toContain("导入至 UID 123450012");
  expect(app.texts()).toContain("导入前会自动备份 UID 123450012 的当前成就进度。");
  expect(app.texts()).toContain("新增");
  expect(app.shows("id:uiaf-import-added >> text:3")).toBe(true);
  expect(app.shows("id:uiaf-import-updated >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-conflicts >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-unchanged >> text:0")).toBe(true);
  expect(app.accessibility("id:uiaf-import-cancel")?.role).toBe("button");
  // Default focus is Cancel: Enter closes without writing anything.
  await app.keyboard.press("enter");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  await openReceipts(app);
  expect(app.texts().join("\n")).not.toContain("导入前备份：");
  await closeReceipts(app);

  await startAchievementImport(app, "tests/data/uiaf-v1.1-declared-uid.json");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "已导入 UID 123450012 的成就进度。导入前备份：");
  expect(app.shows("id:achievement-row-80001")).toBe(true);
  expect(achievementChecked(app, 80001)).toBe(true);
  expect(achievementChecked(app, 80002)).toBe(false);
  expect(app.shows("id:achievement-row-999999")).toBe(false);
}, 60000);

windowsTest("opens achievement details drawer with source, stage linkage and encyclopedia jump", async () => {
  const app = await open(".", { width: 1100, height: 1000 });
  await createUidSpace(app, "123450921");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450921");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.type("achievement-search", "寒冬的冒险家·其二");
  expect(app.shows("id:achievement-row-86102")).toBe(true);
  expect(app.shows("id:achievement-row-86102 >> text:v7.2")).toBe(true);
  await app.press("id:achievement-row-86102");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-backdrop")).toBe(true);
  const drawer = app.layout("id:achievement-detail-drawer");
  expect(drawer?.width).toBe(368);
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 1 阶段")).toBe(true);
  expect(app.shows("id:achievement-detail-drawer >> text:在新基捷城、如翼之峰完成3个大世界限时挑战。")).toBe(true);
  expect(findAccessibilityNode(app, "header", "成就详情")?.level).toBe(2);
  expect(app.shows("id:achievement-detail-stage-86102")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86103")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86104")).toBe(true);
  expect(app.shows("id:achievement-detail-source >> text:未完成")).toBe(true);
  expect(app.shows("id:achievement-detail-completion-time >> text:未完成")).toBe(true);
  await app.press("id:achievement-detail-stage-86104");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 3 阶段")).toBe(true);
  await app.press("id:achievement-detail-stage-86102");
  await app.press("id:achievement-row-link-86102");
  expect(app.shows("id:encyclopedia-detail-achievements-86102")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-trail >> text:成就管理")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:成就管理")).toBe(true);
  expect(app.shows("id:achievement-row-86102")).toBe(true);
  expect(app.shows("id:achievement-row-80001")).toBe(false);
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });
  expect(app.shows("id:achievement-detail-backdrop")).toBe(false);
}, 60000);

windowsTest("saves and clears manual achievement progress by UID without authorization", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await createUidSpace(app, "123450017");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450017");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  expect(achievementChecked(app, 80001)).toBe(true);
  await app.press("id:achievement-row-80001");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-source >> text:UIAF 导入")).toBe(true);
  expect(
    app.shows("id:achievement-detail-completion-time >> text:2020-09-25 00:00:00 (UTC+8)"),
  ).toBe(true);
  await app.press("id:achievement-detail-close");
  await app.waitFor("id:achievement-detail-drawer", { state: "gone" });

  await app.press("取消完成：风与异乡人");
  await app.waitUntil(() => !achievementChecked(app, 80001));
  await app.press("标记完成：风与异乡人");
  await app.waitUntil(() => achievementChecked(app, 80001));
  await app.press("id:achievement-row-80001");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-source >> text:手动标记")).toBe(true);
  expect(app.shows("id:achievement-detail-completion-time >> text:完成时间未知")).toBe(true);
  await app.press("id:achievement-detail-close");

  await createUidSpace(app, "123450117");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450117");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.type("achievement-search", "风与异乡人");
  expect(achievementChecked(app, 80001)).toBe(true);
  await app.press("id:achievement-row-80001");
  expect(app.shows("id:achievement-detail-source >> text:UIAF 导入")).toBe(true);
  await app.press("id:achievement-detail-close");

  await switchUidSpace(app, "123450017");
  await app.press("id:nav-achievements");
  await app.type("achievement-search", "风与异乡人");
  expect(achievementChecked(app, 80001)).toBe(true);
  await app.press("id:achievement-row-80001");
  expect(app.shows("id:achievement-detail-source >> text:手动标记")).toBe(true);
  await app.press("id:achievement-detail-close");

  await deleteUidHistoryOnAccount(app, "123450017");
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  await switchUidSpace(app, "123450117");
  await app.press("id:nav-achievements");
  await app.type("achievement-search", "风与异乡人");
  expect(achievementChecked(app, 80001)).toBe(true);
  await app.press("id:achievement-row-80001");
  expect(app.shows("id:achievement-detail-source >> text:UIAF 导入")).toBe(true);
  await app.press("id:achievement-detail-close");
}, 60000);

windowsTest("browses the achievement catalog by name, description, ID, version, sort and completion", async () => {
  const app = await open(".", { width: 1100, height: 900 });
  await createUidSpace(app, "123450217");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450217");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });

  await app.press("下一页");
  expect(
    app.texts().some((line) => /^已完成 1 项 · 共 1923 项 · 第 2\/\d+ 页$/.test(line)),
  ).toBe(true);
  expect(app.shows("id:achievement-pager-page-1")).toBe(true);
  expect(app.shows("id:achievement-pager-page-10")).toBe(false);
  expect(app.accessibility("id:achievement-pager-page-2")?.current).toBe("page");
  await app.press("id:achievement-pager-page-5");
  expect(
    app.texts().some((line) => /^已完成 1 项 · 共 1923 项 · 第 5\/\d+ 页$/.test(line)),
  ).toBe(true);
  expect(app.accessibility("id:achievement-pager-page-5")?.current).toBe("page");
  await app.press("id:achievement-pager-page-1");
  expect(
    app.texts().some((line) => /^已完成 1 项 · 共 1923 项 · 第 1\/\d+ 页$/.test(line)),
  ).toBe(true);
  const firstRow = app.layout("id:achievement-row-80001");
  const listPager = app.layout("id:achievement-pager");
  expect(firstRow).toBeDefined();
  expect(listPager).toBeDefined();
  expect((listPager?.y ?? 0)).toBeGreaterThan(firstRow?.y ?? 0);

  await app.type("achievement-search", "寒冬的冒险家");
  expect(app.shows("id:achievement-row-86102 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(app.shows("id:achievement-row-86102 >> text:v7.2")).toBe(true);
  expect(app.shows("id:achievement-row-86103 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(app.shows("id:achievement-row-86104 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(app.texts().some((line) => line.includes("完成3个大世界限时挑战"))).toBe(true);
  await app.clear("achievement-search");
  await app.type("achievement-search", "86102");
  expect(app.texts()).toContain("已完成 0 项 · 共 1 项 · 第 1/1 页");
  expect(app.shows("id:achievement-row-86102 >> text:寒冬的冒险家·其二")).toBe(true);
  await app.press("id:achievement-row-86102");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 1 阶段")).toBe(true);
  await app.press("id:achievement-detail-close");
  await app.clear("achievement-search");
  await app.type("achievement-search", "完成7个大世界限时挑战");
  await app.press("id:achievement-version-select");
  await app.press("id:achievement-version-select-7.2");
  expect(app.shows("id:achievement-row-86103 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(app.shows("id:achievement-row-86102")).toBe(false);
  await app.press("id:achievement-sort-select");
  await app.press("id:achievement-sort-select-rewardDesc");
  expect(app.shows("id:achievement-sort-select >> text:原石从高到低")).toBe(true);
  await app.press("id:achievement-sort-select");
  await app.press("id:achievement-sort-select-versionDesc");
  expect(app.shows("id:achievement-sort-select >> text:版本从新到旧")).toBe(true);
  await app.press("id:achievement-status-filter-complete");
  expect(app.texts()).toContain("未找到匹配的成就");
  await app.press("id:achievement-status-filter-incomplete");
  await app.press("标记完成：寒冬的冒险家·其二 · 第 2 阶段");
  await app.waitUntil(() => app.shows("id:achievement-empty-results"));
  await app.press("id:achievement-status-filter-complete");
  expect(app.shows("id:achievement-row-86103 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(achievementChecked(app, 86103)).toBe(true);
  await app.clear("achievement-search");
  await app.type("achievement-search", "寒冬的冒险家");
  expect(app.texts()).toContain("已完成 2 项 · 共 2 项 · 第 1/1 页");
  expect(app.shows("id:achievement-row-86102 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(app.shows("id:achievement-row-86103 >> text:寒冬的冒险家·其二")).toBe(true);
  expect(achievementChecked(app, 86102)).toBe(true);
  expect(app.shows("id:achievement-row-86104")).toBe(false);
  expect(app.shows("id:achievement-reset-filters")).toBe(true);
  await app.press("id:achievement-reset-filters");
  await app.waitUntil(() => app.shows("id:achievement-reset-filters") === false);
  expect(app.shows("id:achievement-status-filter-all")).toBe(true);
  expect(app.shows("id:achievement-sort-select >> text:默认目录序")).toBe(true);
  expect(app.shows("id:achievement-version-select >> text:全部版本 (53)")).toBe(true);
}, 60000);

windowsTest("filters structured commission tasks, stacks hidden and version filters, and resets in one step", async () => {
  const app = await open(".", { width: 1200, height: 900 });
  await createUidSpace(app, "123450617");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450617");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });

  await app.press("id:achievement-commission-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 81 项")).toBe(true);
  expect(app.accessibility("id:achievement-filtered-remaining")?.name).toBe("原石 405");
  expect(app.shows("id:achievement-reset-filters")).toBe(true);
  await app.type("achievement-search", "委托");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.shows("id:achievement-row-84503 >> text:追求极致")).toBe(true);
  expect(app.shows("id:achievement-row-commission-84503 >> text:委托任务")).toBe(true);
  for (const falsePositive of [80126, 80141, 80159, 81213, 84015]) {
    expect(app.shows(`id:achievement-row-${falsePositive}`)).toBe(false);
  }
  await app.press("id:achievement-row-84503");
  await app.waitFor("id:achievement-detail-drawer");
  expect(app.shows("id:achievement-detail-commission >> text:委托任务")).toBe(true);
  await app.press("id:achievement-detail-close");

  await app.press("id:achievement-hide-filter");
  expect(app.texts()).toContain("未找到匹配的成就");
  expect(app.shows("id:achievement-clear-filters")).toBe(true);
  await app.press("id:achievement-reset-filters");
  await app.waitUntil(() => app.shows("id:achievement-reset-filters") === false);
  expect(app.accessibility("id:achievement-commission-filter")?.selected).toBe(false);
  expect(app.accessibility("id:achievement-hide-filter")?.selected).toBe(false);
  expect(app.shows("id:achievement-list-summary >> text:显示 1923 项")).toBe(true);

  await selectAchievementCollection(app, 17, "心跳的记忆");
  await app.press("id:achievement-hide-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 38 项")).toBe(true);
  await app.press("id:achievement-version-select");
  await app.press("id:achievement-version-select-1.4");
  expect(app.shows("id:achievement-list-summary >> text:显示 8 项")).toBe(true);
  await app.type("achievement-search", "辣椒");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.shows("id:achievement-row-84107 >> text:辣椒英雄")).toBe(true);
  expect(app.shows("id:achievement-row-hidden-84107 >> text:隐藏")).toBe(true);
  expect(app.shows("id:achievement-row-commission-84107")).toBe(false);
  await app.press("标记完成：辣椒英雄");
  await app.waitUntil(() => achievementChecked(app, 84107));
  expect(app.shows("id:achievement-row-84107 >> text:来源：手动标记 · 完成时间未知")).toBe(true);
  await app.press("id:achievement-row-84107");
  expect(app.shows("id:achievement-detail-source >> text:手动标记")).toBe(true);
  await app.press("id:achievement-detail-close");
  await app.press("id:achievement-status-filter-complete");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  await app.clear("achievement-search");
  expect(app.shows("id:achievement-list-summary >> text:显示 1 项")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("慧眼识妖！");
  await app.press("id:achievement-status-filter-incomplete");
  expect(app.shows("id:achievement-list-summary >> text:显示 7 项")).toBe(true);
  expect(app.shows("id:achievement-row-84107")).toBe(false);
  await app.press("id:achievement-reset-filters");
  expect(app.shows("id:achievement-list-summary >> text:显示 57 项")).toBe(true);
  expect(app.shows("id:achievement-collection-17 >> text:心跳的记忆")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
}, 60000);

windowsTest("progressive achievement stages expand, collapse, cascade and persist across restarts", async () => {
  const app = await open(".", { width: 1200, height: 1000 });
  await createUidSpace(app, "123450717");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450717");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.type("achievement-search", "寒冬的冒险家·其二");

  expect(app.shows("id:achievement-row-86102")).toBe(true);
  expect(app.shows("id:achievement-row-86103")).toBe(true);
  expect(app.shows("id:achievement-row-86104")).toBe(true);
  expect(app.shows("id:achievement-group-86102")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-1 >> text:I")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-2 >> text:II")).toBe(true);
  expect(app.shows("id:achievement-stage-pill-86102-3 >> text:III")).toBe(true);
  expect(app.accessibility("id:achievement-group-reward-86102")?.name).toBe("原石 35");
  expect(achievementChecked(app, 86102)).toBe(false);
  expect(app.accessibility("id:achievement-group-toggle-86102")?.checked).toBe("false");

  await app.press("标记完成：寒冬的冒险家·其二 · 第 2 阶段");
  await app.waitUntil(() => achievementChecked(app, 86103));
  expect(achievementChecked(app, 86102)).toBe(true);
  expect(achievementChecked(app, 86104)).toBe(false);
  expect(app.accessibility("id:achievement-group-toggle-86102")?.checked).toBe("mixed");

  await app.press("id:achievement-row-86102");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 1 阶段")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86102")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86103")).toBe(true);
  expect(app.shows("id:achievement-detail-stage-86104")).toBe(true);
  await app.press("id:achievement-detail-stage-86104");
  expect(app.shows("id:achievement-detail-drawer >> text:寒冬的冒险家·其二 · 第 3 阶段")).toBe(true);
  expect(app.shows("id:achievement-detail-source >> text:未完成")).toBe(true);
  await app.press("id:achievement-detail-close");

  await app.press("标记整组完成：寒冬的冒险家·其二");
  await app.waitUntil(
    () => app.accessibility("id:achievement-group-toggle-86102")?.checked === "true",
  );
  expect(app.shows("id:achievement-row-86102")).toBe(false);
  expect(app.shows("id:achievement-row-86104")).toBe(false);
  await app.press("id:achievement-group-expand-86102");
  expect(app.shows("id:achievement-row-86104")).toBe(true);
  await app.press("id:achievement-group-expand-86102");
  expect(app.shows("id:achievement-row-86104")).toBe(false);
  await app.press("id:achievement-group-expand-86102");
  await app.press("取消完成：寒冬的冒险家·其二 · 第 1 阶段");
  await app.waitUntil(
    () => app.accessibility("id:achievement-group-toggle-86102")?.checked === "false",
  );
  expect(achievementChecked(app, 86102)).toBe(false);
  expect(achievementChecked(app, 86103)).toBe(false);
  expect(achievementChecked(app, 86104)).toBe(false);

  await app.press("标记整组完成：寒冬的冒险家·其二");
  await app.waitUntil(
    () => app.accessibility("id:achievement-group-toggle-86102")?.checked === "true",
  );
  const reopened = await open(".", { width: 1200, height: 1000 });
  await reopened.press("id:nav-achievements");
  await reopened.type("achievement-search", "寒冬的冒险家·其二");
  expect(reopened.shows("id:achievement-row-86104")).toBe(false);
  expect(reopened.accessibility("id:achievement-group-toggle-86102")?.checked).toBe("true");
  await reopened.press("id:achievement-group-expand-86102");
  expect(reopened.shows("id:achievement-row-86104")).toBe(true);
  expect(achievementChecked(reopened, 86104)).toBe(true);
}, 60000);

windowsTest("confirms achievement collection batch toggles with keyboard, filters, export and restart", async () => {
  const app = await open(".", { width: 1200, height: 1000 });
  await createUidSpace(app, "123450318");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450318");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });

  await selectAchievementCollection(app, 17, "心跳的记忆");
  expect(app.texts()).toContain("心跳的记忆");
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 0 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:共 57 项 · 0%")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:0/38")).toBe(true);
  await app.press("id:achievement-hide-filter");
  expect(app.shows("id:achievement-list-summary >> text:显示 38 项")).toBe(true);
  await app.type("achievement-search", "辣椒");
  await app.press("标记完成：辣椒英雄");
  await app.waitUntil(() => achievementChecked(app, 84107));
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:1/38")).toBe(true);
  await app.clear("achievement-search");

  await app.press("全选本合辑");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);
  expect(app.texts()).toContain("全选本合辑？");
  expect(
    app.texts().some((text) =>
      text.startsWith("UID 123450318 · 合辑「心跳的记忆」将变更 56 项成就。"),
    ),
  ).toBe(true);

  // Default focus stays on Cancel: Enter closes without writing, then restores trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  // Escape closes without writing and restores focus.
  await app.keyboard.press("escape");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  await app.press("id:achievement-batch-cancel");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(
    () => app.shows("id:achievement-kpi-progress >> text:已完成 57 项") === true,
  );
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.shows("id:achievement-kpi-progress >> text:共 57 项 · 100%")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:38/38")).toBe(true);
  expect(app.shows("id:achievement-collection-17-complete")).toBe(true);
  expect(app.texts()).toContain("取消全选本合辑");
  expect(app.shows("id:achievement-list-summary >> text:显示 38 项")).toBe(true);
  await app.type("achievement-search", "辣椒");
  expect(achievementChecked(app, 84107)).toBe(true);
  await app.clear("achievement-search");

  await app.press("导出 UIAF");
  const exportLine = await readReceiptLine(app, "UID 123450318 的 UIAF 已导出：");
  const exportPath = exportLine.split("已导出：")[1] ?? "";
  expect(exportPath).not.toBe("");

  // Cancelling the whole collection still targets all 57 items, not the 38 filtered rows.
  await app.press("id:achievement-status-filter-incomplete");
  expect(app.texts()).toContain("未找到匹配的成就");
  await app.press("取消全选本合辑");
  expect(app.texts()).toContain("取消全选本合辑？");
  expect(
    app.texts().some((text) =>
      text.startsWith("UID 123450318 · 合辑「心跳的记忆」将变更 57 项成就。"),
    ),
  ).toBe(true);
  await app.press("id:achievement-batch-confirm");
  await app.waitUntil(
    () => app.shows("id:achievement-kpi-progress >> text:已完成 0 项") === true,
  );
  expect(app.shows("id:achievement-kpi-progress >> text:共 57 项 · 0%")).toBe(true);
  expect(app.shows("id:achievement-kpi-hidden >> text:0/38")).toBe(true);
  expect(app.shows("id:achievement-collection-17-complete")).toBe(false);
  expect(app.texts()).toContain("全选本合辑");
  expect(app.shows("id:achievement-list-summary >> text:显示 38 项")).toBe(true);

  const cancelled = await open(".", { width: 1200, height: 1000 });
  await cancelled.press("id:nav-achievements");
  await selectAchievementCollection(cancelled, 17, "心跳的记忆");
  expect(cancelled.shows("id:achievement-kpi-progress >> text:共 57 项 · 0%")).toBe(true);
  expect(cancelled.texts()).toContain("全选本合辑");

  // Importing the exported UIAF now always goes through the safety confirmation.
  await startAchievementImport(cancelled, exportPath);
  expect(cancelled.shows("id:uiaf-import-dialog")).toBe(true);
  expect(cancelled.texts()).toContain("导入至 UID 123450318");
  expect(cancelled.shows("id:uiaf-import-added >> text:0")).toBe(true);
  expect(cancelled.shows("id:uiaf-import-updated >> text:57")).toBe(true);
  expect(cancelled.texts()).toContain("导入前会自动备份 UID 123450318 的当前成就进度。");
  await cancelled.press("id:uiaf-import-confirm");
  await cancelled.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(cancelled, "已导入 UID 123450318 的成就进度。导入前备份：");
  expect(cancelled.shows("id:achievement-kpi-progress >> text:共 57 项 · 100%")).toBe(true);
  expect(cancelled.shows("id:achievement-collection-17-complete")).toBe(true);
  expect(cancelled.texts()).toContain("取消全选本合辑");

  const completed = await open(".", { width: 1200, height: 1000 });
  await completed.press("id:nav-achievements");
  await selectAchievementCollection(completed, 17, "心跳的记忆");
  expect(completed.shows("id:achievement-kpi-progress >> text:共 57 项 · 100%")).toBe(true);
  expect(completed.texts()).toContain("取消全选本合辑");

  await selectAchievementCollection(completed, 2, "冒险手艺");
  expect(completed.texts()).toContain("冒险手艺");
  expect(completed.shows("id:achievement-kpi-progress >> text:已完成 0 项")).toBe(true);
  expect(completed.shows("id:achievement-kpi-progress >> text:共 7 项 · 0%")).toBe(true);
  await completed.press("全选本合辑");
  expect(
    completed.texts().some((text) =>
      text.startsWith("UID 123450318 · 合辑「冒险手艺」将变更 7 项成就。"),
    ),
  ).toBe(true);
  await completed.press("id:achievement-batch-confirm");
  await completed.waitUntil(
    () => completed.shows("id:achievement-kpi-progress >> text:已完成 7 项") === true,
  );
  expect(completed.shows("id:achievement-collection-2-complete")).toBe(true);
  expect(completed.shows("id:achievement-group-80008")).toBe(true);
  expect(completed.shows("id:achievement-row-80010")).toBe(false);
  await completed.press("id:achievement-group-expand-80008");
  expect(completed.shows("id:achievement-row-80010")).toBe(true);
  expect(achievementChecked(completed, 80010)).toBe(true);
}, 60000);

windowsTest("switches achievement collections from the narrow selector bar", async () => {
  const app = await open(".", { width: 480, height: 640 });
  await createUidSpace(app, "123450418");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450418");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  expect(app.shows("id:achievement-collection-switch")).toBe(true);
  expect(app.shows("id:achievement-collection-sidebar")).toBe(false);
  expect(app.viewStyle("id:achievement-collection-switch")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.viewStyle("id:achievement-collection-switch-toggle")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.texts()).toContain("当前合辑 · 全部成就");
  await app.press("id:achievement-collection-switch-toggle");
  await app.press("id:achievement-collection-1");
  expect(app.texts()).toContain("当前合辑 · 尘世巡游·第一辑");
  expect(app.texts().some((line) => line.includes("尘世巡游·第一辑"))).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:已完成 1 项")).toBe(true);
  expect(app.shows("id:achievement-kpi-progress >> text:共 6 项 · 16%")).toBe(true);
  expect(app.shows("id:achievement-collection-reward >> text:成就·游遍")).toBe(true);
}, 60000);

windowsTest("guides a UIAF whose declared UID is absent and imports once it exists", async () => {
  const app = await open(".", { width: 1100, height: 900 });
  await createUidSpace(app, "123450519");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1-unknown-uid.json");
  expect(app.texts()).toContain("文件声明的 UID 为 999999999，请先在账号管理中创建该 UID");
  expect(app.texts()).not.toContain("数据空间");
  expect(app.shows("id:uiaf-import-open-account")).toBe(true);
  expect(app.accessibility("id:uiaf-import-confirm")?.disabled).toBe(true);
  await app.press("id:uiaf-import-cancel");
  expect(app.shows("id:uiaf-import-dialog")).toBe(false);
  await openReceipts(app);
  expect(app.texts().join("\n")).not.toContain("导入前备份：");
  await closeReceipts(app);

  await createUidSpace(app, "999999999");
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);
  await startAchievementImport(app, "tests/data/uiaf-v1.1-unknown-uid.json");
  expect(app.texts()).toContain("导入至 UID 999999999");
  expect(app.shows("id:uiaf-import-added >> text:1")).toBe(true);
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "已导入 UID 999999999 的成就进度。导入前备份：");
  expect(achievementChecked(app, 80001)).toBe(true);
}, 60000);

windowsTest("backups then imports UIAF through the safety dialog and selects a UID only when needed", async () => {
  const app = await open(".", { width: 1200, height: 1000 });
  await createUidSpace(app, "123450018");
  await createUidSpace(app, "123450019");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  expect(findAccessibilityNode(app, ALERT_DIALOG_ROLE, "导入 UIAF")?.role).toBe(ALERT_DIALOG_ROLE);
  expect(findAccessibilityNode(app, "header", "导入 UIAF")?.level).toBe(2);
  expect(app.texts()).toContain("文件未声明 UID，请选择导入目标");
  expect(app.accessibility("id:uiaf-import-confirm")?.disabled).toBe(true);
  expect(app.accessibility("id:achievement-import-target-123450018")?.role).toBe("button");
  await app.press("id:achievement-import-target-123450018");
  expect(app.texts()).toContain("导入至 UID 123450018");
  expect(app.shows("id:uiaf-import-added >> text:2")).toBe(true);
  expect(app.shows("id:uiaf-import-updated >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-conflicts >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-unchanged >> text:0")).toBe(true);
  expect(app.texts()).toContain("导入前会自动备份 UID 123450018 的当前成就进度。");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(
    app,
    "已导入 UID 123450018 的成就进度。导入前备份：",
  );
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);

  await switchUidSpace(app, "123450018");
  await app.press("id:nav-achievements");
  expect(app.shows("id:achievement-row-80001 >> text:风与异乡人")).toBe(true);
  expect(achievementChecked(app, 80001)).toBe(true);
  expect(app.shows("id:achievement-row-80001 >> text:来源：UIAF 导入 · 2020-09-25 00:00:00 (UTC+8)")).toBe(true);
  expect(app.shows("id:achievement-row-80002 >> text:千嶂万仞")).toBe(true);
  expect(achievementChecked(app, 80002)).toBe(false);
  await app.press("id:achievement-row-80002");
  expect(app.shows("id:achievement-detail-progress >> text:进度 30")).toBe(true);
  await app.press("id:achievement-detail-close");

  await clearReceipts(app);
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450018");
  expect(app.shows("id:uiaf-import-added >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-updated >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-conflicts >> text:0")).toBe(true);
  expect(app.shows("id:uiaf-import-unchanged >> text:2")).toBe(true);
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "导入至 UID 123450018：新增 0，更新 0，无变化 2");
  await expectReceiptContains(app, "重复 2，冲突 0（冲突按状态、进度与完成时间自动合并）");
  await openReceipts(app);
  expect(app.texts().join("\n")).not.toContain("导入前备份：");
  await closeReceipts(app);

  await startAchievementImport(app, "tests/data/uiaf-v1.1-overlap.json");
  expect(app.texts()).toContain("导入至 UID 123450018");
  expect(app.shows("id:uiaf-import-added >> text:1")).toBe(true);
  expect(app.shows("id:uiaf-import-updated >> text:1")).toBe(true);
  expect(app.shows("id:uiaf-import-conflicts >> text:1")).toBe(true);
  expect(app.shows("id:uiaf-import-unchanged >> text:1")).toBe(true);
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(app, "已导入 UID 123450018 的成就进度。导入前备份：");
  await expectReceiptContains(app, "导入至 UID 123450018：新增 1，更新 1，无变化 1");
  expect(achievementChecked(app, 80001)).toBe(true);
  await app.press("id:achievement-row-80001");
  expect(app.shows("id:achievement-detail-progress >> text:进度 40")).toBe(true);
  expect(
    app.shows("id:achievement-detail-completion-time >> text:2020-09-24 00:00:00 (UTC+8)"),
  ).toBe(true);
  expect(app.shows("id:achievement-detail-source >> text:UIAF 导入")).toBe(true);
  await app.press("id:achievement-detail-close");
  await app.press("标记完成：千嶂万仞");
  await app.waitUntil(() => achievementChecked(app, 80002));
  await app.press("取消完成：千嶂万仞");
  await app.waitUntil(() => !achievementChecked(app, 80002));
  await app.press("id:achievement-row-80002");
  expect(app.shows("id:achievement-detail-progress >> text:进度 30")).toBe(true);
  await app.press("id:achievement-detail-close");

  const reopened = await open(".", { width: 1200, height: 1000 });
  await reopened.press("id:nav-achievements");
  expect(reopened.shows("id:achievement-row-80001 >> text:来源：UIAF 导入 · 2020-09-24 00:00:00 (UTC+8)")).toBe(true);
  await reopened.press("id:achievement-collection-outside");
  expect(reopened.shows("id:achievement-row-999999 >> text:未识别的成就")).toBe(true);
  expect(achievementChecked(reopened, 999999)).toBe(true);
  await reopened.press("id:achievement-row-999999");
  expect(reopened.shows("id:achievement-detail-progress >> text:进度 2")).toBe(true);
  expect(reopened.shows("id:achievement-detail-completion-time >> text:完成时间未知")).toBe(true);
  expect(reopened.shows("id:achievement-detail-source >> text:UIAF 导入")).toBe(true);
  await reopened.press("id:achievement-detail-close");
  await reopened.press("导出 UIAF");
  const exportPrefix = "UID 123450018 的 UIAF 已导出：";
  const exported = await readReceiptLine(reopened, exportPrefix);
  const exportPath = exported.slice(exportPrefix.length);
  expect(exportPath).not.toBe("");
  await startAchievementImport(reopened, exportPath);
  expect(reopened.texts()).toContain("导入至 UID 123450018");
  expect(reopened.shows("id:uiaf-import-added >> text:0")).toBe(true);
  await reopened.press("id:uiaf-import-confirm");
  await reopened.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await expectReceiptContains(reopened, "重复 3，冲突 0（冲突按状态、进度与完成时间自动合并）");
  await openReceipts(reopened);
  expect(reopened.texts().join("\n")).not.toContain("预览导入");
  await closeReceipts(reopened);
}, 120000);
