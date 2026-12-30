// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { openAccountSpaces, waitReceipt, createUidSpace, switchUidSpace, deleteUidHistoryOnAccount } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("keeps the active profile tab and refreshes data when switching between 9- and 10-digit UIDs", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("id:nav-account");
  expect(app.texts()).toContain("尚未保存米哈游账号");

  await app.press("id:nav-profile");
  expect(app.shows("id:profile-empty-state")).toBe(true);
  expect(app.texts()).toContain("尚未选择游戏 UID");
  expect(app.texts()).toContain("前往账号管理");

  await openAccountSpaces(app);
  await app.type("game-uid", "12345678");
  expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
  await app.clear("game-uid");

  await app.type("game-uid", "123450531");
  await app.press("id:account-create-uid");
  await openAccountSpaces(app);
  await app.type("game-uid", "1234505320");
  await app.press("id:account-create-uid");

  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 1234505320");
  expect(app.spanStyle("id:profile-tab-roster >> text:我的角色").fontWeight).toBe(500);
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(400);
  expect(app.texts()).not.toContain("UID 1234505320 的已拥有角色");
  expect(app.texts()).toContain("已拥有角色尚未同步");
  expect(app.texts().join("\n")).not.toContain("启动游戏并登录后自动同步");
  expect(app.texts().join("\n")).not.toContain("下一步：");
  expect(app.texts()).toContain("前往首页");
  expect(app.texts()).not.toContain("暂无角色养成计划");

  await switchUidSpace(app, "123450531");
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 123450531");
  expect(app.spanStyle("id:profile-tab-roster >> text:我的角色").fontWeight).toBe(500);
  expect(app.texts()).toContain("已拥有角色尚未同步");
  expect(app.texts().join("\n")).not.toContain("启动游戏并登录后自动同步");
  expect(app.texts()).not.toContain("UID 123450531 的已拥有角色");
  expect(app.texts()).not.toContain("UID 1234505320 的已拥有角色");

  await switchUidSpace(app, "1234505320");
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 1234505320");
  expect(app.spanStyle("id:profile-tab-roster >> text:我的角色").fontWeight).toBe(500);
  expect(app.texts()).not.toContain("UID 1234505320 的已拥有角色");
  expect(app.texts()).toContain("已拥有角色尚未同步");

  await app.press("养成计划");
  expect(app.texts()).toContain("UID 1234505320");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(500);
  expect(app.texts()).not.toContain("已拥有角色尚未同步");
  expect(app.texts()).toContain("添加养成对象");
  expect(app.texts()).toContain("暂无养成计划");
  expect(app.texts().join("\n")).not.toContain("下一步：");

  await switchUidSpace(app, "123450531");
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 123450531");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(500);
  expect(app.texts()).toContain("添加养成对象");

  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "21");
  await app.waitFor("目标状态：此突破阶段的等级须为 1 至 20");
  await app.clear("growth-current-level");
  await app.type("growth-current-level", "40");
  await app.clear("growth-current-phase");
  await app.type("growth-current-phase", "1");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "41");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "2");
  await app.clear("growth-target-normal");
  await app.type("growth-target-normal", "2");
  await app.waitFor("当前 UID 暂无可用的材料快照");
  expect(app.texts()).toContain("需求 10 · 库存 0 · 缺口 10");
  expect(app.texts()).not.toContain("使用手填库存");
  expect(app.texts()).not.toContain("使用导入库存");
  expect(app.shows("id:growth-stock-100055")).toBe(false);
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");

  await app.press("id:growth-tab-weapon");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("weapon-growth-search", "13301");
  await app.waitFor("id:weapon-growth-search-item-13301");
  await app.press("id:weapon-growth-search-item-13301");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "21");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "1");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  await switchUidSpace(app, "1234505320");
  await app.press("id:nav-profile");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(500);
  expect(app.spanStyle("id:growth-tab-weapon >> text:武器养成").fontWeight).toBe(500);
  expect(app.texts()).toContain("添加养成对象");
  expect(app.texts()).toContain("暂无武器养成计划");
  expect(app.texts().join("\n")).not.toContain("下一步：");
  expect(app.shows("id:growth-plan-weapon-growth-13301")).toBe(false);

  await switchUidSpace(app, "123450531");
  await app.press("id:nav-profile");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(500);
  expect(app.spanStyle("id:growth-tab-weapon >> text:武器养成").fontWeight).toBe(500);
  expect(app.shows("id:growth-plan-weapon-growth-13301-step-level-value")).toBe(true);
  expect(app.texts()).toContain("1 → 21");
  await app.press("id:growth-tab-character");
  expect(app.shows("id:growth-plan-growth-10000021-step-level-value")).toBe(true);
  expect(app.texts()).toContain("40 → 41");

  await switchUidSpace(app, "1234505320");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("id:nav-profile");
  expect(reopened.texts()).toContain("UID 1234505320");
  await openAccountSpaces(reopened);
  expect(reopened.shows("id:account-switch-uid-123450531")).toBe(true);
  await reopened.press("id:account-switch-uid-123450531");
  await reopened.press("id:nav-profile");
  await reopened.press("养成计划");
  await reopened.press("id:growth-plan-growth-10000021-open");
  expect(reopened.texts()).toContain("需求 10 · 库存 0 · 缺口 10");
  await reopened.press("id:growth-tab-weapon");
  expect(reopened.shows("id:growth-plan-weapon-growth-13301-step-level-value")).toBe(true);
  expect(reopened.texts()).toContain("1 → 21");
}, 60000);

windowsTest("saves weapon growth without manual stock controls", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450224");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-weapon");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("weapon-growth-search", "13301");
  await app.waitFor("id:weapon-growth-search-item-13301");
  await app.press("id:weapon-growth-search-item-13301");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "21");
  await app.waitFor("目标状态：此突破阶段的等级须为 1 至 20");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "1");
  expect(app.texts()).toContain("武器经验 · 需求 60400");
  expect(app.texts()).toContain("强化矿折算 · 需求 60800 · 缺口 60800");
  expect(app.texts()).toContain("需求 11080 · 库存 0 · 缺口 11080");
  expect(app.texts()).toContain("需求 2 · 库存 0 · 缺口 2");
  expect(app.shows("id:weapon-growth-stock-114013")).toBe(false);
  expect(app.texts()).not.toContain("使用手填库存");
  expect(app.texts()).not.toContain("使用导入库存");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  await app.press("id:growth-tab-character");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  expect(app.texts()).toContain("需求 200 · 库存 0 · 缺口 200");

  await createUidSpace(app, "123450225");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-weapon");
  await app.waitFor("暂无武器养成计划");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.clear("weapon-growth-search");
  await app.type("weapon-growth-search", "13301");
  await app.waitFor("id:weapon-growth-search-item-13301");
  await app.press("id:weapon-growth-search-item-13301");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "2");
  expect(app.texts()).toContain("强化矿折算 · 需求 400 · 缺口 400");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("id:nav-profile");
  await reopened.press("养成计划");
  await reopened.press("id:growth-tab-weapon");
  await reopened.press("id:growth-plan-weapon-growth-13301-open");
  expect(reopened.texts()).toContain("强化矿折算 · 需求 400 · 缺口 400");
  await switchUidSpace(reopened, "123450224");
  await reopened.press("id:nav-profile");
  await reopened.press("id:growth-plan-weapon-growth-13301-open");
  expect(reopened.texts()).toContain("强化矿折算 · 需求 60800 · 缺口 60800");
  expect(reopened.texts()).toContain("需求 2 · 库存 0 · 缺口 2");
  await reopened.clear("weapon-growth-current-level");
  await reopened.type("weapon-growth-current-level", "20");
  await reopened.press("保存养成计划");
  await reopened.waitFor("id:growth-plan-weapon-growth-13301-step-level-value");
  expect(reopened.texts()).toContain("20 → 21");
  expect(reopened.texts()).toContain("缺 5720");

  await deleteUidHistoryOnAccount(reopened, "123450224");
  await reopened.press("id:nav-profile");
  await reopened.waitFor("暂无武器养成计划");
  await reopened.press("id:growth-add-object");
  await reopened.waitFor("id:growth-picker");
  await reopened.clear("weapon-growth-search");
  await reopened.type("weapon-growth-search", "13301");
  await reopened.waitFor("id:weapon-growth-search-item-13301");
  await reopened.press("id:weapon-growth-search-item-13301");
  await reopened.clear("weapon-growth-target-level");
  await reopened.type("weapon-growth-target-level", "2");
  expect(reopened.texts()).toContain("需求 40 · 库存 0 · 缺口 40");
  await switchUidSpace(reopened, "123450225");
  await reopened.press("id:nav-profile");
  await reopened.press("id:growth-plan-weapon-growth-13301-open");
}, 60000);

windowsTest("saves a character plan and reads captured stock for the selected UID", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450221");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-character");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-current-level");
  await app.type("growth-current-level", "20");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "20");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  expect(app.texts()).toContain("需求 3 · 库存 0 · 缺口 3");
  expect(app.texts()).not.toContain("使用手填库存");
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");

  await createUidSpace(app, "123450222");
  await app.press("id:nav-profile");
  await app.waitFor("暂无角色养成计划");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.clear("growth-search");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  await app.waitFor("经验书折算 · 需求 1000 · 缺口 1000");
  await app.press("保存养成计划");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("id:nav-profile");
  await reopened.press("养成计划");
  await reopened.press("id:growth-tab-character");
  await reopened.press("id:growth-plan-growth-10000021-open");
  expect(reopened.texts()).toContain("经验书折算 · 需求 1000 · 缺口 1000");
  await switchUidSpace(reopened, "123450221");
  await reopened.press("id:nav-profile");
  await reopened.press("id:growth-plan-growth-10000021-open");
  expect(reopened.texts()).toContain("需求 3 · 库存 0 · 缺口 3");
  await reopened.clear("growth-current-level");
  await reopened.type("growth-current-level", "40");
  await reopened.clear("growth-current-phase");
  await reopened.type("growth-current-phase", "1");
  await reopened.clear("growth-target-level");
  await reopened.type("growth-target-level", "41");
  await reopened.clear("growth-target-phase");
  await reopened.type("growth-target-phase", "2");
  await reopened.clear("growth-target-normal");
  await reopened.type("growth-target-normal", "2");
  expect(reopened.texts()).toContain("需求 10 · 库存 0 · 缺口 10");
  expect(reopened.texts()).toContain("需求 15 · 库存 0 · 缺口 15");
  expect(reopened.texts()).toContain("需求 49400 · 库存 0 · 缺口 49400");
  await reopened.press("保存养成计划");
  await reopened.waitFor("id:growth-plan-growth-10000021-step-level-value");
  expect(reopened.texts()).toContain("40 → 41");

  await deleteUidHistoryOnAccount(reopened, "123450221");
  await reopened.press("id:nav-profile");
  await reopened.waitFor("暂无角色养成计划");
  await reopened.press("id:growth-add-object");
  await reopened.waitFor("id:growth-picker");
  await reopened.clear("growth-search");
  await reopened.type("growth-search", "安柏");
  await reopened.waitFor("id:growth-search-item-10000021");
  await reopened.press("id:growth-search-item-10000021");
  await reopened.clear("growth-target-level");
  await reopened.type("growth-target-level", "20");
  await reopened.clear("growth-target-phase");
  await reopened.type("growth-target-phase", "1");
  expect(reopened.texts()).toContain("需求 3 · 库存 0 · 缺口 3");
  await switchUidSpace(reopened, "123450222");
  await reopened.press("id:nav-profile");
  await reopened.press("id:growth-plan-growth-10000021-open");
  expect(reopened.texts()).toContain("经验书折算 · 需求 1000 · 缺口 1000");
}, 60000);

windowsTest("opens material details from a growth plan and returns with edits intact", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450234");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-character");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "21");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  await app.waitFor("需求 3 · 库存 0 · 缺口 3");
  await app.press("id:growth-material-link-100055");
  expect(app.shows("id:encyclopedia-detail-materials-smalllampgrass")).toBe(true);
  expect(app.texts().join("\n")).toContain("材料 小灯草");
  expect(app.shows("id:encyclopedia-detail-trail >> text:已拥有角色")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-trail >> text:材料 小灯草")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
  expect(app.shows("id:profile-growth-panel")).toBe(true);
  expect(app.texts()).toContain("安柏的养成计划");
  expect(app.texts()).toContain("需求 3 · 库存 0 · 缺口 3");
}, 60000);

windowsTest("shows artifact tier details, triage suggestions, settings persistence and merged farm rules", async () => {
  const app = await open(".", { width: 1280, height: 1000 });
  await createUidSpace(app, "123450902");
  await app.press("id:nav-inventory");
  expect(app.shows("id:inventory-export-snapshot")).toBe(true);
  expect(app.enabled("id:inventory-export-snapshot")).toBe(false);
  await app.press("id:inventory-import-toggle");
  await app.waitFor("id:inventory-import-panel");
  await app.type("inventory-file", "tests/data/good-v3-artifact-triage.json");
  await app.press("id:inventory-import-read");
  await app.press("id:inventory-import-preview-123450902");
  await app.press("id:inventory-import-confirm");
  await app.waitUntil(() =>
    app.shows("id:inventory-status-strip >> text:导入的背包快照文件"),
  );
  expect(app.enabled("id:inventory-export-snapshot")).toBe(true);
  await waitReceipt(app, "已导入 UID 123450902 的背包快照");

  await app.press("id:inventory-category-artifacts");
  await app.waitUntil(() => app.shows("id:inventory-list"));
  expect(app.shows("id:inventory-inspector")).toBe(true);
  expect(app.shows("id:inventory-inspector-empty")).toBe(true);

  await app.press("id:inventory-view-table");
  await app.waitFor("id:inventory-table");
  expect(app.shows("id:inventory-table")).toBe(true);
  await app.press("id:inventory-view-grid");
  await app.waitFor("id:inventory-list");

  await app.type("inventory-search", "绝缘");
  await app.waitUntil(() => app.texts().some((text) => text.includes("绝缘之旗印")));
  expect(app.shows("id:inventory-artifact-card-0 >> text:绝缘之旗印")).toBe(true);
  await app.press("id:inventory-artifact-card-0");
  await app.waitUntil(() => app.shows("id:inventory-inspector-icon"));
  expect(app.shows("id:inventory-inspector-icon")).toBe(true);
  expect(app.shows("id:inventory-inspector-substats >> text:暴击率")).toBe(true);
  expect(app.shows("id:inventory-inspector-substats >> text:6.6%")).toBe(true);
  await app.clear("inventory-search");

  expect(app.shows("id:inventory-filter-rarity-5")).toBe(true);
  expect(app.shows("id:inventory-filter-slot-flower")).toBe(true);
  expect(app.shows("id:inventory-filter-locked-locked")).toBe(true);
  expect(app.shows("id:inventory-filter-equipped-equipped")).toBe(true);
  expect(app.texts()).not.toContain("元素类型");
  await app.press("id:inventory-set-filter");
  await app.waitFor("id:inventory-set-popover");
  expect(app.shows("id:inventory-set-option-all >> text:全部套装")).toBe(true);
  expect(app.shows("id:inventory-set-option-CrimsonWitchOfFlames")).toBe(true);
  expect(app.shows("id:inventory-set-option-CrimsonWitchOfFlames-icon")).toBe(true);
  expect(
    app.shows("id:inventory-set-option-CrimsonWitchOfFlames >> text:2 件"),
  ).toBe(true);
  await app.press("id:inventory-set-option-CrimsonWitchOfFlames");
  expect(app.shows("id:inventory-set-popover")).toBe(false);
  expect(app.shows("id:inventory-set-filter-icon")).toBe(true);
  expect(app.shows("id:inventory-set-filter >> text:炽烈的炎之魔女")).toBe(true);
  await app.press("id:inventory-filter-reset");
  await app.waitFor("id:inventory-list");

  await app.press("id:inventory-artifact-view-triage");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 8 件")),
  );
  await app.press("id:inventory-triage-card-0");
  await app.waitUntil(() => app.shows("id:inventory-inspector-conclusion"));
  expect(app.texts()).toContain("初始 4 词条");
  expect(app.texts()).toContain("初始 3 词条");
  expect(app.texts().some((text) => text.includes("成长 3 次"))).toBe(true);
  expect(app.texts().some((text) => text.includes("成长 1 次"))).toBe(true);
  expect(app.texts()).toContain("待激活 元素精通 16.32");
  expect(app.shows("id:inventory-inspector-conclusion")).toBe(true);
  expect(app.texts()).toContain("保护区 (3)");
  expect(app.texts()).toContain("建议解锁 (1)");
  expect(app.texts()).toContain("可作素材 (1)");
  expect(app.texts().some((text) => text.includes("四星保护"))).toBe(true);
  expect(app.texts().some((text) => text.includes("已装备保护（装备于 芙宁娜）"))).toBe(true);
  expect(app.texts().some((text) => text.includes("高等级保护（+16 达到 +16 阈值）"))).toBe(true);
  expect(app.texts().some((text) => text.includes("主词条硬筛选"))).toBe(true);
  expect(app.texts().some((text) => text.includes("加锁状态：当前已锁定但结论为素材，建议解锁"))).toBe(true);

  await app.press("id:inventory-triage-filter-protected");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 3 件")),
  );
  await app.press("id:inventory-triage-filter-suggestUnlock");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 1 件")),
  );
  expect(app.texts()).toContain("建议解锁");
  expect(app.texts().some((text) => text.includes("物理伤害加成"))).toBe(true);
  await app.press("id:inventory-triage-filter-all");

  await app.press("id:inventory-triage-protect-four-star");
  await app.waitFor("id:inventory-triage-filter-protected >> text:保护区 (2)");
  await app.press("id:inventory-triage-level");
  await app.press("id:inventory-triage-level-20");
  await app.waitFor("id:inventory-triage-filter-protected >> text:保护区 (1)");

  await app.press("id:inventory-triage-reset");
  await app.waitFor("id:inventory-triage-reset-dialog");
  expect(app.texts()).toContain("恢复 UID 123450902 的默认整理保护规则？");
  await app.keyboard.press("enter");
  expect(app.shows("id:inventory-triage-reset-dialog")).toBe(false);
  await app.press("id:inventory-triage-reset");
  await app.waitFor("id:inventory-triage-reset-dialog");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() =>
    app.shows("id:inventory-triage-filter-protected >> text:保护区 (3)"),
  );
  expect(app.shows("id:inventory-triage-reset-dialog")).toBe(false);

  await app.press("id:inventory-artifact-view-filters");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已合并 13 个配装目标")),
  );
  expect(app.texts()).toContain("炽烈的炎之魔女");
  expect(app.texts()).toContain("绝缘之旗印");
  expect(app.texts().some((text) => text.includes("主词条：暴击率 / 暴击伤害"))).toBe(true);
  expect(app.texts().some((text) => text.includes("关键副词条：暴击率、暴击伤害"))).toBe(true);
  expect(app.texts().some((text) => text.includes("适用角色：雷电将军·主C、行秋·副C、夜兰·副C"))).toBe(true);

  await app.press("id:inventory-artifact-view-enhance");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("强化推荐 · 共")),
  );
  expect(app.shows("id:inventory-enhance-toolbar")).toBe(true);
  expect(app.shows("id:inventory-enhance-card-0")).toBe(true);
  expect(app.shows("id:inventory-enhance-card-0-probability")).toBe(true);
  expect(app.texts()).toContain("下一检查点");
  await app.press("id:inventory-enhance-remove-0");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已移出 1 件")),
  );
  expect(app.enabled("id:inventory-enhance-restore-all")).toBe(true);
  await app.press("id:inventory-enhance-restore-all");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已移出 0 件")),
  );
  expect(app.enabled("id:inventory-enhance-restore-all")).toBe(false);
  await app.press("id:inventory-enhance-sort-probability");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("强化推荐 · 共")),
  );
  expect(app.texts().join("\n")).not.toContain("GOOD");
  expect(app.texts().join("\n")).not.toContain("GUID");
  expect(app.texts().join("\n")).not.toContain("SQLite");

  const reopened = await open(".", { width: 1280, height: 1000 });
  await reopened.press("id:nav-inventory");
  await reopened.press("id:inventory-category-artifacts");
  await reopened.press("id:inventory-artifact-view-triage");
  await reopened.waitUntil(() =>
    reopened.texts().some((text) => text.includes("整理清单 · 共 8 件")),
  );
  await reopened.waitFor("id:inventory-triage-filter-protected >> text:保护区 (3)");
  expect(reopened.shows("id:inventory-triage-level >> text:+16")).toBe(true);
  expect(reopened.texts().join("\n")).not.toContain("GOOD");
  expect(reopened.texts().join("\n")).not.toContain("GUID");
  expect(reopened.texts().join("\n")).not.toContain("SQLite");
}, 90000);

windowsTest("shows inventory snapshot, secure modal dialogs, export confirm and sync entry points", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450120");
  await app.press("id:nav-inventory");
  expect(app.texts()).toContain("导入背包快照");
  expect(app.texts()).toContain("材料同步");
  expect(app.texts()).not.toContain("同步养成材料");
  expect(app.texts()).toContain("暂无背包快照");
  expect(app.texts().join("\n")).not.toContain("下一步：");
  await app.press("id:inventory-import-toggle");
  await app.waitFor("id:inventory-import-panel");
  expect(app.texts()).toContain("读取文件");
  expect(app.texts().join("\n")).not.toContain("核对 UID");
  await app.keyboard.press("escape");
  await app.waitFor("id:inventory-import-panel", { state: "gone" });
  expect(app.shows("id:inventory-import-panel")).toBe(false);
  await app.press("id:inventory-sync-toggle");
  await app.waitFor("id:inventory-sync-panel");
  expect(app.texts()).toContain("米游社材料同步");
  expect(app.texts()).toContain("当前游戏 UID 与授权账号不一致，无法同步材料。");
  expect(app.texts()).not.toContain("同步养成材料");
  expect(app.shows("id:inventory-sync-close")).toBe(true);
  await app.press("id:inventory-sync-close");
  await app.waitFor("id:inventory-sync-panel", { state: "gone" });
  expect(app.shows("id:inventory-sync-panel")).toBe(false);
}, 60000);

windowsTest("browses imported inventory snapshots, links details and returns to the same category", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await createUidSpace(app, "123450901");
  await app.press("id:nav-inventory");
  expect(app.texts()).toContain("暂无背包快照");
  await app.press("id:inventory-import-toggle");
  await app.waitFor("id:inventory-import-panel");
  expect(app.shows("id:inventory-file-label >> text:快照文件路径")).toBe(true);
  expect(app.shows("id:inventory-file-field >> label:快照文件路径")).toBe(true);
  await app.type("inventory-file", "tests/data/good-v3-inventory.json");
  await app.press("id:inventory-import-read");
  expect(app.texts()).toContain("来源：导入的背包快照文件");
  expect(app.texts().some(t => t.includes("文件声明游戏 UID：123450901"))).toBe(true);
  expect(app.texts().some(t => t.includes("采集时间：2026-10-09 08:00（UTC+8）"))).toBe(true);
  expect(app.texts()).toContain("时区：UTC+8");
  expect(app.texts()).toContain("覆盖类别：武器、圣遗物、材料");
  await app.press("id:inventory-import-preview-123450901");
  expect(
    app.texts().some(t => t.includes("UID 123450901 · 武器 4 件 · 圣遗物 2 件 · 材料 2 种")),
  ).toBe(true);
  expect(app.texts()).toContain("待导入采集时间：2026-10-09 08:00（UTC+8）");
  await app.press("id:inventory-import-confirm");
  await app.waitUntil(() =>
    app.shows("id:inventory-status-strip >> text:导入的背包快照文件"),
  );
  await waitReceipt(app, "已导入 UID 123450901 的背包快照");

  await app.press("id:inventory-export-snapshot");
  await app.waitFor("id:inventory-export-dialog");
  expect(app.texts()).toContain("导出 UID 123450901 的背包快照？");
  expect(app.shows("id:inventory-export-summary")).toBe(true);
  expect(app.texts()).toContain("游戏 UID");
  expect(app.texts()).toContain("4 件");
  expect(app.texts()).toContain("2 件");
  expect(app.texts()).toContain("2 种");
  await app.keyboard.press("enter");
  await app.waitFor("id:inventory-export-dialog", { state: "gone" });
  expect(app.shows("id:inventory-export-dialog")).toBe(false);
  await app.keyboard.press("enter");
  await app.waitFor("id:inventory-export-dialog");
  await app.keyboard.press("escape");
  await app.waitFor("id:inventory-export-dialog", { state: "gone" });
  expect(app.shows("id:inventory-export-dialog")).toBe(false);

  expect(app.shows("id:inventory-status-strip >> text:导入的背包快照文件")).toBe(true);
  expect(app.shows("id:inventory-search-shell")).toBe(true);
  expect(app.shows("id:inventory-search-shell >> label:查找背包物品")).toBe(true);
  expect(app.shows("text:按名称、词条或角色搜索")).toBe(true);
  expect(app.shows("id:inventory-stale-badge")).toBe(true);
  expect(app.texts()).toContain("武器 · 共 4 项 · 第 1/1 页 · 品质");
  expect(app.texts()).toContain("赦罪");
  expect(app.shows("id:inventory-list >> text:未识别的物品")).toBe(true);
  expect(app.shows("id:inventory-list >> text:暂无对应资料")).toBe(true);

  await app.type("inventory-search", "弓");
  expect(app.texts()).toContain("武器 · 共 1 项 · 第 1/1 页 · 品质");
  expect(app.shows("id:inventory-list >> text:阿莫斯之弓")).toBe(true);
  await app.clear("inventory-search");
  await app.press("id:inventory-order");
  await app.waitFor("id:inventory-order-menu");
  await app.press("id:inventory-sort-name");
  await app.waitFor("id:inventory-order >> text:按名称");
  expect(app.texts().some(t => t.includes("名称"))).toBe(true);

  await app.press("id:inventory-category-artifacts");
  expect(app.texts()).toContain("圣遗物 · 共 2 项 · 第 1/1 页 · 名称");
  expect(app.shows("id:inventory-list >> text:角斗士的终幕礼")).toBe(true);
  expect(app.texts().some(t => t.includes("装备于 旅行者"))).toBe(true);
  expect(app.texts().some(t => t.includes("Traveler"))).toBe(false);
  await app.press("id:inventory-artifact-link-gladiatorsfinale-0");
  expect(app.shows("id:encyclopedia-detail-artifact-sets-gladiatorsfinale")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-trail >> text:背包仓库")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:背包仓库")).toBe(true);
  expect(app.texts()).toContain("圣遗物 · 共 2 项 · 第 1/1 页 · 名称");
  expect(app.shows("id:inventory-list >> text:角斗士的终幕礼")).toBe(true);

  await app.press("id:inventory-category-materials");
  expect(app.texts()).toContain("材料 · 共 2 项 · 第 1/1 页 · 名称");
  expect(app.texts()).toContain("摩拉");
  expect(app.texts()).toContain("数量 100");
  await app.press("id:inventory-import-toggle");
  await app.waitFor("id:inventory-import-panel");
  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/good-v3-inventory-later.json");
  await app.press("id:inventory-import-read");
  expect(app.texts()).toContain("覆盖类别：材料");
  await app.press("id:inventory-import-preview-123450901");
  await app.press("id:inventory-import-confirm");
  await waitReceipt(app, "已导入 UID 123450901 的背包快照");
  expect(app.texts()).toContain("材料 · 共 1 项 · 第 1/1 页 · 名称");
  expect(app.texts()).toContain("数量 500");
  expect(app.shows("id:inventory-history-toggle")).toBe(true);
  await app.press("id:inventory-history-toggle");
  expect(app.shows("id:inventory-history-panel")).toBe(true);
  await app.press("id:inventory-history-1");
  expect(app.texts()).toContain("数量 100");
  expect(app.texts()).toContain("2026-10-09 08:00（UTC+8）");
  await app.press("id:inventory-history-0");
  expect(app.texts()).toContain("数量 500");

  await app.press("id:inventory-category-compare");
  await app.waitFor("id:inventory-compare-materials");
  expect(app.shows("id:inventory-compare-base")).toBe(true);
  expect(app.shows("id:inventory-compare-target")).toBe(true);
  expect(app.texts()).toContain("摩拉");
  expect(app.shows("id:inventory-compare-mora >> text:+400")).toBe(true);
  expect(
    app.shows("id:inventory-compare-weapons >> text:所选快照未同时包含武器记录"),
  ).toBe(true);
}, 90000);
