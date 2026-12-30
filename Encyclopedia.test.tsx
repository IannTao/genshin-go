// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT } from "./ui/design/tokens";
import { resolvedColor } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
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
