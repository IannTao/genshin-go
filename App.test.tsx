// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { focusRing, noticeTone } from "./ui/design/components/internal";
import {
  DARK,
  LIGHT,
  normalizeRarity,
  rarityIconColors,
  type Palette,
  type RarityLevel,
} from "./ui/design/tokens";

const windowsTest = platform === "windows" ? test : test.skip;

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;
const ALERT_DIALOG_ROLE = "alert" + "dialog";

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

async function openAccountSpaces(app: TestApp) {
  if (!app.shows("id:launcher-page-title >> text:账号管理")) {
    await app.press("id:nav-account");
  }
  await app.waitFor("id:launcher-page-title >> text:账号管理", { timeout: 12000 });
  await app.waitFor("id:account-loading", { state: "gone", timeout: 12000 });
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
      await app.waitFor("id:game-uid", { timeout: 8000 });
    }
    return;
  }
  if (!app.shows("id:account-spaces-panel")) {
    await app.waitFor("id:account-uid-switcher-toggle", { timeout: 12000 });
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel", { timeout: 12000 });
  }
}

async function openReceipts(app: TestApp) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
}

async function closeReceipts(app: TestApp) {
  if (app.shows("id:launcher-notification-center")) {
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function waitReceipt(app: TestApp, text: string, timeout = 8000) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().some((line) => line.includes(text)), { timeout });
  await closeReceipts(app);
}

async function waitReceiptMatching(
  app: TestApp,
  predicate: (line: string) => boolean,
  timeout = 8000,
) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().some(predicate), { timeout });
  await closeReceipts(app);
}

async function openPluginInjection(app: TestApp) {
  const checked = String(app.accessibility("id:plugins-injection-switch")?.checked);
  if (checked === "true") return;
  const offColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  await app.press("id:plugins-injection-switch");
  await app.waitFor("id:plugins-confirm-dialog");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offColor,
  );
}

async function readReceiptLine(app: TestApp, prefix: string, timeout = 8000): Promise<string> {
  await openReceipts(app);
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(prefix)),
    { timeout },
  );
  const line = app.texts().find((item) => item.includes(prefix)) ?? "";
  await closeReceipts(app);
  return line;
}

async function clearReceipts(app: TestApp) {
  await openReceipts(app);
  if (app.shows("id:notification-center-clear")) {
    await app.press("id:notification-center-clear");
  }
  await closeReceipts(app);
}

async function expectReceiptContains(app: TestApp, text: string, timeout = 8000) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().join("\n").includes(text), { timeout });
  expect(app.texts().join("\n")).toContain(text);
  await closeReceipts(app);
}

async function openWishImport(app: TestApp) {
  if (!app.shows("id:wish-import-panel")) {
    if (app.shows("id:wish-import-open")) {
      await app.press("id:wish-import-open");
    } else {
      await app.press("id:wish-import-empty-open");
    }
    await app.waitFor("id:wish-import-panel");
  }
}

function countsText(app: TestApp): string[] {
  const texts = app.texts();
  const start = texts.indexOf("新增");
  return start < 0 ? [] : texts.slice(start, start + 6);
}

async function startUigfImport(app: TestApp, path: string) {
  await openWishImport(app);
  await app.clear("uigf-file");
  await app.type("uigf-file", path);
  await app.press("id:wish-import-start");
}

async function confirmUigfImport(app: TestApp) {
  expect(app.shows("id:wish-import-dialog")).toBe(true);
  await app.press("id:wish-import-dialog-confirm");
  await app.waitFor("id:wish-import-dialog", { state: "gone" });
}

async function createUidSpace(app: TestApp, uid: string) {
  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

async function switchUidSpace(app: TestApp, uid: string) {
  await openAccountSpaces(app);
  await app.press(`id:account-switch-uid-${uid}`);
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

async function deleteUidHistoryOnAccount(app: TestApp, uid: string) {
  await openAccountSpaces(app);
  await app.press(`id:account-clear-history-uid-${uid}`);
  await app.press("profile-history-delete-confirm");
  await waitReceipt(app, `已清除 UID ${uid} 的本机历史记录`);
}

function achievementChecked(app: TestApp, id: number): boolean {
  return app.accessibility(`id:achievement-row-toggle-${id}`)?.checked === "true";
}

async function openAchievementImportDialog(app: TestApp) {
  if (app.shows("id:achievement-import-file-dialog")) return;
  if (app.shows("id:achievement-uiaf-import")) {
    await app.press("id:achievement-uiaf-import");
  } else {
    await app.press("id:achievements-no-records-cta");
  }
  await app.waitFor("id:achievement-import-file-dialog");
}

async function startAchievementImport(app: TestApp, path: string) {
  await openAchievementImportDialog(app);
  await app.clear("uiaf-file");
  await app.type("uiaf-file", path);
  await app.press("id:achievement-uiaf-read");
  await app.waitFor("id:uiaf-import-dialog");
}

async function selectAchievementCollection(app: TestApp, id: number, name: string) {
  if (!app.shows("id:achievement-collection-search")) {
    await app.press("id:achievement-collection-switch-toggle");
  }
  await app.clear("achievement-collection-search");
  await app.type("achievement-collection-search", name);
  await app.waitFor(`id:achievement-collection-${id}`);
  await app.press(`id:achievement-collection-${id}`);
  await app.clear("achievement-collection-search");
}

async function importAchievementFixture(app: TestApp, uid: string, path = "tests/data/uiaf-v1.1.json") {
  await startAchievementImport(app, path);
  if (app.shows(`id:achievement-import-target-${uid}`)) {
    await app.press(`id:achievement-import-target-${uid}`);
  }
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
}

windowsTest("navigates the ten workbench pages from the sidebar", async () => {
  const app = await open(".", { width: 1040, height: 720 });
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

windowsTest("browses encyclopedia in master-detail with filters, paging and numeric search without a UID", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-encyclopedia");
  expect(app.shows("id:launcher-page-title >> text:游戏资料库")).toBe(true);
  expect(app.texts()).not.toContain("未选择游戏 UID");
  expect(app.shows("id:encyclopedia-source-trigger")).toBe(true);
  expect(app.shows("id:encyclopedia-filter-bar")).toBe(true);
  expect(app.shows("id:encyclopedia-search-label >> text:搜索资料")).toBe(true);
  expect(app.shows("id:encyclopedia-search-field >> label:搜索资料")).toBe(true);
  expect(app.shows("id:encyclopedia-split")).toBe(true);
  expect(app.shows("id:encyclopedia-master")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-panel")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-characters-qiqi")).toBe(true);
  expect(app.shows("id:encyclopedia-only-owned")).toBe(false);

  const tabs = [
    "characters",
    "weapons",
    "artifacts",
    "materials",
    "domains",
    "enemies",
    "foods",
    "crafts",
    "achievements",
  ] as const;
  for (const tab of tabs) {
    expect(app.shows(`id:encyclopedia-tab-${tab}`)).toBe(true);
  }
  for (const tab of tabs) {
    await app.press(`id:encyclopedia-tab-${tab}`);
    expect(app.shows("id:encyclopedia-filter-bar")).toBe(true);
  }

  await app.press("id:encyclopedia-tab-characters");
  expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(true);
  expect(app.shows("id:encyclopedia-view-grid")).toBe(true);
  expect(app.shows("id:encyclopedia-view-table")).toBe(true);
  expect(app.shows("id:encyclopedia-pager-page-1")).toBe(true);
  expect(app.shows("id:encyclopedia-pager-page-6")).toBe(true);
  expect(app.shows("id:encyclopedia-pager-page-7")).toBe(false);
  expect(app.texts().some((text) => text.includes("第 1 / 6 页"))).toBe(true);
  await app.press("id:encyclopedia-pager-page-6");
  expect(app.texts().some((text) => text.includes("第 6 / 6 页"))).toBe(true);
  expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(false);
  await app.press("id:encyclopedia-pager-page-1");
  expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(true);
  expect(app.viewStyle("id:encyclopedia-card-characters-qiqi")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );

  // Seven pure element icon buttons on characters, without visible Chinese labels.
  expect(app.shows("id:encyclopedia-filter-element")).toBe(true);
  expect(app.shows("id:encyclopedia-filter-element-pyro")).toBe(true);
  expect(app.accessibility("id:encyclopedia-filter-element-pyro")?.name).toBe("火");
  expect(app.shows("id:encyclopedia-filter-element >> text:火")).toBe(false);
  await app.press("id:encyclopedia-filter-element-pyro");
  await app.press("id:encyclopedia-filter-weapon");
  await app.waitFor("id:encyclopedia-filter-weapon-menu");
  await app.press("id:encyclopedia-filter-weapon-长柄武器");
  await app.press("id:encyclopedia-filter-rarity");
  await app.waitFor("id:encyclopedia-filter-rarity-menu");
  await app.press("id:encyclopedia-filter-rarity-5");
  expect(app.shows("id:encyclopedia-card-characters-hutao")).toBe(true);
  expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-summary >> text:已筛选 3 项")).toBe(true);
  await app.press("id:encyclopedia-filter-element-hydro");
  expect(app.shows("id:encyclopedia-empty")).toBe(true);
  expect(app.texts()).toContain("没有符合当前筛选条件的角色");
  await app.press("id:encyclopedia-clear-filters");
  expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(true);
  expect(app.shows("id:encyclopedia-filter-summary")).toBe(false);

  // Weapons and artifacts never expose element filters; artifacts use an illustrated set popover.
  await app.press("id:encyclopedia-tab-weapons");
  expect(app.shows("id:encyclopedia-filter-element")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-weapon")).toBe(true);
  await app.press("id:encyclopedia-tab-artifacts");
  expect(app.shows("id:encyclopedia-filter-element")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-set")).toBe(true);
  await app.press("id:encyclopedia-filter-set");
  await app.waitFor("id:encyclopedia-set-popover");
  expect(app.shows("id:encyclopedia-set-option-all >> text:全部套装")).toBe(true);
  expect(app.shows("id:encyclopedia-set-option-blizzardstrayer")).toBe(true);
  expect(app.layout("id:encyclopedia-set-icon-blizzardstrayer")?.width).toBe(24);
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-set-popover", { state: "gone" });
  await app.press("id:encyclopedia-filter-set");
  await app.waitFor("id:encyclopedia-set-popover");
  await app.press("id:encyclopedia-set-option-blizzardstrayer");
  expect(app.shows("id:encyclopedia-card-artifact-sets-blizzardstrayer")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-artifact-sets-blizzardstrayer")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-pieces")).toBe(true);
  const artifactTexts = app.texts().join("\n");
  expect(artifactTexts).toContain("2 件套");
  expect(artifactTexts).toContain("获得15%冰元素伤害加成。");
  expect(artifactTexts).not.toContain("还圣奥迹获得");
  expect(artifactTexts).not.toContain("1 件套");
  await app.press("id:encyclopedia-view-table");
  await app.waitFor("id:encyclopedia-table");
  expect(app.shows("id:encyclopedia-table-row-artifact-sets-blizzardstrayer")).toBe(true);
  await app.press("id:encyclopedia-view-grid");
  await app.waitFor("id:encyclopedia-list");
  await app.press("id:encyclopedia-filter-clear");
  expect(app.shows("id:encyclopedia-filter-summary")).toBe(false);

  await app.press("id:encyclopedia-tab-materials");
  expect(app.shows("id:encyclopedia-filter-purpose")).toBe(true);
  await app.press("id:encyclopedia-filter-purpose");
  await app.waitFor("id:encyclopedia-filter-purpose-menu");
  await app.press("id:encyclopedia-filter-purpose-角色培养");
  expect(app.shows("id:encyclopedia-filter-summary >> text:已筛选 1 项")).toBe(true);
  expect(app.shows("id:encyclopedia-browse")).toBe(true);

  // Numeric/version search, category counts and keyword highlighting.
  await app.type("encyclopedia-search", "5.0");
  expect(app.shows("id:encyclopedia-search-results")).toBe(true);
  expect(app.shows("id:encyclopedia-search-group-achievements")).toBe(true);
  expect(app.shows("id:encyclopedia-search-category-achievements")).toBe(true);
  expect(app.shows("id:encyclopedia-search-highlight")).toBe(true);
  await app.press("id:encyclopedia-search-category-achievements");
  expect(app.shows("id:encyclopedia-search-highlight")).toBe(true);

  await app.clear("encyclopedia-search");
  await app.type("encyclopedia-search", "秘境");
  expect(app.shows("id:encyclopedia-search-group-materials")).toBe(true);
  expect(app.shows("id:encyclopedia-search-group-domains")).toBe(true);
  for (const technical of [
    "GOOD",
    "GUID",
    "goodKey",
    "普通攻击",
    "标签",
    "数据包",
    "内部 ID",
    "SQLite",
    "DPAPI",
    "已缓存图片",
    "缓存命中",
    "离线占位",
  ]) {
    expect(app.texts().some((text) => text.includes(technical))).toBe(false);
  }

  for (const technical of ["HuTao", "10000046"]) {
    await app.clear("encyclopedia-search");
    await app.type("encyclopedia-search", technical);
    expect(app.shows("id:encyclopedia-search-results")).toBe(true);
    expect(app.shows("id:encyclopedia-search-empty")).toBe(true);
    expect(app.texts()).toContain(`没有找到与「${technical}」相关的资料`);
  }
  await app.press("id:encyclopedia-search-empty-clear");
  expect(app.shows("id:encyclopedia-list")).toBe(true);
  expect(app.shows("id:encyclopedia-search-results")).toBe(false);

  await app.type("encyclopedia-search", "胡桃");
  expect(app.shows("id:encyclopedia-search-results")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-search-results", { state: "gone" });
  expect(app.shows("id:encyclopedia-list")).toBe(true);
}, 120000);

windowsTest("inspects encyclopedia details with live calculations, traveler elements and nested return stack", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-encyclopedia");
  await app.type("encyclopedia-search", "胡桃");
  await app.waitFor("id:encyclopedia-result-characters-hutao");
  await app.press("id:encyclopedia-result-characters-hutao");
  await app.waitFor("id:encyclopedia-detail-characters-hutao");
  expect(app.shows("id:encyclopedia-detail-trail")).toBe(true);
  expect(app.shows("id:encyclopedia-hero-side")).toBe(true);
  expect(app.texts().join("\n")).toContain("角色 胡桃");
  expect(app.texts()).toContain("1210.7");

  await app.press("id:encyclopedia-level-quick-90");
  expect(app.texts()).toContain("15552.3");
  expect(app.texts()).toContain("106.4");
  expect(app.texts()).toContain("876.2");
  expect(app.texts().join("\n")).toContain("暴击伤害 38.4%");
  await app.press("id:encyclopedia-level-quick-40");
  expect(app.texts().some((text) => text.startsWith("等级 40 · 突破 1 阶"))).toBe(true);
  await app.press("id:encyclopedia-level-select");
  await app.waitFor("id:encyclopedia-level-menu");
  await app.scroll("id:encyclopedia-level-menu", 1000);
  await app.press("id:encyclopedia-level-37");
  expect(app.texts().some((text) => text.startsWith("等级 37 · 突破 1 阶"))).toBe(true);
  await app.press("id:encyclopedia-level-select");
  await app.press("id:encyclopedia-level-90");
  await app.press("id:encyclopedia-phase-6");
  expect(app.texts()).toContain("15552.3");

  await app.press("id:encyclopedia-character-tab-talents");
  await app.waitFor("id:encyclopedia-detail-talents");
  expect(app.shows("id:encyclopedia-talent-icon-0")).toBe(true);
  expect(app.shows("id:encyclopedia-passive-icon-0")).toBe(true);
  expect(app.texts().join("\n")).toContain("往生秘传枪法");
  expect(app.texts().join("\n")).toContain("蝶引来生");
  expect(app.texts().join("\n")).toContain("安神秘法");
  expect(app.texts().join("\n")).toContain("蝶隐之时");
  await app.press("id:encyclopedia-character-tab-constellations");
  expect(app.shows("id:encyclopedia-constellation-icon-1")).toBe(true);
  expect(app.shows("id:encyclopedia-constellation-6")).toBe(true);
  await app.press("id:encyclopedia-character-tab-materials");
  expect(app.shows("id:encyclopedia-detail-ascension-materials")).toBe(true);
  await app.press("id:encyclopedia-material-link-ascend1-silkflower");
  await app.waitFor("id:encyclopedia-detail-materials-silkflower");
  const materialTexts = app.texts().join("\n");
  expect(materialTexts).toContain("璃月区域特产");
  expect(materialTexts).toContain("在璃月如霓云般盛放的妖红之花");
  expect(app.shows("id:encyclopedia-link-characters-hutao")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-crumb-0")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  await app.waitFor("id:encyclopedia-detail-characters-hutao");
  await app.press("id:encyclopedia-character-tab-stats");
  expect(app.texts()).toContain("15552.3");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-result-characters-hutao")).toBe(true);

  await app.clear("encyclopedia-search");
  await app.type("encyclopedia-search", "「勤劳」的指引");
  await app.waitFor("id:encyclopedia-result-materials-guidetodiligence");
  await app.press("id:encyclopedia-result-materials-guidetodiligence");
  await app.waitFor("id:encyclopedia-detail-materials-guidetodiligence");
  const guideTexts = app.texts().join("\n");
  expect(guideTexts).toContain("角色天赋素材");
  expect(guideTexts).toContain("合成");
  expect(app.shows("id:encyclopedia-detail-domain")).toBe(true);
  await app.press("id:encyclopedia-link-domains-5259");
  await app.waitFor("id:encyclopedia-detail-domains-5259");
  expect(app.texts().join("\n")).toContain("太山府");
  await app.press("id:encyclopedia-detail-back");
  await app.waitFor("id:encyclopedia-detail-materials-guidetodiligence");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-result-materials-guidetodiligence")).toBe(true);

  await app.press("id:encyclopedia-tab-weapons");
  await app.type("encyclopedia-search", "护摩");
  await app.waitFor("id:encyclopedia-result-weapons-staffofhoma");
  await app.press("id:encyclopedia-result-weapons-staffofhoma");
  await app.waitFor("id:encyclopedia-detail-weapons-staffofhoma");
  expect(app.texts()).toContain("45.9");
  expect(app.shows("id:encyclopedia-weapon-appearance-ascension")).toBe(true);
  await app.press("id:encyclopedia-weapon-appearance-ascension");
  await app.waitFor("id:encyclopedia-hero-weapon-ascension");
  expect(app.shows("id:encyclopedia-hero-weapon-initial")).toBe(false);
  await app.press("id:encyclopedia-weapon-appearance-initial");
  await app.waitFor("id:encyclopedia-hero-weapon-initial");
  await app.press("id:encyclopedia-level-select");
  await app.press("id:encyclopedia-level-90");
  await app.press("id:encyclopedia-phase-6");
  expect(app.texts()).toContain("608.1");
  expect(app.texts().join("\n")).toContain("66.2%");
  await app.press("id:encyclopedia-refinement-5");
  expect(app.texts().join("\n")).toContain("生命值提升40%");

  // Traveler: seven pure element switches select one depot and its six constellations.
  await app.press("id:encyclopedia-tab-characters");
  await app.type("encyclopedia-search", "旅行者");
  await app.waitFor("id:encyclopedia-result-characters-aether");
  await app.press("id:encyclopedia-result-characters-aether");
  await app.waitFor("id:encyclopedia-detail-characters-aether");
  expect(app.shows("id:encyclopedia-traveler-elements")).toBe(true);
  for (const element of ["anemo", "geo", "electro", "hydro", "pyro", "cryo", "dendro"]) {
    expect(app.shows(`id:encyclopedia-traveler-element-${element}`)).toBe(true);
  }
  expect(app.accessibility("id:encyclopedia-traveler-element-anemo")?.selected).toBe(true);
  await app.press("id:encyclopedia-traveler-element-pyro");
  expect(app.accessibility("id:encyclopedia-traveler-element-pyro")?.selected).toBe(true);
  await app.press("id:encyclopedia-character-tab-constellations");
  for (let level = 1; level <= 6; level += 1) {
    expect(app.shows(`id:encyclopedia-constellation-${level}`)).toBe(true);
  }
  expect(app.shows("id:encyclopedia-constellation-7")).toBe(false);
  await app.press("id:encyclopedia-character-tab-talents");
  expect(app.shows("id:encyclopedia-talent-icon-0")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-0")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-1")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-2")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-3")).toBe(false);

  // Remaining categories stay inspectable in the detail desk.
  await app.clear("encyclopedia-search");
  const details = [
    ["artifacts", "deepwoodmemories", "套装效果", "artifact-sets"],
    ["domains", "4210", "忘却之峡", "domains"],
    ["enemies", "20010101", "草史莱姆", "enemies"],
    ["foods", "10000002", "食物效果", "foods"],
    ["crafts", "11001", "合成配方", "crafts"],
    ["achievements", "80001", "成就信息", "achievements"],
  ] as const;
  for (const [tab, slug, expected, category] of details) {
    await app.press(`id:encyclopedia-tab-${tab}`);
    await app.type("encyclopedia-search", slug === "4210"
      ? "霜凝祭坛"
      : slug === "20010101"
        ? "草史莱姆"
        : slug === "10000002"
          ? "红炉一点雪"
          : slug === "80001"
            ? "风与异乡人"
            : slug === "11001"
              ? "史莱姆清"
              : "深林的记忆");
    await app.waitFor(`id:encyclopedia-result-${category}-${slug}`);
    await app.press(`id:encyclopedia-result-${category}-${slug}`);
    await app.waitFor(`id:encyclopedia-detail-${category}-${slug}`);
    expect(app.texts().join("\n")).toContain(expected);
    if (category === "achievements") {
      expect(app.shows("id:encyclopedia-achievement-reward-icon")).toBe(true);
      expect(app.shows("id:encyclopedia-achievement-reward-amount")).toBe(true);
    }
    await app.press("id:encyclopedia-search-clear");
  }
}, 120000);
windowsTest("syncs light/dark theme and sidebar state between the topbar and Settings Appearance", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light" });
  expect(app.shows("id:launcher-topbar >> id:launcher-sidebar-toggle")).toBe(true);
  expect(app.shows("id:launcher-topbar >> text:Genshin-Go")).toBe(true);
  expect(app.shows("id:launcher-page-title >> text:首页")).toBe(true);
  expect(app.shows("id:launcher-topbar >> label:收起侧栏")).toBe(true);
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  const lightTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;

  await app.setColorScheme("dark");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  await app.setColorScheme("light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-theme-toggle");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  const darkTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;
  expect(darkTitleColor).not.toBe(lightTitleColor);

  await app.press("id:launcher-sidebar >> text:系统设置");
  expect(app.shows("id:launcher-page-title >> text:系统设置")).toBe(true);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(500);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(400);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);

  await app.press("id:theme-option-light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(500);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(400);
  expect(app.spanStyle("id:launcher-page-title >> text:系统设置").color).toBe(lightTitleColor);

  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(400);

  await app.press("id:sidebar-option-expanded");
  expect(app.shows("id:launcher-topbar >> label:收起侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);
});

windowsTest("keeps the topbar content row clear of platform inset overrides across viewports", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light" });
  const viewports = [
    [760, 600],
    [1040, 720],
    [1920, 1280],
  ] as const;
  for (const [width, height] of viewports) {
    await app.setViewport(width, height);
    await app.wait(120);
    const root = app.layout("id:launcher-root");
    const topbar = app.layout("id:launcher-topbar");
    const content = app.layout("id:launcher-topbar-content");
    const sidebar = app.layout("id:launcher-sidebar-toggle");
    const theme = app.layout("id:launcher-theme-toggle");
    if (!root || !topbar || !content || !sidebar || !theme) {
      throw new Error(`topbar layout missing at ${width}x${height}`);
    }
    expect(topbar.width).toBe(root.width);
    expect(topbar.height).toBe(48);
    expect(content.height).toBe(48);
    // The content row starts at the window's left edge on Windows, and its
    // right edge either reaches the window (headless / no caption buttons)
    // or stops exactly at NSH's 3 * 46pt caption button reserve. Anything in
    // between means app padding overrode the platform title-bar inset.
    expect(Math.abs(content.x)).toBeLessThanOrEqual(0.5);
    const contentRightGap = root.width - (content.x + content.width);
    expect(contentRightGap <= 0.5 || contentRightGap >= 3 * 46 - 0.5).toBe(true);
    // The 12px design edge spacing lives inside the content row.
    expect(content.x + content.width - (theme.x + theme.width)).toBeGreaterThanOrEqual(
      12 - 0.5,
    );
    expect(sidebar.x).toBeGreaterThanOrEqual(12 - 0.5);
    expect(theme.y).toBeGreaterThanOrEqual(0);
    expect(theme.y + theme.height).toBeLessThanOrEqual(48);
  }
});

windowsTest("rebuilds Settings with four grouped tabs, two-column cards and no fake read-only fields", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.texts()).not.toContain("备份与恢复");
  expect(app.shows("id:settings-tab-backup")).toBe(false);
  expect(app.shows("id:settings-tab-library")).toBe(false);
  expect(app.shows("id:settings-tab-general")).toBe(true);
  expect(app.shows("id:settings-tab-storage")).toBe(true);
  expect(app.shows("id:settings-tab-update")).toBe(true);
  expect(app.shows("id:settings-tab-about")).toBe(true);
  expect(app.texts()).toContain("通用与启动");
  expect(app.texts()).toContain("存储与资料");
  expect(app.texts()).toContain("应用更新");
  expect(app.texts()).toContain("关于与致谢");
  expect(app.shows("id:settings-general")).toBe(true);
  expect(app.texts()).not.toContain("简体中文");
  expect(app.texts()).not.toContain("显示首页");
  expect(app.texts()).not.toContain("管理员权限");
  expect(app.texts()).not.toContain("高级选项");
  expect(app.shows("id:settings-advanced-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-section")).toBe(false);
  expect(app.texts()).toContain("外观与窗口");
  expect(app.texts()).toContain("启动与权限");
  expect(app.shows("id:startup-close-quit")).toBe(true);
  expect(app.shows("id:startup-close-tray")).toBe(true);
  expect(app.shows("id:startup-launch-at-login")).toBe(true);
  expect(app.shows("id:startup-login-status")).toBe(true);
  const refresh = app.layout("id:startup-login-refresh");
  expect(refresh?.width).toBe(30);
  expect(refresh?.height).toBe(30);
  expect(app.shows("id:startup-launch-as-admin")).toBe(true);
  expect(app.shows("id:startup-admin-label >> text:管理员启动")).toBe(true);
  expect(app.shows("id:startup-admin-restart")).toBe(false);
  expect(app.shows("id:settings-window-size")).toBe(true);
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("本地数据大小");
  expect(app.shows("id:settings-export-diagnostics")).toBe(false);

  const generalIndicator = app.viewStyle("id:settings-tab-indicator-general")?.backgroundColor;
  const storageIndicator = app.viewStyle("id:settings-tab-indicator-storage")?.backgroundColor;
  expect(generalIndicator).toBeTruthy();
  expect(generalIndicator).not.toBe(storageIndicator);

  await app.press("id:settings-tab-update");
  expect(app.shows("id:update-version")).toBe(true);
  expect(app.texts().some(t => t.startsWith("当前版本 "))).toBe(true);
  expect(app.shows("id:update-channel-stable")).toBe(true);
  expect(app.shows("id:update-channel-beta")).toBe(true);
  expect(app.shows("id:update-auto-check")).toBe(true);
  expect(app.shows("id:update-check")).toBe(true);
  expect(app.shows("id:update-status")).toBe(true);
  expect(app.shows("id:update-message")).toBe(false);
  expect(app.shows("id:settings-reset-update-state")).toBe(true);
  expect(app.shows("id:encyclopedia-auto-check")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("资料包会自动检查更新");

  await app.press("id:settings-tab-storage");
  expect(app.viewStyle("id:settings-tab-indicator-storage")?.backgroundColor).toBeTruthy();
  expect(app.shows("id:settings-storage")).toBe(true);
  expect(app.texts()).toContain("游戏资料包");
  expect(app.texts()).toContain("图片缓存");
  expect(app.texts()).toContain("存储位置");
  expect(app.texts()).toContain("本地诊断");
  expect(app.shows("id:encyclopedia-auto-check")).toBe(true);
  expect(app.shows("id:encyclopedia-reset")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("重置会删除已下载的资料包");
  expect(app.texts()).toContain("当前资料版本");
  expect(app.texts().some(t => t.startsWith("已用 "))).toBe(true);
  expect(app.texts()).toContain("缓存空间上限");
  expect(app.texts()).toContain("已用 0.0 MB / 256 MB");
  expect(app.shows("id:settings-database-size")).toBe(true);
  expect(app.shows("id:settings-data-directory")).toBe(true);
  expect(app.shows("id:settings-log-directory")).toBe(true);
  expect(app.shows("id:settings-copy-data-directory")).toBe(true);
  expect(app.shows("id:settings-copy-log-directory")).toBe(true);
  expect(app.count("id:settings-open-log-directory")).toBe(1);
  expect(app.shows("id:settings-open-data-directory")).toBe(true);
  expect(app.shows("id:settings-export-diagnostics")).toBe(true);
  expect(app.shows("id:log-level")).toBe(true);
  expect(app.enabled("id:image-cache-clear")).toBe(false);
  await app.press("id:image-cache-limit-512");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");
  const selectedLimit = app.spanStyle("id:image-cache-limit-512 >> text:512 MB");
  const unselectedLimit = app.spanStyle("id:image-cache-limit-128 >> text:128 MB");
  expect(selectedLimit?.color).toBeTruthy();
  expect(selectedLimit?.color).not.toBe(unselectedLimit?.color);
  // With an empty cache the clear action is disabled, so no receipt is shown.
  expect(app.texts()).not.toContain("已清理图片缓存");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");

  await app.press("id:settings-tab-about");
  expect(app.texts()).toContain("Genshin-Go");
  for (const name of ["theBowja/genshin-db", "SnapHutaoRemasteringProject/Snap.Metadata", "frzyc/genshin-optimizer", "DimbreathBot/AnimeGameData", "auto-artifactarium"]) {
    expect(app.texts()).toContain(name);
  }
  expect(app.spanStyle("id:about-license-genshin-db >> text:theBowja/genshin-db").fontWeight).toBe(600);
  expect(app.texts().filter(t => t === "MIT License")).toHaveLength(4);
  expect(app.texts().filter(t => t === "数据致谢")).toHaveLength(1);
  expect(app.shows("id:about-license-anime-game-data")).toBe(true);
  expect(app.shows("id:about-license-anime-game-data-badge")).toBe(true);
  expect(app.shows("id:about-env-language >> text:简体中文")).toBe(true);
  expect(app.shows("id:about-env-startup >> text:显示首页")).toBe(true);
  expect(app.shows("id:about-env-library")).toBe(true);
  expect(app.shows("id:about-env-permission")).toBe(true);
  expect(app.shows("id:about-export-diagnostics")).toBe(true);
  expect(app.shows("id:about-open-release")).toBe(true);
  expect(app.texts().some(t => t.startsWith("版本 "))).toBe(true);
  expect(app.texts().join("\n")).not.toContain("本地优先的原神记录与养成工作台");

  for (const colorScheme of ["light", "dark"] as const) {
    await app.setColorScheme(colorScheme);
    for (const collapsed of [false, true]) {
      const expanded = app.shows("id:launcher-topbar >> label:收起侧栏");
      if (expanded !== !collapsed) {
        await app.press("id:launcher-sidebar-toggle");
      }
      await app.press("id:settings-tab-general");
      expect(app.shows("id:settings-tab-general")).toBe(true);
      expect(app.shows("id:settings-tab-storage")).toBe(true);
      expect(app.shows("id:settings-tab-update")).toBe(true);
      expect(app.shows("id:settings-tab-about")).toBe(true);
      await app.press("id:settings-tab-update");
      expect(app.shows("id:update-auto-check")).toBe(true);
      expect(app.texts().join("\n")).not.toContain("资料包会自动检查更新");
      await app.press("id:settings-tab-storage");
      expect(app.shows("id:encyclopedia-auto-check")).toBe(true);
      await app.press("id:settings-tab-about");
      expect(app.shows("id:about-license-genshin-db")).toBe(true);
      expect(app.shows("id:about-license-snap-metadata")).toBe(true);
      expect(app.shows("id:about-license-genshin-optimizer")).toBe(true);
      expect(app.shows("id:about-license-anime-game-data")).toBe(true);
      expect(app.shows("id:about-license-auto-artifactarium")).toBe(true);
      expect(app.texts().filter(t => t === "MIT License")).toHaveLength(4);
      expect(app.texts().filter(t => t === "数据致谢")).toHaveLength(1);
      await app.press("id:settings-tab-general");
      expect(app.texts()).not.toContain("备份与恢复");
      expect(app.viewStyle("id:settings-tab-indicator-general")?.backgroundColor).toBeTruthy();
    }
  }

  const reopened = await open(".", { width: 1040, height: 900 });
  await reopened.press("id:nav-settings");
  await reopened.press("id:settings-tab-storage");
  expect(reopened.texts()).toContain("已用 0.0 MB / 512 MB");
  const reopenedSelected = reopened.spanStyle("id:image-cache-limit-512 >> text:512 MB");
  const reopenedUnselected = reopened.spanStyle("id:image-cache-limit-128 >> text:128 MB");
  expect(reopenedSelected?.color).toBeTruthy();
  expect(reopenedSelected?.color).not.toBe(reopenedUnselected?.color);

  await reopened.press("id:settings-tab-general");
  await reopened.press("id:sidebar-option-expanded");
  await reopened.press("id:theme-option-system");
});

windowsTest("drives the Updates tab through ready, skipped, failed and up-to-date states", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-update");

  const current = app.texts().find(text => text.startsWith("当前版本 "));
  expect(current).toBeTruthy();
  const match = /当前版本 (\d+)\.(\d+)\.(\d+)/.exec(current!);
  expect(match).toBeTruthy();
  const nextVersion = `${match![1]}.${match![2]}.${Number(match![3]) + 1}`;
  expect(app.texts()).toContain("尚未检查更新");
  const primaryBg = resolvedColor(LIGHT.primaryBg);
  expect(app.viewStyle("id:update-check")?.backgroundColor?.toLowerCase()).toBe(primaryBg);
  expect(app.viewStyle("id:settings-reset-update-state")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.startsWith(`版本 ${nextVersion} 已下载`)));
  expect(app.shows("id:update-install")).toBe(true);
  expect(app.shows("id:update-install-on-quit")).toBe(true);
  expect(app.shows("id:update-skip")).toBe(true);
  expect(app.viewStyle("id:update-install")?.backgroundColor?.toLowerCase()).toBe(primaryBg);
  expect(app.viewStyle("id:update-install-on-quit")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  expect(app.viewStyle("id:update-check")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  expect(app.viewStyle("id:update-skip")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  await app.press("id:update-notes-toggle");
  expect(app.shows("id:update-notes")).toBe(true);
  expect(app.texts()).toContain("离线夹具更新说明");
  expect(app.texts().join("\n")).not.toContain("manifest");
  expect(app.texts().join("\n")).not.toContain("SHA-256");

  await app.press("id:update-skip");
  await app.waitUntil(() => app.texts().some(text => text === `已跳过版本 ${nextVersion}`));
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-install-on-quit")).toBe(false);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.includes("更新未完成")));
  expect(app.shows("id:update-message")).toBe(true);
  const alerts = accessibilityNodes(app.accessibility("id:settings-updates")).filter(
    node => node.role === "alert",
  );
  expect(alerts.length).toBe(1);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.includes("检查更新超时")));
  expect(app.shows("id:update-message")).toBe(true);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text === "已是最新版本"));
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-message")).toBe(false);
  expect(app.shows("id:update-status >> text:已是最新版本")).toBe(true);
  await waitReceipt(app, "已是最新版本");

  await app.press("id:update-channel-beta");
  expect(app.shows("id:update-beta-dialog")).toBe(true);
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("切换到体验版通道并重新检查更新");
  expect(app.texts()).toContain("体验版可能不稳定");
  expect(app.texts()).toContain("可随时回滚或切回稳定版");
  await app.press("id:update-beta-cancel");
  expect(app.shows("id:update-beta-dialog")).toBe(false);
  expect(app.spanStyle("id:update-channel-stable >> text:稳定版").fontWeight).toBe(500);

  await app.press("id:update-channel-beta");
  await app.press("id:update-beta-accept");
  await app.waitUntil(
    () => app.spanStyle("id:update-channel-beta >> text:体验版").fontWeight === 500,
  );
  await app.waitUntil(
    () => app.texts().some(text => text === "通道最新版本 0.0.1-beta.20261201.1 低于当前版本"),
  );
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-notes-toggle")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("离线夹具旧体验版说明");
  // Let the confirmation modal finish its fade-out before clicking the page beneath it.
  await app.wait(300);
  await app.press("id:update-channel-stable");
  await app.waitUntil(
    () => app.spanStyle("id:update-channel-stable >> text:稳定版").fontWeight === 500,
  );
  await app.waitUntil(() => app.texts().some(text => text === "已是最新版本"));
  expect(app.shows("id:update-notes-toggle")).toBe(false);
  await app.wait(300);

  const enabledColor = app.viewStyle("id:update-auto-check")?.backgroundColor;
  await app.press("id:update-auto-check");
  await app.waitUntil(
    () => app.viewStyle("id:update-auto-check")?.backgroundColor !== enabledColor,
  );
  await app.press("id:update-auto-check");
  await app.waitUntil(
    () => app.viewStyle("id:update-auto-check")?.backgroundColor === enabledColor,
  );
});

windowsTest("persists theme, sidebar and encyclopedia auto-check across restarts", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  await app.press("id:theme-option-dark");
  await app.press("id:sidebar-option-collapsed");
  await app.press("id:settings-tab-storage");
  const enabledColor = app.viewStyle("id:encyclopedia-auto-check")?.backgroundColor;
  expect(enabledColor).toBeTruthy();
  await app.press("id:encyclopedia-auto-check");
  const disabledColor = app.viewStyle("id:encyclopedia-auto-check")?.backgroundColor;
  expect(disabledColor).not.toBe(enabledColor);

  const reopened = await open(".", { width: 1040, height: 900 });
  expect(reopened.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  expect(reopened.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  await reopened.press("id:nav-settings");
  await reopened.press("id:settings-tab-storage");
  expect(reopened.viewStyle("id:encyclopedia-auto-check")?.backgroundColor).toBe(disabledColor);

  // Leave shared test data in the default appearance for later tests.
  await reopened.press("id:settings-tab-general");
  await reopened.press("id:sidebar-option-expanded");
  await reopened.press("id:theme-option-system");
  await reopened.press("id:settings-tab-storage");
  await reopened.press("id:encyclopedia-auto-check");
  expect(reopened.viewStyle("id:encyclopedia-auto-check")?.backgroundColor)
    .not.toBe(disabledColor);
});

windowsTest("checks encyclopedia updates through the local fixture and keeps offline data on failure", async () => {
  const fixtureVersion = "9.9-fixture";
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-storage");
  expect(app.texts()).toContain("内置资料包");
  const bundledVersion = app.texts().find((line) => /^\d+\.\d+$/.test(line)) ?? "";
  expect(bundledVersion).not.toBe("");
  expect(bundledVersion).not.toBe(fixtureVersion);
  expect(app.texts()).toContain(bundledVersion);
  await app.press("id:encyclopedia-refresh");
  await waitReceipt(app, `资料包已更新到版本 ${fixtureVersion}`);
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);
  expect(app.texts()).not.toContain(bundledVersion);
  expect(app.texts()).not.toContain("尚未检查");
  expect(app.shows("id:encyclopedia-warning")).toBe(false);

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("新资料包暂时不可用")));
  expect(app.shows("id:encyclopedia-warning")).toBe(true);
  expect(app.texts().join("\n")).toContain(`已继续使用在线更新（版本 ${fixtureVersion}）`);
  expect(app.texts().join("\n")).not.toContain("SHA-256");
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("检查更新超时")));
  expect(app.texts().join("\n")).toContain(`已继续使用在线更新（版本 ${fixtureVersion}）`);
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-reset");
  expect(app.shows("id:encyclopedia-reset-dialog")).toBe(true);
  expect(app.texts()).toContain("确认重置资料包缓存？");
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("删除已下载的资料包缓存");
  expect(app.texts()).toContain("回退到内置资料包");
  expect(app.texts()).toContain("图片缓存");
  expect(app.texts()).toContain(fixtureVersion);
  await app.press("id:encyclopedia-reset-cancel");
  expect(app.shows("id:encyclopedia-reset-dialog")).toBe(false);
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-reset");
  await app.press("id:encyclopedia-reset-confirm");
  await waitReceipt(app, "已重置资料包缓存，当前使用内置资料");
  expect(app.texts()).toContain("内置资料包");
  expect(app.texts()).toContain(bundledVersion);
  expect(app.texts()).not.toContain(fixtureVersion);
});

windowsTest("tracks custom window size drafts, inline validation and receipts through TSX settings", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.shows("id:settings-window-size")).toBe(true);
  expect(app.shows("id:window-size-1920x1280")).toBe(true);
  expect(app.shows("id:window-size-1280x720")).toBe(true);
  expect(app.shows("id:window-size-custom")).toBe(true);
  expect(app.texts().join("\n")).toContain("默认 1920 × 1280");
  expect(app.texts().join("\n")).toContain("最小 760 × 600");
  expect(app.texts().join("\n")).toContain("下次启动生效");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.press("id:window-size-1280x720");
  await waitReceipt(app, "窗口大小已保存为 1280 × 720，下次启动生效");
  expect(app.spanStyle("id:window-size-1280x720 >> text:1280 × 720").fontWeight).toBe(500);
  expect(app.value("id:window-size-width-input")).toBe("1280");
  expect(app.value("id:window-size-height-input")).toBe("720");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "100");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "80");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.texts()).toContain("未保存更改");
  expect(app.shows("id:window-size-revert")).toBe(true);
  expect(app.enabled("id:window-size-save")).toBe(true);
  await app.press("id:window-size-save");
  await waitReceipt(app, "窗口大小已按允许范围调整为 760 × 600，下次启动生效");
  expect(app.value("id:window-size-width-input")).toBe("760");
  expect(app.value("id:window-size-height-input")).toBe("600");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "abc");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "600");
  expect(app.shows("id:window-size-width-error")).toBe(true);
  expect(app.texts()).toContain("窗口宽度需为正整数像素");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.enabled("id:window-size-save")).toBe(false);
  expect(
    app.viewStyle("id:window-size-width-input-shell")?.borderColors?.[0]?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.dangerInk));
  await app.press("id:window-size-revert");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.shows("id:window-size-width-error")).toBe(false);
  expect(app.value("id:window-size-width-input")).toBe("760");
  expect(app.value("id:window-size-height-input")).toBe("600");
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "1360");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "768");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.shows("id:window-size-height-error")).toBe(false);
  await app.press("id:window-size-save");
  await waitReceipt(app, "窗口大小已保存为 1360 × 768，下次启动生效");
  expect(app.spanStyle("id:window-size-custom >> text:自定义").fontWeight).toBe(500);
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);

  const reopened = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await reopened.press("id:nav-settings");
  expect(reopened.value("id:window-size-width-input")).toBe("1360");
  expect(reopened.value("id:window-size-height-input")).toBe("768");
  expect(reopened.shows("id:window-size-message")).toBe(false);
  expect(reopened.shows("id:window-size-dirty-bar")).toBe(false);
  expect(reopened.enabled("id:window-size-save")).toBe(false);
  await reopened.press("id:window-size-1920x1280");
  await waitReceipt(reopened, "窗口大小已保存为 1920 × 1280，下次启动生效");
});

windowsTest("keeps log level and update-state reset permanently visible without advanced options", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.shows("id:startup-login-status")).toBe(true);
  await app.press("id:startup-login-refresh");
  expect(app.shows("id:settings-startup-learn-more-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-section")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("隔离数据目录");
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  expect(app.texts().join("\n")).not.toContain("高级选项");

  await app.press("id:settings-tab-storage");
  expect(app.shows("id:settings-data-directory")).toBe(true);
  expect(app.shows("id:settings-log-directory")).toBe(true);
  expect(app.shows("id:settings-export-diagnostics")).toBe(true);
  expect(app.count("id:settings-open-log-directory")).toBe(1);
  expect(app.shows("id:log-level")).toBe(true);
  await app.scroll("id:launcher-settings-scroll", 1600);
  await app.press("id:log-level-debug");
  await app.waitUntil(() =>
    app.spanStyle("id:log-level-debug >> text:调试").fontWeight === 500,
  );
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  await app.scroll("id:launcher-settings-scroll", -2000);

  await app.press("id:settings-tab-update");
  expect(app.shows("id:settings-reset-update-state")).toBe(true);
  await app.press("id:settings-reset-update-state");
  expect(app.shows("id:update-state-reset-dialog")).toBe(true);
  expect(app.texts()).toContain("确认重置更新状态？");
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("删除更新状态文件，下次启动重新检查更新");
  expect(app.texts()).toContain("已下载的安装包");
  await app.press("id:update-state-reset-cancel");
  expect(app.shows("id:update-state-reset-dialog")).toBe(false);

  await app.press("id:settings-reset-update-state");
  await app.press("id:update-state-reset-confirm");
  await waitReceiptMatching(
    app,
    (text) =>
      (text.includes("已重置更新状态") || text.includes("没有可重置的更新状态")) &&
      text.includes("个已下载安装包"),
  );
  expect(app.shows("id:update-state-reset-dialog")).toBe(false);

  await app.press("id:settings-tab-storage");
  await app.scroll("id:launcher-settings-scroll", 1600);
  await app.press("id:log-level-info");
  await app.waitUntil(() =>
    app.spanStyle("id:log-level-info >> text:信息").fontWeight === 500,
  );
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  await app.scroll("id:launcher-settings-scroll", -2000);
});

windowsTest("lays out Settings as symmetric two-column panels within the 1440px ceiling", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await app.press("id:nav-settings");
  const shell = app.layout("id:launcher-page-shell");
  if (!shell) throw new Error("settings shell missing");
  expect(Math.abs(shell.width - 1440)).toBeLessThanOrEqual(1);

  const appearance = app.layout("id:settings-card-appearance");
  const startup = app.layout("id:settings-card-startup");
  if (!appearance || !startup) throw new Error("general settings cards missing");
  expect(startup.x).toBeGreaterThanOrEqual(appearance.x + appearance.width);
  expect(Math.abs(appearance.y - startup.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(appearance.width - startup.width)).toBeLessThanOrEqual(1);
  expect(app.viewStyle("id:settings-card-appearance")?.boxShadow ?? []).toEqual([]);
  expect(app.viewStyle("id:settings-card-startup")?.boxShadow ?? []).toEqual([]);
  expect(app.viewStyle("id:window-size-save")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );

  await app.press("id:settings-tab-storage");
  const encyclopedia = app.layout("id:settings-card-encyclopedia");
  const imageCache = app.layout("id:settings-card-image-cache");
  const locations = app.layout("id:settings-card-storage-locations");
  const diagnostics = app.layout("id:settings-card-local-diagnostics");
  if (!encyclopedia || !imageCache || !locations || !diagnostics) {
    throw new Error("storage settings cards missing");
  }
  expect(Math.abs(encyclopedia.y - imageCache.y)).toBeLessThanOrEqual(1);
  expect(imageCache.x).toBeGreaterThanOrEqual(encyclopedia.x + encyclopedia.width);
  expect(Math.abs(encyclopedia.width - imageCache.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(locations.y - diagnostics.y)).toBeLessThanOrEqual(1);
  expect(diagnostics.x).toBeGreaterThanOrEqual(locations.x + locations.width);
  expect(Math.abs(locations.width - diagnostics.width)).toBeLessThanOrEqual(1);
  expect(locations.y).toBeGreaterThanOrEqual(encyclopedia.y + encyclopedia.height);

  await app.press("id:settings-tab-update");
  const updateCard = app.layout("id:settings-card-update");
  const maintenance = app.layout("id:settings-card-update-maintenance");
  if (!updateCard || !maintenance) throw new Error("update settings cards missing");
  expect(Math.abs(updateCard.y - maintenance.y)).toBeLessThanOrEqual(1);
  expect(maintenance.x).toBeGreaterThanOrEqual(updateCard.x + updateCard.width);
  expect(Math.abs(updateCard.width - maintenance.width)).toBeLessThanOrEqual(1);

  await app.press("id:settings-tab-about");
  const environment = app.layout("id:settings-card-environment");
  const aboutApp = app.layout("id:settings-card-about-app");
  const licenses = app.layout("id:settings-card-licenses");
  if (!environment || !aboutApp || !licenses) throw new Error("about settings cards missing");
  expect(aboutApp.y).toBeGreaterThanOrEqual(environment.y + environment.height);
  expect(Math.abs(aboutApp.y - licenses.y)).toBeLessThanOrEqual(1);
  expect(licenses.x).toBeGreaterThanOrEqual(aboutApp.x + aboutApp.width);
  expect(Math.abs(aboutApp.width - licenses.width)).toBeLessThanOrEqual(1);
  const language = app.layout("id:about-env-language");
  const startupPage = app.layout("id:about-env-startup");
  const libraryEnv = app.layout("id:about-env-library");
  const permission = app.layout("id:about-env-permission");
  if (!language || !startupPage || !libraryEnv || !permission) {
    throw new Error("environment summary cells missing");
  }
  expect(Math.abs(language.y - startupPage.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(language.y - libraryEnv.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(language.y - permission.y)).toBeLessThanOrEqual(1);
  expect(startupPage.x).toBeGreaterThanOrEqual(language.x + language.width);
  expect(libraryEnv.x).toBeGreaterThanOrEqual(startupPage.x + startupPage.width);
  expect(permission.x).toBeGreaterThanOrEqual(libraryEnv.x + libraryEnv.width);
  const db1 = app.layout("id:about-license-genshin-db");
  const db2 = app.layout("id:about-license-snap-metadata");
  if (!db1 || !db2) throw new Error("license grid missing");
  expect(Math.abs(db1.y - db2.y)).toBeLessThanOrEqual(1);
  expect(db2.x).toBeGreaterThanOrEqual(db1.x + db1.width);
  expect(app.viewStyle("id:about-license-genshin-db-badge")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(
    app.viewStyle("id:about-license-genshin-db-badge")?.borderColors?.map((c) => c.toLowerCase()),
  ).toEqual([
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
  ]);
  expect(app.viewStyle("id:about-license-genshin-db-badge")?.boxShadow ?? []).toEqual([]);
});

windowsTest("preserves collapsed sidebar tooltips, active highlight, bottom Settings, and theme across pages", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light", clock: {}, platform: "web" });
  const lightTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;

  await app.setColorScheme("dark");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  await app.setColorScheme("light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-theme-toggle");
  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.shows("id:launcher-sidebar >> text:游戏管理")).toBe(false);
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-settings")).toBe(true);

  await app.hover("id:nav-game");
  await app.wait(200);
  expect(app.texts()).toContain("游戏管理");

  await app.hover("id:nav-encyclopedia");
  await app.wait(200);
  expect(app.texts()).toContain("游戏资料库");

  await app.hover("id:nav-plugins");
  await app.wait(200);
  expect(app.texts()).toContain("插件管理");

  await app.hover("id:nav-settings");
  await app.wait(200);
  expect(app.texts()).toContain("系统设置");

  const darkTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;
  expect(darkTitleColor).not.toBe(lightTitleColor);

  for (const [id, title] of [
    ["nav-wishes", "祈愿分析"],
    ["nav-inventory", "背包仓库"],
    ["nav-achievements", "成就管理"],
    ["nav-encyclopedia", "游戏资料库"],
    ["nav-plugins", "插件管理"],
    ["nav-settings", "系统设置"],
  ] as const) {
    await app.press(`id:${id}`);
    expect(app.shows(`id:launcher-page-title >> text:${title}`)).toBe(true);
    expect(app.spanStyle(`id:launcher-page-title >> text:${title}`).color).toBe(darkTitleColor);
    expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
    expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  }

  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(500);

  // Leave shared test data expanded and light for later tests.
  await app.press("id:launcher-theme-toggle");
  await app.press("id:launcher-sidebar-toggle");
});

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

windowsTest("applies the four ascension phases of a one-star weapon", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450226");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-weapon");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("weapon-growth-search", "无锋剑");
  await app.waitFor("id:weapon-growth-search-item-11101");
  await app.press("id:weapon-growth-search-item-11101");
  await app.clear("weapon-growth-current-level");
  await app.type("weapon-growth-current-level", "60");
  await app.clear("weapon-growth-current-phase");
  await app.type("weapon-growth-current-phase", "3");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "60");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "4");
  expect(app.texts()).toContain("需求 1 · 库存 0 · 缺口 1");
  expect(app.texts()).toContain("需求 10000 · 库存 0 · 缺口 10000");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "71");
  await app.waitFor("目标状态：此突破阶段的等级须为 60 至 70");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "5");
  await app.waitFor("目标状态：突破阶段须为 0 至 4");
}, 60000);

windowsTest("plans the Exaiphanes Blade's quest levels without enhancement materials", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450227");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-weapon");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("weapon-growth-search", "星锋剑");
  await app.waitFor("id:weapon-growth-search-item-11521");
  await app.press("id:weapon-growth-search-item-11521");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "2");
  await app.waitFor("目标状态：此阶段的等级须为 40");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "40");
  await app.waitFor("无需养成材料");
  await app.press("保存养成计划");
  await app.waitFor("id:growth-plan-weapon-growth-11521-step-level-value");
  expect(app.texts()).toContain("1 → 40");
}, 60000);

windowsTest("counts experience-book rounding at ascension caps", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await createUidSpace(app, "123450223");
  await app.press("id:nav-profile");
  await app.press("养成计划");
  await app.press("id:growth-tab-character");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-item-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "22");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  expect(app.texts()).toContain("角色经验 · 需求 151850");
  expect(app.texts()).toContain("经验书折算 · 需求 153000 · 缺口 153000");
  expect(app.texts()).toContain("需求 50600 · 库存 0 · 缺口 50600");

  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "0");
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");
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

windowsTest("confirms plugin injection toggle and persists master switch across restarts", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  expect(app.shows("id:launcher-page-title >> text:插件管理")).toBe(true);
  expect(app.shows("id:plugins-master-bar")).toBe(true);
  expect(app.shows("id:plugins-list-panel")).toBe(true);
  expect(app.shows("id:plugins-inspector")).toBe(true);
  expect(app.shows("id:plugins-risk-card")).toBe(false);
  expect(app.shows("id:plugins-builtin-agent")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-get")).toBe(true);
  expect(app.shows("id:plugins-empty-state")).toBe(true);
  expect(app.shows("id:plugins-filter")).toBe(true);
  expect(app.shows("id:plugins-search")).toBe(false);

  const offSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(offSwitchColor).toBeTruthy();
  // The built-in agent switch stays visibly neutral while the master switch is off.
  expect(app.viewStyle("id:plugin-toggle-GenshinGoAgent")?.backgroundColor).toBe(offSwitchColor);
  const copy = app.texts().join("\n");
  // 内部实现细节与规格明确禁止的旧文案；产品词由各自功能用例正向覆盖。
  for (const forbidden of ["[General]", "plugins-state.json", "跨重启保持", "扩展", "插件设置"]) {
    expect(copy).not.toContain(forbidden);
  }

  await app.press("id:plugins-risk-link");
  await app.waitFor("id:plugins-risk-popover");
  expect(app.texts().some((line) => line.includes("注入第三方插件需要管理员权限"))).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-risk-popover", { state: "gone" });

  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("开启插件注入？");

  await app.press("id:plugins-confirm-cancel");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);
  await app.wait(300);

  // Keyboard focus, Enter/Escape and Tab trapping are verified in the real
  // Windows window test; here the mouse path confirms the same destructive
  // action only runs after explicit confirmation.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offSwitchColor,
  );
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-open-folder")).toBe(true);
  expect(app.texts()).toContain("尚未安装游戏插件");
  const onSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(app.viewStyle("id:plugin-toggle-GenshinGoAgent")?.backgroundColor).toBe(onSwitchColor);

  const reopenedOn = await open(".", { width: 1040, height: 800 });
  await reopenedOn.press("id:nav-plugins");
  await reopenedOn.waitUntil(() => reopenedOn.shows("id:plugins-management-area"));
  expect(reopenedOn.shows("id:plugin-row-GenshinGoAgent")).toBe(true);

  await reopenedOn.press("id:plugins-injection-switch");
  await reopenedOn.waitUntil(
    () => reopenedOn.viewStyle("id:plugins-injection-switch")?.backgroundColor === offSwitchColor,
  );
  expect(reopenedOn.shows("id:plugins-management-area")).toBe(true);
  expect(reopenedOn.shows("id:plugins-confirm-dialog")).toBe(false);

  const reopenedOff = await open(".", { width: 1040, height: 800 });
  await reopenedOff.press("id:nav-plugins");
  await reopenedOff.waitUntil(
    () => reopenedOff.viewStyle("id:plugins-injection-switch")?.backgroundColor === offSwitchColor,
  );
  expect(reopenedOff.shows("id:plugins-management-area")).toBe(true);
});

windowsTest("installs plugins from the preset catalog, direct link, and local zips with safe rejection", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  await openPluginInjection(app);
  await app.wait(300);

  // 预置仓库：夹具目录列出 .zip 资产、版本、体积、摘要与更新比对状态。
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  expect(app.shows("id:plugins-get-tab-catalog")).toBe(true);
  expect(app.shows("id:plugins-url-input")).toBe(false);
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));
  expect(app.texts()).toContain("FufuUnlockerIsland.zip");
  expect(app.texts()).toContain("FufuWrappedPlugin.zip");
  expect(app.texts()).toContain("ConfigProbe.zip");
  expect(app.shows("id:plugins-asset-meta-0")).toBe(true);
  expect(app.texts().some((line) => line.includes("版本 1.0.0"))).toBe(true);
  expect(app.shows("id:plugins-asset-summary-0")).toBe(true);
  expect(app.texts().some((line) => line.includes("解锁帧率与画质限制"))).toBe(true);

  // Three tabs switch cleanly inside the 680px dialog.
  await app.press("id:plugins-get-tab-url");
  expect(app.shows("id:plugins-url-label >> text:直链地址")).toBe(true);
  expect(app.shows("id:plugins-url-field >> label:直链地址")).toBe(true);
  expect(app.shows("id:plugins-local-input")).toBe(false);
  await app.press("id:plugins-get-tab-local");
  expect(app.shows("id:plugins-local-label >> text:本地路径")).toBe(true);
  expect(app.shows("id:plugins-local-field >> label:本地路径")).toBe(true);
  expect(app.shows("id:plugins-url-input")).toBe(false);
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));

  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:已安装"), {
    timeout: 15000,
  });
  expect(app.shows("id:plugins-asset-install-0 >> text:重新安装")).toBe(true);
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);
  expect(app.texts().some((line) => line.includes("预置仓库"))).toBe(true);
  expect(app.texts().some((line) => line.includes("v1.0.0"))).toBe(true);
  expect(app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor)
    .toBe(app.viewStyle("id:plugins-injection-switch")?.backgroundColor);

  // 直链导入先做本地格式校验，合法外部直链必须经过二次确认。
  await app.press("id:plugins-get");
  await app.press("id:plugins-get-tab-url");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-v2.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("http(s) 直链")));
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(false);
  await app.clear("plugins-url-input");
  await app.type("plugins-url-input", "https://example.com/plugin.zip");
  await app.press("id:plugins-url-install");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("下载并安装外部插件？");
  expect(app.texts().some(t => t.includes("https://example.com/plugin.zip"))).toBe(true);
  await app.press("id:plugins-url-confirm-cancel");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // 本地导入：v2 压缩包以同名外置目录更新插件，程序文件替换为 2.0.0。
  await app.press("id:plugins-get-tab-local");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-v2.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:覆盖更新"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);
  expect(app.texts().some((line) => line.includes("v2.0.0"))).toBe(true);
  expect(app.texts().some((line) => line.includes("本地"))).toBe(true);
  expect(app.texts().some((line) => line.includes("v1.0.0"))).toBe(false);

  // 本地导入：单层外置目录压缩包安装为独立插件。
  await app.press("id:plugins-get");
  await app.press("id:plugins-get-tab-local");
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-wrapped.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-1 >> text:已安装"), {
    timeout: 15000,
  });

  // 非法包：缺少入口 dll、路径穿越与损坏压缩包均给出明确提示，不污染插件列表。
  await app.press("id:plugins-get-tab-local");
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-broken.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("缺少入口 .dll 或 config.ini")));
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-traversal.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("不安全路径")));
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-corrupt.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("已损坏")));
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugin-row-FufuWrappedPlugin")).toBe(true);
  expect(app.texts()).not.toContain("plugin-fufu-broken");
  expect(app.texts()).not.toContain("CorruptPlugin");

  // 重启后插件列表与默认开启的独立开关保持不变。
  const reopened = await open(".", { width: 1040, height: 800 });
  await reopened.press("id:nav-plugins");
  await reopened.waitUntil(() => reopened.shows("id:plugin-row-FufuUnlockerIsland"));
  expect(reopened.shows("id:plugin-row-FufuWrappedPlugin")).toBe(true);
  expect(reopened.viewStyle("id:plugin-toggle-FufuWrappedPlugin")?.backgroundColor)
    .toBe(reopened.viewStyle("id:plugins-injection-switch")?.backgroundColor);
}, 60000);

windowsTest("edits and persists dynamic plugin configuration values", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-plugins");
  await openPluginInjection(app);
  await app.wait(300);
  await app.press("id:plugins-get");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"), { timeout: 15000 });
  await app.press("id:plugins-get-tab-local");
  await app.type("plugins-local-input", "tests/data/plugin-config-probe.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-2 >> text:已安装"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-ConfigProbe")).toBe(true);

  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-ConfigProbe"));
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-0"));
  expect(app.shows("id:plugin-settings-grid-ConfigProbe")).toBe(true);
  expect(app.shows("id:plugin-setting-description-ConfigProbe-0")).toBe(true);
  expect(app.shows("id:plugin-setting-switch-ConfigProbe-1")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-2")).toBe(true);
  expect(app.shows("id:plugin-setting-select-ConfigProbe-3")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-4")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-5")).toBe(true);
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("1.5");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("60");
  expect(app.value("plugin-setting-input-ConfigProbe-4")).toBe("F1");
  expect(app.value("plugin-setting-input-ConfigProbe-5")).toBe("默认文本");
  const boolOnColor = app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor;

  // Numeric inputs sanitize characters and persist valid values in place.
  await app.clear("plugin-setting-input-ConfigProbe-0");
  await app.type("plugin-setting-input-ConfigProbe-0", "2.5x");
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("2.5");
  await app.press("id:plugin-setting-switch-ConfigProbe-1");
  const boolOffColor = app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor;
  expect(boolOffColor).not.toBe(boolOnColor);
  await app.clear("plugin-setting-input-ConfigProbe-2");
  await app.type("plugin-setting-input-ConfigProbe-2", "120");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");

  // Enum options open from the trigger and persist the chosen label/value.
  const enumTrigger = app.layout("id:plugin-setting-select-ConfigProbe-3");
  expect(enumTrigger?.width).toBeLessThanOrEqual(220.5);
  expect(
    app.viewStyle("id:plugin-setting-select-ConfigProbe-3")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.subtleCellBg));
  await app.press("id:plugin-setting-select-ConfigProbe-3");
  expect(app.shows("id:plugin-setting-popup-ConfigProbe-3")).toBe(true);
  expect(
    app.viewStyle("id:plugin-setting-popup-ConfigProbe-3")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.dialogSurface));
  await app.press("id:plugin-setting-option-ConfigProbe-3-1");
  expect(app.shows("id:plugin-setting-popup-ConfigProbe-3")).toBe(false);
  expect(app.texts()).toContain("稳定");

  await app.clear("plugin-setting-input-ConfigProbe-4");
  await app.type("plugin-setting-input-ConfigProbe-4", "F2");
  await app.clear("plugin-setting-input-ConfigProbe-5");
  await app.type("plugin-setting-input-ConfigProbe-5", "自定义");

  // Selecting another item and returning reloads the persisted configuration from disk.
  await app.press("id:plugin-row-GenshinGoAgent");
  expect(app.shows("id:plugin-inspector-name")).toBe(true);
  expect(app.texts()).toContain("游戏内代理（圣遗物穿戴）");
  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-ConfigProbe"));
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-0"));
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("2.5");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");
  expect(app.value("plugin-setting-input-ConfigProbe-4")).toBe("F2");
  expect(app.value("plugin-setting-input-ConfigProbe-5")).toBe("自定义");
  expect(app.texts()).toContain("稳定");
  expect(app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor)
    .toBe(boolOffColor);

  // An invalid numeric draft is never written and reverts on reload.
  await app.clear("plugin-setting-input-ConfigProbe-2");
  await app.type("plugin-setting-input-ConfigProbe-2", "-");
  await app.press("id:plugin-row-GenshinGoAgent");
  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-2"));
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");
}, 60000);

windowsTest("clears only the chosen UID history through the confirmation dialog while preserving other UIDs and export files", async () => {
  const app = await open(".", { width: 1100, height: 1000 });
  await createUidSpace(app, "123450582");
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
  expect(app.texts()).toContain("删除 UID 123450581 的历史记录？");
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
  await waitReceipt(app, "已清除 UID 123450581 的本机历史记录");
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

function channelLuminance(hex: string): number {
  const value = hex.replace("#", "");
  const channels = [0, 2, 4].map((index) => {
    const channel = parseInt(value.slice(index, index + 2), 16) / 255;
    return channel <= 0.03928
      ? channel / 12.92
      : Math.pow((channel + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function contrastRatio(foreground: string, background: string): number {
  const a = channelLuminance(foreground);
  const b = channelLuminance(background);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

test("shared focus ring is a 2px outline with a 1px offset in both themes", () => {
  const ring = focusRing();
  expect(ring.outlineWidth).toBe(2);
  expect(ring.outlineOffset).toBe(1);
  expect(ring.outlineStyle).toBe("solid");
  expect([LIGHT.focusRing, DARK.focusRing]).toContain(ring.outlineColor);
});

test("shared notice banner maps bridge tones onto the four alert tones", () => {
  expect(noticeTone("accent")).toBe("accent");
  expect(noticeTone("warning")).toBe("warning");
  expect(noticeTone("danger")).toBe("danger");
  expect(noticeTone("neutral")).toBe("neutral");
  expect(noticeTone("unknown")).toBe("neutral");
});

test("light palette separates surface, paper, card and border planes without weakening text contrast", () => {
  expect(contrastRatio(LIGHT.card, LIGHT.paper)).toBeGreaterThanOrEqual(1.08);
  expect(contrastRatio(LIGHT.paper, LIGHT.surface)).toBeGreaterThanOrEqual(1.06);
  expect(contrastRatio(LIGHT.card, LIGHT.surface)).toBeGreaterThanOrEqual(1.15);
  expect(contrastRatio(LIGHT.border, LIGHT.card)).toBeGreaterThanOrEqual(1.4);
  expect(contrastRatio(LIGHT.border, LIGHT.paper)).toBeGreaterThanOrEqual(1.3);
  expect(contrastRatio(LIGHT.control, LIGHT.card)).toBeGreaterThanOrEqual(1.2);
  expect(contrastRatio(LIGHT.subtleBadgeBg, LIGHT.card)).toBeGreaterThanOrEqual(1.2);
  expect(contrastRatio(LIGHT.ink, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.bodyInk, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.mutedInk, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.mutedInk, LIGHT.control)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.accent, LIGHT.progressTrack)).toBeGreaterThanOrEqual(3.0);
  expect(contrastRatio(LIGHT.switchOffTrack, LIGHT.paper)).toBeGreaterThanOrEqual(3.0);
  // Dark theme stays unchanged and keeps its established hairlines and planes.
  expect(contrastRatio(DARK.border, DARK.card)).toBeGreaterThanOrEqual(1.5);
  expect(contrastRatio(DARK.card, DARK.surface)).toBeGreaterThanOrEqual(1.03);
  expect(contrastRatio(DARK.mutedInk, DARK.control)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(DARK.subtleBadgeBg, DARK.card)).toBeGreaterThanOrEqual(1.2);
});

windowsTest("wish meter tiers and up/off-banner tags keep dual-theme WCAG text contrast", () => {
  for (const palette of [LIGHT, DARK]) {
    for (const fill of [
      palette.meterGoodFill,
      palette.meterMidFill,
      palette.meterHighFill,
    ]) {
      expect(contrastRatio(palette.ink, fill)).toBeGreaterThanOrEqual(4.5);
    }
    expect(contrastRatio(palette.ink, palette.progressTrack)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(palette.upBadgeInk, palette.upBadgeBg)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(palette.lossBadgeInk, palette.lossBadgeBg)).toBeGreaterThanOrEqual(4.5);
  }





});

test("icon rarity tokens cover 1-5 stars with dual-theme contrast and neutral fallback", () => {
  const rarities: readonly RarityLevel[] = [1, 2, 3, 4, 5];
  for (const palette of [LIGHT, DARK]) {
    const backgrounds = new Set<string>();
    for (const rarity of rarities) {
      const colors = rarityIconColors(palette, rarity);
      expect(contrastRatio(colors.foreground, colors.background)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(colors.border, colors.background)).toBeGreaterThanOrEqual(1.3);
      expect(colors.background.toLowerCase()).not.toBe(palette.card.toLowerCase());
      expect(backgrounds.has(colors.background)).toBe(false);
      backgrounds.add(colors.background);
    }
    const neutral = rarityIconColors(palette, null);
    expect(neutral.background).toBe(palette.control);
    expect(neutral.border).toBe(palette.border);
    expect(neutral.foreground).toBe(palette.mutedInk);
    expect(rarityIconColors(palette, 0).background).toBe(palette.control);
    expect(rarityIconColors(palette, 6).background).toBe(palette.control);
  }
  for (const rarity of rarities) {
    const light = rarityIconColors(LIGHT, rarity);
    const dark = rarityIconColors(DARK, rarity);
    expect(light.background).not.toBe(dark.background);
    expect(light.foreground).not.toBe(dark.foreground);
    expect(channelLuminance(light.background)).toBeGreaterThan(0.6);
    expect(channelLuminance(dark.background)).toBeLessThan(0.15);
  }
  expect(normalizeRarity(1)).toBe(1);
  expect(normalizeRarity(5)).toBe(5);
  expect(normalizeRarity(0)).toBeNull();
  expect(normalizeRarity(6)).toBeNull();
  expect(normalizeRarity(null)).toBeNull();
  expect(normalizeRarity(undefined)).toBeNull();
});

type BadgeExpectation = {
  background: string | null;
  border: string | null;
  foreground: string;
};

function badgeExpectations(palette: Palette): Record<string, BadgeExpectation> {
  return {
    neutral: { background: palette.subtleBadgeBg, border: null, foreground: palette.bodyInk },
    accent: { background: palette.navActiveBg, border: palette.border, foreground: palette.navActiveInk },
    positive: { background: palette.card, border: palette.border, foreground: palette.ink },
    pending: { background: null, border: palette.border, foreground: palette.mutedInk },
    negative: { background: palette.negativeBadgeBg, border: palette.border, foreground: palette.negativeBadgeInk },
    info: { background: palette.infoBadgeBg, border: palette.infoBorder, foreground: palette.infoBadgeInk },
    warning: { background: palette.warningBg, border: palette.warningBorder, foreground: palette.warningInk },
    highlight: { background: palette.highlightBadgeBg, border: palette.border, foreground: palette.highlightBadgeInk },
    danger: { background: palette.dangerBg, border: palette.dangerBorder, foreground: palette.dangerInk },
    limited: { background: palette.upBadgeBg, border: palette.upBadgeBorder, foreground: palette.upBadgeInk },
    offBanner: { background: palette.lossBadgeBg, border: palette.lossBadgeBorder, foreground: palette.lossBadgeInk },
  };
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return (
    normalized === "transparent" ||
    normalized === "00000000" ||
    normalized === "0"
  );
}

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function expectProbePillStyles(
  app: TestApp,
  palette: Palette,
  scheme: "light" | "dark",
) {
  const expectations = badgeExpectations(palette);
  for (const [tone, expected] of Object.entries(expectations)) {
    const viewStyle = app.viewStyle(`id:badge-pill-${tone}`);
    const textStyle = app.spanStyle(`id:badge-pill-${tone} >> text:${tone}`);
    const layout = app.layout(`id:badge-pill-${tone}`);
    if (!layout) {
      throw new Error(`badge layout missing: ${tone}`);
    }
    expect(Math.abs(layout.height - 24)).toBeLessThanOrEqual(0.5);
    if (expected.background === null) {
      expect(isTransparentColor(viewStyle?.backgroundColor)).toBe(true);
    } else {
      expect(viewStyle?.backgroundColor?.toLowerCase()).toBe(
        resolvedColor(expected.background),
      );
      const lum = channelLuminance(expected.background);
      expect(lum).toBeGreaterThan(scheme === "light" ? 0.6 : 0);
      expect(lum).toBeLessThan(scheme === "light" ? 1 : 0.15);
    }
    if (expected.border !== null) {
      expect(viewStyle?.borderColors?.map((color) => color.toLowerCase())).toEqual([
        resolvedColor(expected.border),
        resolvedColor(expected.border),
        resolvedColor(expected.border),
        resolvedColor(expected.border),
      ]);
    }
    expect(textStyle?.color?.toLowerCase()).toBe(resolvedColor(expected.foreground));
    if (expected.background !== null) {
      expect(contrastRatio(expected.foreground, expected.background)).toBeGreaterThanOrEqual(4.5);
    }
  }
  const rarityFive = app.viewStyle("id:badge-rarity-5");
  const rarityFour = app.viewStyle("id:badge-rarity-4");
  const rarityThree = app.viewStyle("id:badge-rarity-3");
  expect(rarityFive?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityFiveBg));
  expect(rarityFive?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-5 >> text:5 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityFiveInk),
  );
  expect(rarityFour?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityFourBg));
  expect(rarityFour?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-4 >> text:4 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityFourInk),
  );
  expect(rarityThree?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityOtherBg));
  expect(rarityThree?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-3 >> text:3 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityOtherInk),
  );
  for (const rarity of [1, 2, 3, 4, 5] as const) {
    const expected = rarityIconColors(palette, rarity);
    const icon = app.viewStyle(`id:rarity-icon-${rarity}`);
    expect(icon?.backgroundColor?.toLowerCase()).toBe(resolvedColor(expected.background));
    expect(icon?.borderColors?.map((color) => color.toLowerCase())).toEqual([
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
    ]);
    const placeholder = app.viewStyle(`id:rarity-icon-${rarity}-placeholder`);
    expect(placeholder?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(expected.background),
    );
    expect(placeholder?.borderColors?.map((color) => color.toLowerCase())).toEqual([
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
    ]);
  }
  const alertWarning = app.viewStyle("id:badge-alert-warning");
  const alertNeutral = app.viewStyle("id:badge-alert-neutral");
  expect(alertWarning?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.warningBg));
  expect(alertWarning?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
  ]);
  expect(alertNeutral?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.infoBadgeBg));
  expect(alertNeutral?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
  ]);
  expect(app.shows("id:loading-note >> text:正在读取…")).toBe(true);
  expect(app.spanStyle("id:loading-note >> text:正在读取…")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.mutedInk),
  );
}

windowsTest("PillBadge tone tokens resolve softly in light start and follow runtime theme switches", async () => {
  const app = await open("tests/.fixture/BadgeThemeProbe.tsx", {
    width: 760,
    height: 600,
    colorScheme: "light",
  });
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
  await app.setColorScheme("dark");
  await app.wait(60);
  expectProbePillStyles(app, DARK, "dark");
  await app.setColorScheme("light");
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
});

windowsTest("PillBadge tone tokens resolve correctly from a dark start and switch back to light", async () => {
  const app = await open("tests/.fixture/BadgeThemeProbe.tsx", {
    width: 760,
    height: 600,
    colorScheme: "dark",
  });
  await app.wait(60);
  expectProbePillStyles(app, DARK, "dark");
  await app.setColorScheme("light");
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
});




