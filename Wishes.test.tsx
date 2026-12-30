// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT } from "./ui/design/tokens";
import { accessibilityNodes, findAccessibilityNode, openPluginInjection, readReceiptLine, openWishImport, countsText, startUigfImport, confirmUigfImport, createUidSpace, switchUidSpace, deleteUidHistoryOnAccount, achievementChecked, startAchievementImport } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("analyzes wish pools, reorderable overview, persistent detail table and UIGF imports", async () => {
  const star = "\u2605";
  const app = await open(".", { width: 1200, height: 1500, colorScheme: "light" });

  await createUidSpace(app, "123450542");
  await createUidSpace(app, "123450541");

  // Empty UID: one centered guided empty state, header actions stay hidden.
  await app.press("id:nav-wishes");
  await app.waitFor("id:wishes-empty-state");
  expect(app.texts()).toContain("UID 123450541 暂无祈愿记录");
  expect(app.texts()).toContain("导入 UIGF 记录");
  expect(app.shows("id:wish-import-open")).toBe(false);
  expect(app.shows("id:wish-export-open")).toBe(false);
  expect(app.shows("id:wish-more-open")).toBe(false);
  expect(app.shows("id:wish-overview")).toBe(false);
  for (const card of [
    "wish-pool-standard",
    "wish-pool-character",
    "wish-pool-weapon",
    "wish-pool-chronicled",
  ]) {
    expect(app.shows(`id:${card}`)).toBe(false);
  }

  // Importing now always lands on the 3-cell incremental confirmation dialog.
  await openWishImport(app);
  expect(app.shows("id:uigf-file-label >> text:UIGF 文件路径")).toBe(true);
  expect(app.shows("id:uigf-file-field >> label:UIGF 文件路径")).toBe(true);
  await app.clear("uigf-file");
  await app.type("uigf-file", "tests/data/uigf-v4.0-initial.json");
  await app.press("id:wish-import-start");
  await app.waitFor("id:wish-import-dialog");
  expect(app.texts()).toContain("确认导入 UIGF 祈愿记录");
  expect(app.texts()).toContain("新增");
  expect(app.texts()).toContain("重复");
  expect(app.texts()).toContain("冲突");
  expect(countsText(app)).toEqual(["新增", "11", "重复", "0", "冲突", "0"]);
  await confirmUigfImport(app);
  const directLine = await readReceiptLine(app, "已导入 UID 123450541 的祈愿记录：新增 11，重复 0，冲突 0");
  expect(directLine).toContain("导入前备份：");
  const backupPath = directLine.split("导入前备份：")[1] ?? "";
  expect(backupPath).not.toBe("");
  expect(app.shows("id:wish-import-dialog")).toBe(false);
  expect(app.shows("id:wish-import-panel")).toBe(false);

  expect(app.texts()).toContain("祈愿统计 · 共 11 抽");
  expect(app.shows("id:wish-import-open")).toBe(true);
  expect(app.shows("id:wish-export-open")).toBe(true);
  expect(app.shows("id:wish-more-open")).toBe(true);
  expect(app.shows("id:wish-detail-card")).toBe(true);
  expect(app.shows("id:wish-detail-toggle")).toBe(false);
  const wishTable = findAccessibilityNode(app, "table", "抽卡明细");
  expect(wishTable).toBeDefined();
  const wishTableNodes = accessibilityNodes(wishTable ?? null);
  for (const column of ["物品", "所属卡池", "类型", "星级", "当次水位", "祈愿时间"]) {
    expect(
      wishTableNodes.some(
        (node) => node.role === "columnheader" && node.name === column,
      ),
    ).toBe(true);
  }
  expect(app.shows("id:wish-search-label")).toBe(false);
  expect(app.shows("id:wish-search-field >> label:搜索角色或武器名")).toBe(true);
  expect(app.shows("id:wish-search")).toBe(true);
  expect(app.shows("text:搜索角色或武器名…")).toBe(true);
  expect(app.texts()).toContain("共 11 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-1002 >> text:神里绫华")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:角色池")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:角色")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:5 星")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("暂无对应资料");
  expect(app.texts().join("\n")).not.toContain("查看资料");

  // Whole detail rows open the game library and keep their selected surface.
  await app.scroll("id:wishes-page-scroll", 900);
  await app.press("id:wish-detail-row-1002");
  expect(app.shows("id:encyclopedia-detail-characters-kamisatoayaka")).toBe(true);
  expect(app.texts().join("\n")).toContain("角色 神里绫华");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:祈愿分析")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:≥2/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-1001 >> text:—")).toBe(true);
  expect(app.shows("id:wish-detail-row-1003 >> text:≥3/10")).toBe(true);
  expect(app.shows("id:wish-detail-row-1004 >> text:2/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-3001 >> text:≥1/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-3002 >> text:?")).toBe(true);
  expect(
    app.viewStyle("id:wish-detail-row-1002")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.navActiveBg.toLowerCase()}ff`);

  // Filters preserve their state across a round trip into the game library.
  await app.press("id:wish-filter-pool-character");
  expect(app.texts()).toContain("共 5 条 · 第 1/1 页 · 时间 UTC+8");
  expect(
    app.viewStyle("id:wish-pool-character")?.borderColors?.[0]?.toLowerCase(),
  ).toBe(`${LIGHT.accent.toLowerCase()}ff`);
  await app.press("id:wish-detail-row-1002");
  expect(app.shows("id:encyclopedia-detail-characters-kamisatoayaka")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  expect(app.texts()).toContain("共 5 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-pool-all");
  expect(app.texts()).toContain("共 11 条 · 第 1/1 页 · 时间 UTC+8");

  // Search, star filters and clear filters drive the persistent table.
  await app.press("id:wish-filter-rarity-5");
  expect(app.texts()).toContain("共 3 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-rarity-all");
  await app.type("wish-search", "神里");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-1002 >> text:神里绫华")).toBe(true);
  await app.press("id:wish-filter-clear");
  expect(app.texts()).toContain("共 11 条 · 第 1/1 页 · 时间 UTC+8");

  // Pool cards keep four statistics rows visible and expose character small pity.
  expect(app.shows("id:wish-pool-chronicled >> text:集录与溯光祈愿")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:5 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character-stats")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:起止日期：2025-10-01")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:5 星 平均 / UP")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2.0 / UP - (0)")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:5 星 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2 [40.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:4 星 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:1 [20.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:3 星 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2 [40.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character-small-pity")).toBe(true);
  expect(app.texts().some((text) => text.includes("小保底不歪率"))).toBe(true);
  expect(app.texts().some((text) => text.includes("当前大保底"))).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:2 抽")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:距上次五星未知（80 抽上限）· 缺少五星记录 · 已导入末尾至少 2 抽未出五星")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:暂无 5" + star + " 记录")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:歪")).toBe(true);
  expect(app.count("id:wish-pool-character >> text:歪")).toBe(2);
  expect(app.shows("id:wish-pool-character >> text:up!")).toBe(false);
  expect(app.shows("id:wish-pool-chronicled >> text:迪卢克")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:起止日期：2025-10-03 · 星级未知 1 [33.33%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:4" + star + " 2/10")).toBe(true);

  // The flat 5-star / 4-star switch updates both the pity bar and the record rows.
  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-pool-character >> text:距上次四星：2 / 10 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:诺艾尔")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:刻晴")).toBe(false);
  await app.press("wish-pool-character-five-star");
  expect(app.shows("id:wish-pool-character >> text:歪")).toBe(true);
  await app.press("wish-pool-chronicled-four-star");
  expect(app.shows("id:wish-pool-chronicled >> text:暂无 4" + star + " 记录")).toBe(true);

  // The backup file imports cleanly and shows zero incremental counts.
  await startUigfImport(app, backupPath);
  await app.waitFor("id:wish-import-dialog");
  expect(countsText(app)).toEqual(["新增", "0", "重复", "0", "冲突", "0"]);
  expect(app.texts().some((t) => t.includes("没有可导入的新增记录"))).toBe(true);
  await app.press("id:wish-import-dialog-cancel");
  await app.waitFor("id:wish-import-dialog", { state: "gone" });
  await readReceiptLine(app, "已取消 UIGF 导入，本机祈愿记录未变更");

  // Multi-group file: ownership selection + 3-cell counts + backup confirm.
  await startUigfImport(app, "tests/data/uigf-v4.1-multi.json");
  await app.waitFor("id:wish-import-dialog");
  expect(app.texts()).toContain("已跳过其他游戏数据：崩坏：星穹铁道、绝区零");
  expect(app.texts()).toContain("目标 UID：123450541");
  expect(countsText(app)).toEqual(["新增", "2", "重复", "1", "冲突", "1"]);
  expect(app.texts()).toContain("冲突记录将跳过，已保存记录会保留");
  await confirmUigfImport(app);
  await readReceiptLine(app, "已导入 UID 123450541 的祈愿记录：新增 2，重复 1，冲突 1");
  expect(app.texts()).toContain("祈愿统计 · 共 13 抽");
  expect(app.shows("id:wish-pool-character >> text:6 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:温迪")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:天空之翼")).toBe(true);
  expect(app.shows("id:wish-detail-row-2003 >> text:武器池")).toBe(true);

  // Unrecognized group: choose a target UID explicitly, then backup and write.
  await startUigfImport(app, "tests/data/uigf-v4.1-multi.json");
  await app.waitFor("id:wish-import-dialog");
  await app.press("记录组 2（UID 无法识别 · 2 条）");
  expect(app.texts()).toContain("文件 UID 无法识别，请明确选择导入目标");
  await app.press("导入至 UID 123450542");
  expect(app.texts()).toContain("已选目标 UID 123450542");
  expect(countsText(app)).toEqual(["新增", "2", "重复", "0", "冲突", "0"]);
  await confirmUigfImport(app);
  await readReceiptLine(app, "已导入 UID 123450542 的祈愿记录：新增 2，重复 0，冲突 0");

  // Esc closes the import dialog without writing.
  await startUigfImport(app, "tests/data/uigf-v4.1-multi.json");
  await app.waitFor("id:wish-import-dialog");
  await app.keyboard.press("escape");
  expect(app.shows("id:wish-import-dialog")).toBe(false);
  await readReceiptLine(app, "已取消 UIGF 导入，本机祈愿记录未变更");
  expect(app.texts()).toContain("祈愿统计 · 共 13 抽");

  // The detail table filters by keyword, pool and rarity.
  await app.type("wish-search", "15501");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-2003 >> text:天空之翼")).toBe(true);
  await app.clear("wish-search");
  await app.type("wish-search", "1006");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-1006 >> text:温迪")).toBe(true);
  await app.clear("wish-search");
  expect(app.texts()).toContain("共 13 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-pool-weapon");
  expect(app.texts()).toContain("共 3 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-rarity-5");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-2003 >> text:天空之翼")).toBe(true);
  expect(app.shows("id:wish-detail-row-2001 >> text:西风剑")).toBe(false);
  await app.press("id:wish-filter-rarity-4");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-2001 >> text:西风剑")).toBe(true);
  await app.press("id:wish-filter-pool-all");
  await app.press("id:wish-filter-rarity-all");
  expect(app.texts()).toContain("共 13 条 · 第 1/1 页 · 时间 UTC+8");

  // Active pool filter is reset on UID switch.
  await app.press("id:wish-filter-pool-character");
  expect(app.texts()).toContain("共 6 条 · 第 1/1 页 · 时间 UTC+8");
  await switchUidSpace(app, "123450542");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  expect(app.texts()).toContain("祈愿统计 · 共 2 抽");
  expect(app.texts()).toContain("共 2 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-9002 >> text:匣里灭辰")).toBe(true);
  expect(app.shows("id:wish-detail-row-9001 >> text:胡桃")).toBe(true);
  expect(app.shows("id:wish-detail-row-9001 >> text:角色池")).toBe(true);
  expect(app.shows("id:wish-detail-row-9002 >> text:武器池")).toBe(true);
  expect(app.shows("id:wish-detail-row-9002 >> text:2025-10-06 08:01:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-9002 >> text:4 星")).toBe(true);
  expect(app.texts().some((text) => text.includes("天空之翼"))).toBe(false);

  // Reopen, verify persisted records, and round-trip UIGF export.
  const reopened = await open(".", { width: 1200, height: 1500 });
  await reopened.press("id:nav-wishes");
  await reopened.waitFor("id:wish-overview-grid");
  expect(reopened.texts()).toContain("祈愿统计 · 共 2 抽");
  expect(reopened.texts().some((text) => text.startsWith("UID 123450542"))).toBe(true);
  expect(reopened.shows("id:wish-export-menu")).toBe(false);
  await reopened.press("id:wish-export-open");
  await reopened.waitFor("id:wish-export-menu");
  expect(reopened.shows("id:wish-export-meta")).toBe(true);
  expect(reopened.texts()).toContain("UIGF v4.2 · 2 条");
  expect(reopened.shows("id:wish-export-cancel")).toBe(false);
  await reopened.keyboard.press("escape");
  await reopened.waitFor("id:wish-export-menu", { state: "gone" });
  await reopened.keyboard.press("enter");
  await reopened.waitFor("id:wish-export-menu");
  await reopened.wait(120);
  await reopened.keyboard.press("enter");
  await reopened.waitFor("id:wish-export-menu", { state: "gone" });
  const exportLine = await readReceiptLine(reopened, "UID 123450542 的祈愿记录已导出：");
  const exportPath = exportLine.split("已导出：")[1] ?? "";
  expect(exportPath).not.toBe("");

  await startUigfImport(reopened, exportPath);
  await reopened.waitFor("id:wish-import-dialog");
  expect(countsText(reopened)).toEqual(["新增", "0", "重复", "2", "冲突", "0"]);
  expect(reopened.texts().some((t) => t.includes("没有可导入的新增记录"))).toBe(true);
  expect(reopened.accessibility("id:wish-import-dialog-confirm")?.disabled).toBe(true);
  await reopened.press("id:wish-import-dialog-cancel");
  await reopened.waitFor("id:wish-import-dialog", { state: "gone" });

  await switchUidSpace(reopened, "123450541");
  await reopened.press("id:nav-wishes");
  await reopened.waitFor("id:wish-overview-grid");
  expect(reopened.texts()).toContain("祈愿统计 · 共 13 抽");
}, 120000);

windowsTest("shows fixed-height wish record viewports with 42px rows and full detail table", async () => {
  const star = "\u2605";
  const app = await open(".", { width: 1200, height: 1500 });

  await createUidSpace(app, "123450543");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wishes-empty-state");
  await startUigfImport(app, "tests/data/uigf-v4.2-pity-history.json");
  await app.waitFor("id:wish-import-dialog");
  expect(countsText(app)).toEqual(["新增", "30", "重复", "0", "冲突", "0"]);
  await confirmUigfImport(app);
  await readReceiptLine(app, "已导入 UID 123450543 的祈愿记录：新增 30，重复 0，冲突 0");

  const viewport = app.layout("id:wish-pool-character-progress");
  expect(viewport).toBeDefined();
  expect(Math.abs((viewport?.height ?? 0) - 468)).toBeLessThanOrEqual(1);
  expect(app.shows("id:wish-pool-character-progress-toggle")).toBe(false);
  expect(app.shows("id:wish-pool-character-progress >> text:" + "测试五星十")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress >> text:歪")).toBe(true);
  const row0 = app.layout("id:wish-progress-row-character-0");
  const row1 = app.layout("id:wish-progress-row-character-1");
  expect(row0?.height).toBe(42);
  expect(row1?.height).toBe(42);
  expect(Math.abs((row1?.y ?? 0) - ((row0?.y ?? 0) + (row0?.height ?? 0)) - 6)).toBeLessThanOrEqual(1);
  const icon0 = app.layout("id:wish-progress-icon-character-0");
  expect(icon0?.width).toBe(32);
  expect(icon0?.height).toBe(32);
  expect(app.shows("id:wish-progress-link-character-0")).toBe(false);

  expect(app.shows("id:wish-pool-character-stats")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:1.0 / UP - (0)")).toBe(true);
  expect(app.texts()).toContain("共 30 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-5001 >> text:测试五星一")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("暂无对应资料");
  expect(app.shows("id:wish-detail-row-5001 >> text:角色池")).toBe(true);

  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-pool-character-progress >> text:西风剑")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:距上次四星：0 / 10 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress-toggle")).toBe(false);
  expect(app.shows("id:wish-progress-row-character-19")).toBe(true);
  const fourViewport = app.layout("id:wish-pool-character-progress");
  expect(Math.abs((fourViewport?.height ?? 0) - 468)).toBeLessThanOrEqual(1);
  expect(app.shows("id:wish-pool-character >> text:4" + star + " 0/10")).toBe(false);
}, 60000);

windowsTest("paginates the wish detail table at fifty rows and shows UTC+8 times", async () => {
  const app = await open(".", { width: 1200, height: 1500 });

  await createUidSpace(app, "123450544");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wishes-empty-state");
  await startUigfImport(app, "tests/data/uigf-v4.2-detail-page.json");
  await app.waitFor("id:wish-import-dialog");
  expect(countsText(app)).toEqual(["新增", "55", "重复", "0", "冲突", "0"]);
  await confirmUigfImport(app);
  await readReceiptLine(app, "已导入 UID 123450544 的祈愿记录：新增 55，重复 0，冲突 0");

  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-55 >> text:诺艾尔")).toBe(true);
  expect(app.shows("id:wish-detail-row-50 >> text:10/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-55 >> text:2025-11-01 08:54:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-6 >> text:冷刃")).toBe(true);
  expect(app.shows("id:wish-detail-row-10 >> text:≥10/90")).toBe(true);

  await app.press("id:wish-filter-rarity-5");
  expect(app.texts()).toContain("共 5 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-rarity-all");
  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");

  await app.press("下一页");
  expect(app.texts()).toContain("共 55 条 · 第 2/2 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-5 >> text:诺艾尔")).toBe(true);
  expect(app.shows("id:wish-detail-row-1 >> text:冷刃")).toBe(true);
  expect(app.shows("id:wish-detail-row-55 >> text:诺艾尔")).toBe(false);
  expect(app.shows("id:wish-detail-row-1 >> text:2025-11-01 08:00:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-5 >> text:≥5/10")).toBe(true);
  expect(app.accessibility("id:wish-detail-pager-page-2")?.current).toBe("page");

  await app.press("id:wish-detail-pager-page-1");
  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");
  await app.press("id:wish-detail-pager-page-2");
  expect(app.texts()).toContain("共 55 条 · 第 2/2 页 · 时间 UTC+8");
  await app.press("上一页");
  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");

  await app.setViewport(480, 1000);
  await app.scroll("id:wish-detail-scroll", 600);
  expect(app.shows("id:wish-detail-row-55 >> text:诺艾尔")).toBe(true);
  await app.scroll("id:wish-detail-scroll", -600);
}, 60000);

windowsTest("keeps plugin injection state and Plugins folder independent of UID history deletion", async () => {
  const app = await open(".", { width: 1040, height: 800 });

  await app.press("id:nav-plugins");
  await openPluginInjection(app);
  await app.wait(300);
  await app.press("id:plugins-get");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"), { timeout: 15000 });
  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:已安装"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);
  let onColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  if (app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor !== onColor) {
    await app.press("id:plugin-toggle-FufuUnlockerIsland");
  }

  await createUidSpace(app, "123450631");
  await app.press("id:nav-achievements");
  await startAchievementImport(app, "tests/data/uiaf-v1.1.json");
  await app.press("id:achievement-import-target-123450631");
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
  await app.press("标记完成：千嶂万仞");
  await app.waitUntil(() => achievementChecked(app, 80002));

  // 关闭插件注入并删除该 UID 历史；插件安装与开关状态不随 UID 记录清理。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-FufuUnlockerIsland");
  await app.press("id:plugins-injection-switch");
  await app.waitUntil(() => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== onColor);
  const offColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(offColor).not.toBe(onColor);

  await deleteUidHistoryOnAccount(app, "123450631");

  await app.press("id:nav-achievements");
  expect(app.shows("id:achievements-no-records-empty")).toBe(true);

  await app.press("id:nav-plugins");
  await app.waitUntil(() => app.viewStyle("id:plugins-injection-switch")?.backgroundColor === offColor);
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(() => app.shows("id:plugin-row-FufuUnlockerIsland"));
  await app.waitUntil(() => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offColor);
  const offToggleColor = app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor;
  expect(offToggleColor).toBe(offColor);
}, 60000);

windowsTest("syncs wish records from the local game cache with progress, cancel, UID isolation and dedupe", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450889");
  await app.press("id:nav-wishes");
  await app.waitFor("UID 123450889 暂无祈愿记录");
  expect(app.shows("id:wish-sync")).toBe(true);

  // Mismatched selected UID is refused instead of silently mixing records.
  await app.press("id:wish-sync");
  await app.waitFor("id:wish-sync-progress");
  await app.waitUntil(() => app.texts().some(t =>
    t.includes("UID 123450888") && t.includes("UID 123450889") && t.includes("请先切换至 UID 123450888"),
  ));
  expect(app.shows("id:wish-overview")).toBe(false);

  await createUidSpace(app, "123450888");
  await app.press("id:nav-wishes");
  await app.waitFor("UID 123450888 暂无祈愿记录");

  // Cancellation during the first pool discards the run without writing.
  await app.press("id:wish-sync");
  await app.waitFor("id:wish-sync-progress");
  expect(app.shows("id:wish-sync-steps")).toBe(true);
  expect(app.shows("id:wish-sync-bar")).toBe(true);
  await app.waitUntil(() => app.texts().some(t => t.startsWith("正在同步角色活动祈愿（1/5）")), { timeout: 12000 });
  await app.press("id:wish-sync-cancel");
  await readReceiptLine(app, "已取消同步祈愿记录，本次结果未写入");
  expect(app.shows("id:wish-sync-progress")).toBe(false);
  expect(app.shows("id:wish-overview")).toBe(false);

  // Successful sync immediately refreshes totals, pools and details.
  await app.press("id:wish-sync");
  await readReceiptLine(app, "已同步 UID 123450888 的祈愿记录：新增 2 条");
  expect(app.texts()).toContain("祈愿统计 · 共 2 抽");
  expect(app.shows("id:wish-pool-character >> text:2 抽")).toBe(true);
  expect(app.shows("id:wish-detail-row-1700000000000000002 >> text:神里绫华")).toBe(true);
  expect(app.shows("id:wish-detail-row-1700000000000000002 >> text:2025-10-05 12:00:00")).toBe(true);

  // A second sync stops at existing records and adds nothing.
  await app.press("id:wish-sync");
  await readReceiptLine(app, "已同步 UID 123450888 的祈愿记录：没有新增记录");
  expect(app.texts()).toContain("祈愿统计 · 共 2 抽");
  const allText = app.texts().join("\n");
  expect(allText).not.toContain("fixture-wish-token");
  expect(allText).not.toContain("authkey");
}, 120000);

