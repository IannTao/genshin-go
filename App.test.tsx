// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
import { expect, open, test } from "nsh/test";
import { platform } from "process";

const windowsTest = platform === "windows" ? test : test.skip;

windowsTest("navigates the ten workbench pages from the sidebar", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  const pages = ["首页", "游戏管理", "米游社", "角色资料", "祈愿分析", "背包仓库", "成就管理", "游戏资料库", "插件管理", "系统设置"];
  expect(app.texts().filter(text => pages.includes(text))).toEqual([...pages, "首页"]);
  for (const page of pages) {
    await app.press(`id:launcher-sidebar >> text:${page}`);
    expect(app.shows(`id:launcher-page-title >> text:${page}`)).toBe(true);
    for (const item of pages) {
      expect(app.spanStyle(`id:launcher-sidebar >> text:${item}`).fontWeight)
        .toBe(item === page ? 700 : 400);
    }
  }

  // Before any UID exists, the wishes page guides to the profile page without old tabs.
  await app.press("id:nav-wishes");
  expect(app.texts()).toContain("尚未选择游戏 UID");
  expect(app.texts()).toContain("前往角色资料");
  expect(app.shows("id:wish-tabs")).toBe(false);
});

windowsTest("browses all encyclopedia categories and searches Chinese keywords without a UID", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-encyclopedia");
  expect(app.shows("id:launcher-page-title >> text:游戏资料库")).toBe(true);
  expect(app.texts()).not.toContain("尚未选择游戏 UID");
  expect(app.shows("id:encyclopedia-tab-characters")).toBe(true);

  const tabs = [
    ["characters", "characters-aether"],
    ["weapons", "weapons-absolution"],
    ["artifacts", "artifacts-adaycarvedfromrisingwinds"],
    ["materials", "materials-aberrantcoreofthedeepshadow"],
    ["domains", "domains-domainofblessingautumnhunti"],
    ["enemies", "enemies-abyssheraldfrostfall"],
    ["foods", "foods-aarumixedrice"],
    ["crafts", "crafts-aberrantcoreofthedeepshadow"],
    ["achievements", "achievements-25gansas"],
  ] as const;
  for (const [tab, card] of tabs) {
    await app.press(`id:encyclopedia-tab-${tab}`);
    expect(app.shows(`id:encyclopedia-card-${card}`)).toBe(true);
  }

  await app.press("id:encyclopedia-tab-characters");
  await app.press("id:encyclopedia-filter-element >> text:火");
  await app.press("id:encyclopedia-filter-weapon >> text:长柄武器");
  await app.press("id:encyclopedia-filter-rarity >> text:5 星");
  expect(app.shows("id:encyclopedia-card-characters-hutao")).toBe(true);
  expect(app.shows("id:encyclopedia-card-characters-aether")).toBe(false);

  await app.press("id:encyclopedia-filter-element >> text:无");
  expect(app.shows("id:encyclopedia-empty")).toBe(true);
  expect(app.texts()).toContain("没有符合当前筛选条件的角色");
  await app.press("id:encyclopedia-clear-filters");
  expect(app.shows("id:encyclopedia-card-characters-aether")).toBe(true);

  await app.type("encyclopedia-search", "秘境");
  expect(app.shows("id:encyclopedia-search-results")).toBe(true);
  expect(app.texts().some(text => text.startsWith("跨类别命中"))).toBe(true);
  expect(app.shows("id:encyclopedia-search-group-materials")).toBe(true);
  expect(app.shows("id:encyclopedia-search-group-domains")).toBe(true);
  for (const technical of ["GOOD", "goodKey", "内部 ID", "已缓存图片", "按需懒加载", "离线占位"]) {
    expect(app.texts()).not.toContain(technical);
  }

  for (const technical of ["HuTao", "10000046"]) {
    await app.clear("encyclopedia-search");
    await app.type("encyclopedia-search", technical);
    expect(app.shows("id:encyclopedia-search-summary")).toBe(false);
    expect(app.texts()).toContain(`没有找到与「${technical}」相关的资料`);
  }

  await app.press("id:encyclopedia-search-clear");
  expect(app.shows("id:encyclopedia-list")).toBe(true);
  expect(app.shows("id:encyclopedia-search-results")).toBe(false);
});

windowsTest("opens encyclopedia details with live calculations and a nested return stack", async () => {
  const app = await open(".", { width: 1040, height: 900, platform: "windows" });
  await app.press("id:nav-encyclopedia");
  await app.press("id:encyclopedia-filter-element >> text:火");
  await app.press("id:encyclopedia-filter-weapon >> text:长柄武器");
  await app.press("id:encyclopedia-filter-rarity >> text:5 星");
  await app.press("id:encyclopedia-card-characters-hutao");

  expect(app.shows("id:encyclopedia-detail-characters-hutao")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-trail")).toBe(true);
  expect(app.texts().join("\n")).toContain("角色 胡桃");
  expect(app.texts()).toContain("1210.7");
  await app.press("id:encyclopedia-level-90");
  await app.press("id:encyclopedia-phase-6");
  expect(app.texts()).toContain("15552.3");
  expect(app.texts()).toContain("106.4");
  expect(app.texts()).toContain("876.2");
  expect(app.texts()).toContain("暴击伤害 38.4%");
  expect(app.shows("id:encyclopedia-detail-talents")).toBe(true);
  expect(app.texts().join("\n")).toContain("往生秘传枪法");
  expect(app.texts().join("\n")).toContain("安神秘法");
  expect(app.texts().join("\n")).toContain("幽蝶能留一缕芳");

  await app.press("id:encyclopedia-material-link-lvl3-guidetodiligence");
  expect(app.shows("id:encyclopedia-detail-materials-guidetodiligence")).toBe(true);
  const materialTexts = app.texts().join("\n");
  expect(materialTexts).toContain("角色天赋素材");
  expect(materialTexts).toContain("周二");
  expect(materialTexts).toContain("周五");
  expect(materialTexts).toContain("周日");
  expect(materialTexts).toContain("精通秘境：深炎之底");
  expect(app.shows("id:encyclopedia-link-characters-hutao")).toBe(true);

  await app.press("id:encyclopedia-link-domains-domainofmasteryheartoftheflamesii");
  expect(app.shows("id:encyclopedia-detail-domains-domainofmasteryheartoftheflamesii")).toBe(true);
  expect(app.texts().join("\n")).toContain("开放日");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-detail-materials-guidetodiligence")).toBe(true);
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-detail-characters-hutao")).toBe(true);
  expect(app.texts()).toContain("15552.3");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-card-characters-hutao")).toBe(true);

  await app.press("id:encyclopedia-tab-weapons");
  await app.type("encyclopedia-search", "护摩");
  await app.press("id:encyclopedia-result-weapons-staffofhoma");
  expect(app.shows("id:encyclopedia-detail-weapons-staffofhoma")).toBe(true);
  expect(app.texts()).toContain("45.9");
  await app.press("id:encyclopedia-level-90");
  await app.press("id:encyclopedia-phase-6");
  expect(app.texts()).toContain("608.1");
  expect(app.texts().join("\n")).toContain("66.2%");
  await app.press("id:encyclopedia-refinement-5");
  expect(app.texts().join("\n")).toContain("生命值提升40%");

  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:encyclopedia-search-results")).toBe(true);
  expect(app.shows("id:encyclopedia-result-weapons-staffofhoma")).toBe(true);

  const details = [
    ["artifacts", "artifacts-adaycarvedfromrisingwinds", "套装效果"],
    ["domains", "domains-domainofblessingautumnhunti", "开放与推荐"],
    ["enemies", "enemies-abyssheraldfrostfall", "元素抗性"],
    ["foods", "foods-aarumixedrice", "品质与配方"],
    ["crafts", "crafts-aberrantcoreofthedeepshadow", "合成配方"],
    ["achievements", "achievements-25gansas", "成就信息"],
  ] as const;
  for (const [tab, card, section] of details) {
    await app.press(`id:encyclopedia-tab-${tab}`);
    await app.press(`id:encyclopedia-card-${card}`);
    expect(app.shows(`id:encyclopedia-detail-${card}`)).toBe(true);
    expect(app.texts().join("\n")).toContain(section);
    await app.press("id:encyclopedia-detail-back");
    expect(app.shows(`id:encyclopedia-card-${card}`)).toBe(true);
  }
});

windowsTest("syncs light/dark theme and sidebar state between the topbar and Settings Appearance", async () => {
  const app = await open(".", { width: 1040, height: 720, platform: "windows", colorScheme: "light" });
  expect(app.shows("id:launcher-topbar >> id:launcher-sidebar-toggle")).toBe(true);
  expect(app.shows("id:launcher-topbar >> text:Genshin Go")).toBe(true);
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
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(700);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(400);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(700);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);

  await app.press("id:theme-option-light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(700);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(400);
  expect(app.spanStyle("id:launcher-page-title >> text:系统设置").color).toBe(lightTitleColor);

  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(700);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(400);

  await app.press("id:sidebar-option-expanded");
  expect(app.shows("id:launcher-topbar >> label:收起侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(700);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);
});

windowsTest("rebuilds Settings with underline Appearance, Library and About tabs and no backup entry", async () => {
  const app = await open(".", { width: 1040, height: 900, platform: "windows", colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.texts()).not.toContain("备份与恢复");
  expect(app.shows("id:settings-tab-backup")).toBe(false);
  expect(app.shows("id:settings-tab-appearance")).toBe(true);
  expect(app.shows("id:settings-tab-library")).toBe(true);
  expect(app.shows("id:settings-tab-about")).toBe(true);
  expect(app.shows("id:settings-appearance")).toBe(true);

  const appearanceIndicator = app.viewStyle("id:settings-tab-indicator-appearance")?.backgroundColor;
  const libraryIndicator = app.viewStyle("id:settings-tab-indicator-library")?.backgroundColor;
  expect(appearanceIndicator).toBeTruthy();
  expect(appearanceIndicator).not.toBe(libraryIndicator);

  await app.press("id:settings-tab-library");
  expect(app.viewStyle("id:settings-tab-indicator-library")?.backgroundColor).toBeTruthy();
  expect(app.texts()).toContain("当前资料版本");
  expect(app.texts().some(t => t.startsWith("已用 "))).toBe(true);
  expect(app.texts()).toContain("缓存空间上限");
  expect(app.texts()).toContain("已用 0.0 MB / 256 MB");
  await app.press("id:image-cache-limit-512");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");
  expect(app.viewStyle("id:image-cache-limit-512")?.backgroundColor)
    .not.toBe(app.viewStyle("id:image-cache-limit-128")?.backgroundColor);
  await app.press("id:image-cache-clear");
  await app.waitFor("已清理图片缓存");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");

  await app.press("id:settings-tab-about");
  expect(app.texts()).toContain("Genshin Go");
  expect(app.texts()).toContain("theBowja/genshin-db");
  expect(app.texts()).toContain("auto-artifactarium");
  expect(app.texts().filter(t => t === "MIT License")).toHaveLength(2);
  expect(app.texts().some(t => t.startsWith("版本 "))).toBe(true);
  expect(app.texts()).toContain("本地优先的原神记录与养成工作台：祈愿、成就、背包与养成数据保存在本机，无需登录即可使用。");

  for (const colorScheme of ["light", "dark"] as const) {
    await app.setColorScheme(colorScheme);
    for (const collapsed of [false, true]) {
      const expanded = app.shows("id:launcher-topbar >> label:收起侧栏");
      if (expanded !== !collapsed) {
        await app.press("id:launcher-sidebar-toggle");
      }
      await app.press("id:settings-tab-appearance");
      expect(app.shows("id:settings-tab-appearance")).toBe(true);
      expect(app.shows("id:settings-tab-library")).toBe(true);
      expect(app.shows("id:settings-tab-about")).toBe(true);
      expect(app.texts()).not.toContain("备份与恢复");
      expect(app.viewStyle("id:settings-tab-indicator-appearance")?.backgroundColor).toBeTruthy();
    }
  }

  const reopened = await open(".", { width: 1040, height: 900, platform: "windows" });
  await reopened.press("id:nav-settings");
  await reopened.press("id:settings-tab-library");
  expect(reopened.texts()).toContain("已用 0.0 MB / 512 MB");
  expect(reopened.viewStyle("id:image-cache-limit-512")?.backgroundColor)
    .not.toBe(reopened.viewStyle("id:image-cache-limit-128")?.backgroundColor);
});

windowsTest("checks encyclopedia updates through the local fixture and keeps offline data on failure", async () => {
  const app = await open(".", { width: 1040, height: 900, platform: "windows" });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-library");
  expect(app.texts()).toContain("内置资料包");
  expect(app.texts()).toContain("7.2");
  await app.press("id:encyclopedia-refresh");
  await app.waitFor("资料包已更新到版本 7.3");
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain("7.3");
  expect(app.texts()).not.toContain("7.2");
  expect(app.texts()).not.toContain("尚未检查");
  expect(app.shows("id:encyclopedia-warning")).toBe(false);

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("无法更新游戏资料包")));
  expect(app.texts().join("\n")).toContain("游戏资料包缺少位于末尾的校验和");
  expect(app.texts().join("\n")).toContain("已继续使用");
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain("7.3");

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("下载游戏资料包超时")));
  expect(app.texts().join("\n")).toContain("已继续使用");
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain("7.3");
});

windowsTest("preserves collapsed sidebar tooltips, active highlight, bottom Settings, and theme across pages", async () => {
  const app = await open(".", { width: 1040, height: 720, platform: "windows", colorScheme: "light", clock: {} });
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

  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(700);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(700);
});

windowsTest("keeps the active profile tab and refreshes data when switching between 9- and 10-digit UIDs", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("米游社");
  expect(app.texts()).toContain("尚未保存米哈游账号");

  await app.press("角色资料");
  expect(app.texts()).toContain("尚未选择游戏 UID，暂无已拥有角色记录");
  expect(app.texts().some(t => t.startsWith("下一步：") && t.includes("已拥有角色"))).toBe(true);
  await app.press("id:profile-tab-growth");
  expect(app.texts()).toContain("尚未选择游戏 UID，暂无角色养成计划");
  expect(app.texts().some(t => t.startsWith("下一步：") && t.includes("角色养成计划"))).toBe(true);
  await app.press("id:profile-tab-roster");

  await app.type("game-uid", "12345678");
  await app.press("创建 UID 数据空间");
  expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
  await app.clear("game-uid");

  await app.type("game-uid", "123450531");
  await app.press("创建 UID 数据空间");
  await app.type("game-uid", "1234505320");
  await app.press("创建 UID 数据空间");

  expect(app.texts()).toContain("当前游戏 UID：1234505320");
  expect(app.spanStyle("id:profile-tab-roster >> text:已拥有角色").fontWeight).toBe(700);
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(400);
  expect(app.texts()).toContain("UID 1234505320 的已拥有角色");
  expect(app.texts().some(t => t.startsWith("UID 1234505320 暂无已拥有角色记录。下一步："))).toBe(true);
  expect(app.texts()).toContain("前往游戏管理");
  expect(app.texts()).not.toContain("暂无角色养成计划");

  await app.press("切换至 UID：123450531");
  expect(app.texts()).toContain("当前游戏 UID：123450531");
  expect(app.spanStyle("id:profile-tab-roster >> text:已拥有角色").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 123450531 的已拥有角色");
  expect(app.texts().some(t => t.startsWith("UID 123450531 暂无已拥有角色记录。下一步："))).toBe(true);
  expect(app.texts()).not.toContain("UID 1234505320 的已拥有角色");

  await app.press("切换至 UID：1234505320");
  expect(app.texts()).toContain("当前游戏 UID：1234505320");
  expect(app.spanStyle("id:profile-tab-roster >> text:已拥有角色").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 1234505320 的已拥有角色");

  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-growth.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450531");
  await app.press("备份并确认完整导入");

  await app.press("角色资料");
  await app.press("养成计划");
  expect(app.texts()).toContain("当前游戏 UID：1234505320");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(700);
  expect(app.texts()).not.toContain("已拥有角色尚未同步");
  expect(app.texts()).toContain("UID 1234505320 的角色养成计划");
  expect(app.texts()).toContain("暂无角色养成计划");
  expect(app.texts().some(t => t.startsWith("UID 1234505320 暂无角色养成计划。下一步："))).toBe(true);

  await app.press("切换至 UID：123450531");
  expect(app.texts()).toContain("当前游戏 UID：123450531");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 123450531 的角色养成计划");

  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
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
  await app.waitFor("抓包库存采集时间：2026-10-11T08:00:00+08:00");
  expect(app.texts()).toContain("小灯草 · 需求 10 · 抓包库存 9 · 缺口 1");
  expect(app.texts()).not.toContain("使用手填库存");
  expect(app.texts()).not.toContain("使用导入库存");
  expect(app.shows("id:growth-stock-100055")).toBe(false);
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");

  await app.press("武器养成计划");
  await app.type("weapon-growth-search", "13301");
  await app.press("规划白缨枪");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "21");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "1");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  await app.press("切换至 UID：1234505320");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(700);
  expect(app.spanStyle("id:growth-tab-weapon >> text:武器养成计划").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 1234505320 的武器养成计划");
  expect(app.texts().some(t => t.startsWith("UID 1234505320 暂无武器养成计划。下一步："))).toBe(true);
  expect(app.texts()).not.toContain("查看白缨枪的计划（等级 1 → 21）");

  await app.press("切换至 UID：123450531");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(700);
  expect(app.spanStyle("id:growth-tab-weapon >> text:武器养成计划").fontWeight).toBe(700);
  expect(app.texts()).toContain("查看白缨枪的计划（等级 1 → 21）");
  await app.press("角色养成计划");
  expect(app.texts()).toContain("查看安柏的计划（等级 40 → 41）");

  await app.press("切换至 UID：1234505320");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("角色资料");
  expect(reopened.texts()).toContain("当前游戏 UID：1234505320");
  expect(reopened.texts()).toContain("切换至 UID：123450531");
  await reopened.press("养成计划");
  await reopened.press("切换至 UID：123450531");
  await reopened.press("查看安柏的计划（等级 40 → 41）");
  expect(reopened.texts()).toContain("小灯草 · 需求 10 · 抓包库存 9 · 缺口 1");
  await reopened.press("武器养成计划");
  expect(reopened.texts()).toContain("查看白缨枪的计划（等级 1 → 21）");
}, 60000);

windowsTest("uses the selected UID's imported stock for character growth", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450231");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-growth.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450231");
  await app.press("备份并确认完整导入");
  await app.press("角色资料");
  await app.press("养成计划");
  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "21");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  await app.waitFor("抓包库存采集时间：2026-10-11T08:00:00+08:00");
  expect(app.texts()).toContain("小灯草 · 需求 3 · 抓包库存 9 · 缺口 0");
  expect(app.texts()).toContain("牢固的箭簇 · 需求 3 · 抓包库存 0 · 缺口 3");
  expect(app.texts()).toContain("经验书折算 · 需求 136000 · 缺口 0");
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");
  await app.press("关闭计划编辑");
  await app.press("查看安柏的计划（等级 1 → 21）");
  await app.waitFor("小灯草 · 需求 3 · 抓包库存 9 · 缺口 0");
  expect(app.texts()).not.toContain("使用手填库存");

  await app.type("game-uid", "123450232");
  await app.press("创建 UID 数据空间");
  await app.press("规划安柏");
  await app.waitFor("当前 UID 暂无可用的抓包材料快照");
  expect(app.texts()).not.toContain("使用导入库存");
  expect(app.texts()).not.toContain("使用手填库存");
  expect(app.texts()).not.toContain("抓包库存采集时间：2026-10-11T08:00:00+08:00");
}, 60000);

windowsTest("uses the latest complete imported stock for weapon growth", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450233");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("武器养成计划");
  await app.type("weapon-growth-search", "13301");
  await app.press("规划白缨枪");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "21");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "1");

  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-newer.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450233");
  await app.press("备份并确认完整导入");
  await app.press("角色资料");
  await app.waitFor("抓包库存采集时间：2026-10-10T07:50:00+08:00");
  expect(app.texts()).toContain("孤云寒林的光砂 · 需求 2 · 抓包库存 0 · 缺口 2");

  await app.press("背包仓库");
  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-growth.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450233");
  await app.press("备份并确认完整导入");
  await app.press("角色资料");
  await app.waitFor("抓包库存采集时间：2026-10-11T08:00:00+08:00");
  expect(app.texts()).toContain("孤云寒林的光砂 · 需求 2 · 抓包库存 1 · 缺口 1");
  expect(app.texts()).toContain("摩拉 · 需求 11080 · 抓包库存 30000 · 缺口 0");
  expect(app.texts()).toContain("强化矿折算 · 需求 60800 · 缺口 0");

  await app.press("背包仓库");
  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/genshinData_GOOD_2026_10_09_08_00.json");
  await app.press("读取 GOOD 文件");
  await app.type("inventory-captured-at", "+08:00");
  await app.press("预览背包导入至 UID 123450233");
  await app.waitFor("这份快照较旧，导入后可在历史中主动选择。");
  await app.press("备份并确认完整导入");
  await app.press("角色资料");
  expect(app.texts()).toContain("抓包库存采集时间：2026-10-11T08:00:00+08:00");
  expect(app.texts()).toContain("孤云寒林的光砂 · 需求 2 · 抓包库存 1 · 缺口 1");
}, 60000);

windowsTest("saves weapon growth without manual stock controls", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450224");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("武器养成计划");
  await app.type("weapon-growth-search", "13301");
  await app.press("规划白缨枪");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "21");
  await app.waitFor("目标状态：此突破阶段的等级须为 1 至 20");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "1");
  expect(app.texts()).toContain("武器经验 · 需求 60400");
  expect(app.texts()).toContain("强化矿折算 · 需求 60800 · 缺口 60800");
  expect(app.texts()).toContain("摩拉 · 需求 11080 · 抓包库存 0 · 缺口 11080");
  expect(app.texts()).toContain("孤云寒林的光砂 · 需求 2 · 抓包库存 0 · 缺口 2");
  expect(app.shows("id:weapon-growth-stock-114013")).toBe(false);
  expect(app.texts()).not.toContain("使用手填库存");
  expect(app.texts()).not.toContain("使用导入库存");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  expect(app.texts()).toContain("摩拉 · 需求 200 · 抓包库存 0 · 缺口 200");

  await app.type("game-uid", "123450225");
  await app.press("创建 UID 数据空间");
  await app.press("武器养成计划");
  await app.waitFor("暂无武器养成计划");
  await app.press("规划白缨枪");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "2");
  expect(app.texts()).toContain("强化矿折算 · 需求 400 · 缺口 400");
  await app.press("保存养成计划");
  await app.waitFor("已保存白缨枪的养成计划");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("角色资料");
  await reopened.press("养成计划");
  await reopened.press("武器养成计划");
  await reopened.press("查看白缨枪的计划（等级 1 → 2）");
  expect(reopened.texts()).toContain("强化矿折算 · 需求 400 · 缺口 400");
  await reopened.press("切换至 UID：123450224");
  await reopened.press("查看白缨枪的计划（等级 1 → 21）");
  expect(reopened.texts()).toContain("强化矿折算 · 需求 60800 · 缺口 60800");
  expect(reopened.texts()).toContain("孤云寒林的光砂 · 需求 2 · 抓包库存 0 · 缺口 2");
  await reopened.clear("weapon-growth-current-level");
  await reopened.type("weapon-growth-current-level", "20");
  await reopened.press("保存养成计划");
  await reopened.waitFor("查看白缨枪的计划（等级 20 → 21）");
  expect(reopened.texts()).toContain("摩拉 · 需求 5720 · 抓包库存 0 · 缺口 5720");

  await reopened.press("资料管理");
  reopened.onDialog(() => "确认删除 UID：123450224");
  await reopened.press("删除历史记录");
  await reopened.waitFor("暂无武器养成计划");
  await reopened.clear("weapon-growth-search");
  await reopened.type("weapon-growth-search", "13301");
  await reopened.press("规划白缨枪");
  await reopened.clear("weapon-growth-target-level");
  await reopened.type("weapon-growth-target-level", "2");
  expect(reopened.texts()).toContain("摩拉 · 需求 40 · 抓包库存 0 · 缺口 40");
  await reopened.press("切换至 UID：123450225");
  await reopened.press("查看白缨枪的计划（等级 1 → 2）");
}, 60000);

windowsTest("applies the four ascension phases of a one-star weapon", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450226");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("武器养成计划");
  await app.type("weapon-growth-search", "无锋剑");
  await app.press("规划无锋剑");
  await app.clear("weapon-growth-current-level");
  await app.type("weapon-growth-current-level", "60");
  await app.clear("weapon-growth-current-phase");
  await app.type("weapon-growth-current-phase", "3");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "60");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "4");
  expect(app.texts()).toContain("高塔孤王的断片 · 需求 1 · 抓包库存 0 · 缺口 1");
  expect(app.texts()).toContain("摩拉 · 需求 10000 · 抓包库存 0 · 缺口 10000");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "71");
  await app.waitFor("目标状态：此突破阶段的等级须为 60 至 70");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "5");
  await app.waitFor("目标状态：突破阶段须为 0 至 4");
}, 60000);

windowsTest("plans the Exaiphanes Blade's quest levels without enhancement materials", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450227");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("武器养成计划");
  await app.type("weapon-growth-search", "星锋剑");
  await app.press("规划星锋剑");
  await app.clear("weapon-growth-target-phase");
  await app.type("weapon-growth-target-phase", "2");
  await app.waitFor("目标状态：此阶段的等级须为 40");
  await app.clear("weapon-growth-target-level");
  await app.type("weapon-growth-target-level", "40");
  await app.waitFor("无需养成材料");
  await app.press("保存养成计划");
  await app.waitFor("查看星锋剑的计划（等级 1 → 40）");
}, 60000);

windowsTest("counts experience-book rounding at ascension caps", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450223");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "22");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  expect(app.texts()).toContain("角色经验 · 需求 151850");
  expect(app.texts()).toContain("经验书折算 · 需求 153000 · 缺口 153000");
  expect(app.texts()).toContain("摩拉 · 需求 50600 · 抓包库存 0 · 缺口 50600");

  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "0");
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");
}, 60000);

windowsTest("saves a character plan and reads captured stock for the selected UID", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450221");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-current-level");
  await app.type("growth-current-level", "20");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "20");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  expect(app.texts()).toContain("小灯草 · 需求 3 · 抓包库存 0 · 缺口 3");
  expect(app.texts()).not.toContain("使用手填库存");
  await app.press("保存养成计划");
  await app.waitFor("已保存安柏的养成计划");

  await app.type("game-uid", "123450222");
  await app.press("创建 UID 数据空间");
  await app.waitFor("暂无角色养成计划");
  await app.press("规划安柏");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "2");
  await app.waitFor("经验书折算 · 需求 1000 · 缺口 1000");
  await app.press("保存养成计划");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("角色资料");
  await reopened.press("养成计划");
  await reopened.press("角色养成计划");
  await reopened.press("查看安柏的计划（等级 1 → 2）");
  expect(reopened.texts()).toContain("经验书折算 · 需求 1000 · 缺口 1000");
  await reopened.press("切换至 UID：123450221");
  await reopened.press("查看安柏的计划（等级 20 → 20）");
  expect(reopened.texts()).toContain("小灯草 · 需求 3 · 抓包库存 0 · 缺口 3");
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
  expect(reopened.texts()).toContain("小灯草 · 需求 10 · 抓包库存 0 · 缺口 10");
  expect(reopened.texts()).toContain("牢固的箭簇 · 需求 21 · 抓包库存 0 · 缺口 21");
  expect(reopened.texts()).toContain("「自由」的教导 · 需求 3 · 抓包库存 0 · 缺口 3");
  expect(reopened.texts()).toContain("摩拉 · 需求 61900 · 抓包库存 0 · 缺口 61900");
  await reopened.press("保存养成计划");
  await reopened.waitFor("查看安柏的计划（等级 40 → 41）");

  await reopened.press("资料管理");
  reopened.onDialog(() => "确认删除 UID：123450221");
  await reopened.press("删除历史记录");
  await reopened.waitFor("暂无角色养成计划");
  await reopened.type("growth-search", "安柏");
  await reopened.press("规划安柏");
  await reopened.clear("growth-target-level");
  await reopened.type("growth-target-level", "20");
  await reopened.clear("growth-target-phase");
  await reopened.type("growth-target-phase", "1");
  expect(reopened.texts()).toContain("小灯草 · 需求 3 · 抓包库存 0 · 缺口 3");
  await reopened.press("切换至 UID：123450222");
  await reopened.press("查看安柏的计划（等级 1 → 2）");
  expect(reopened.texts()).toContain("经验书折算 · 需求 1000 · 缺口 1000");
}, 60000);

windowsTest("opens material details from a growth plan and returns with edits intact", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450234");
  await app.press("创建 UID 数据空间");
  await app.press("养成计划");
  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "21");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  await app.waitFor("小灯草 · 需求 3 · 抓包库存 0 · 缺口 3");
  await app.press("id:growth-material-link-100055");
  expect(app.shows("id:encyclopedia-detail-materials-smalllampgrass")).toBe(true);
  expect(app.texts().join("\n")).toContain("材料 小灯草");
  expect(app.texts().join("\n")).toContain("角色资料 → 材料 小灯草");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:角色资料")).toBe(true);
  expect(app.shows("id:profile-growth-panel")).toBe(true);
  expect(app.texts()).toContain("安柏的养成计划");
  expect(app.texts()).toContain("小灯草 · 需求 3 · 抓包库存 0 · 缺口 3");
}, 60000);

windowsTest("previews and backs up a complete inventory before importing it for the chosen UID", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450120");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/genshinData_GOOD_2026_10_09_08_00.json");
  await app.press("读取 GOOD 文件");
  await app.type("inventory-captured-at", "+08:00");
  await app.press("预览背包导入至 UID 123450120");
  expect(app.texts()).toContain("UID 123450120 · 武器 1 件 · 圣遗物 1 件 · 材料 1 种");
  expect(app.texts()).toContain("暂无背包快照");
  await app.press("备份并确认完整导入");
  expect(app.texts().join("\n")).toContain("导入前备份：");
  expect(app.texts()).toContain("采集时间：2026-10-09T08:00:00+08:00");
  expect(app.texts().join("\n")).toContain("DullBlade · 等级 20");
  await app.press("圣遗物");
  expect(app.texts().join("\n")).toContain("GladiatorsFinale");
  await app.press("材料");
  expect(app.texts()).toContain("SlimeCondensate · 数量 81");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-newer.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450120");
  await app.press("备份并确认完整导入");
  await app.press("材料");
  expect(app.texts()).toContain("SlimeCondensate · 数量 3");
  const result = app.texts().find((line) => line.startsWith("已导入 UID 123450120 的背包快照。"));
  expect(result).toBeDefined();
  const backup = result?.split("导入前备份：")[1] ?? "";
  await app.clear("inventory-file");
  await app.type("inventory-file", backup);
  await app.press("读取 GOOD 文件");
  expect(app.texts()).toContain("文件采集时间：2026-10-09T08:00:00+08:00");
  await app.press("预览背包导入至 UID 123450120");
  expect(app.texts()).toContain("这份背包快照已保存。");
  expect(app.texts()).not.toContain("备份并确认完整导入");
}, 60000);

windowsTest("imports a partial GOOD inventory and keeps omitted material counts after reopening", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450125");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-newer.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450125");
  await app.press("备份并确认完整导入");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-scanner.json");
  await app.press("读取 GOOD 文件");
  expect(app.texts()).toContain("文件包含：武器、圣遗物。未提供的类别保留本机记录。");
  await app.press("预览背包导入至 UID 123450125");
  await app.press("备份并确认导入所含类别");

  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("角色资料");
  if (!reopened.texts().includes("当前游戏 UID：123450125")) {
    await reopened.press("切换至 UID：123450125");
  }
  await reopened.press("背包仓库");
  expect(reopened.texts().join("\n")).toContain("DullBlade · 等级 20");
  await reopened.press("圣遗物");
  expect(reopened.texts()).toContain("此快照无圣遗物记录");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("SlimeCondensate · 数量 3");

  await reopened.type("inventory-file", "tests/data/inventory-good-kamera-materials.json");
  await reopened.press("读取 GOOD 文件");
  await reopened.press("预览背包导入至 UID 123450125");
  expect(reopened.texts()).toContain("UID 123450125 · 材料 1 种");
  await reopened.press("备份并确认导入所含类别");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("SlimeCondensate · 数量 4");
  await reopened.press("武器");
  expect(reopened.texts().join("\n")).toContain("DullBlade · 等级 20");

  await reopened.press("背包快照历史");
  await reopened.press("查看旧快照：2026-11-01T08:00:00+08:00");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("正在查看旧快照");
  expect(reopened.texts()).toContain("采集时间：2026-11-01T08:00:00+08:00");
  expect(reopened.texts()).toContain("此旧快照未包含材料记录");

  await reopened.clear("inventory-file");
  await reopened.type("inventory-file", "tests/data/genshin_export_2026-11-03_08-00-00.json");
  await reopened.press("读取 GOOD 文件");
  await reopened.type("inventory-captured-at", "+08:00");
  await reopened.press("预览背包导入至 UID 123450125");
  expect(reopened.texts()).toContain("待导入采集时间：2026-11-03T08:00:00+08:00");

  await reopened.clear("inventory-file");
  await reopened.type("inventory-file", "tests/data/genshinData_GOOD_2026_10_09_08_00.json");
  await reopened.press("读取 GOOD 文件");
  await reopened.clear("inventory-captured-at");
  await reopened.type("inventory-captured-at", "2026-11-04T08:00:00+08:00");
  await reopened.press("预览背包导入至 UID 123450125");
  expect(reopened.texts()).toContain(
    "目标 UID 当前相关快照：2026-11-02T08:00:00+08:00（材料）、2026-11-01T08:00:00+08:00（武器、圣遗物）",
  );
  await reopened.press("备份并确认完整导入");
  const multiResult = reopened.texts().find((line) => line.startsWith("已导入 UID 123450125 的背包快照。"));
  expect(multiResult).toBeDefined();
  const backups = (multiResult?.split("导入前备份：")[1] ?? "").split("、");
  expect(backups.length).toBe(2);
  for (const backupPath of backups) {
    await reopened.clear("inventory-file");
    await reopened.type("inventory-file", backupPath);
    await reopened.press("读取 GOOD 文件");
    await reopened.press("预览背包导入至 UID 123450125");
    expect(reopened.texts()).toContain("这份背包快照已保存。");
  }
}, 60000);

windowsTest("keeps older inventory selectable and reopens separate UID inventories", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450121");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-newer.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450121");
  await app.press("备份并确认完整导入");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/genshinData_GOOD_2026_10_09_08_00.json");
  await app.press("读取 GOOD 文件");
  await app.type("inventory-captured-at", "+08:00");
  await app.press("预览背包导入至 UID 123450121");
  expect(app.texts()).toContain("这份快照较旧，导入后可在历史中主动选择。");
  await app.press("备份并确认完整导入");
  expect(app.texts()).toContain("采集时间：2026-10-10T07:50:00+08:00");
  await app.press("背包快照历史");
  await app.press("查看旧快照：2026-10-09T08:00:00+08:00");
  expect(app.texts()).toContain("正在查看旧快照");
  await app.press("材料");
  expect(app.texts()).toContain("SlimeCondensate · 数量 81");

  await app.press("角色资料");
  await app.type("game-uid", "123450122");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.press("预览背包导入至 UID 123450122");
  await app.press("备份并确认完整导入");
  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("角色资料");
  await reopened.press("背包仓库");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("UID 123450122 的背包仓库");
  expect(reopened.texts()).toContain("SlimeCondensate · 数量 81");
  await reopened.press("角色资料");
  await reopened.press("切换至 UID：123450121");
  await reopened.press("背包仓库");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("采集时间：2026-10-10T07:50:00+08:00");
  expect(reopened.texts()).toContain("SlimeCondensate · 数量 3");
  await reopened.press("角色资料");
  await reopened.press("资料管理");
  reopened.onDialog(() => "确认删除 UID：123450121");
  await reopened.press("删除历史记录");
  await reopened.press("背包仓库");
  await reopened.waitFor("暂无背包快照");
  await reopened.press("角色资料");
  await reopened.press("切换至 UID：123450122");
  await reopened.press("背包仓库");
  await reopened.press("材料");
  expect(reopened.texts()).toContain("SlimeCondensate · 数量 81");
}, 60000);

windowsTest("uses the incomplete-category confirmation and preserves the UID and time in GOOD v3 inventory", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450123");
  await app.press("创建 UID 数据空间");
  await app.type("game-uid", "123450124");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  await app.type("inventory-file", "tests/data/inventory-good-kamera-empty-artifacts.json");
  await app.press("读取 GOOD 文件");
  await app.press("预览背包导入至 UID 123450123");
  expect(app.texts()).toContain("UID 123450123 · 武器 1 件 · 材料 1 种");
  await app.press("确认缺失类别的库存为空");
  await app.press("预览背包导入至 UID 123450123");
  expect(app.texts()).toContain("UID 123450123 · 武器 1 件 · 圣遗物 0 件 · 材料 1 种");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-leyline.json");
  await app.press("读取 GOOD 文件");
  expect(app.texts()).toContain("文件声明游戏 UID：123450123");
  expect(app.texts()).toContain("文件采集时间：2026-10-14T19:06:40.123Z");
  expect(app.texts()).not.toContain("预览背包导入至 UID 123450124");
  await app.press("预览背包导入至 UID 123450123");
  await app.press("备份并确认完整导入");
  expect(app.texts()).toContain("暂无背包快照");
  await app.press("角色资料");
  await app.press("切换至 UID：123450123");
  await app.press("背包仓库");
  expect(app.texts()).toContain("采集时间：2026-10-14T19:06:40.123Z");
  await app.press("圣遗物");
  expect(app.texts().join("\n")).toContain("GladiatorsFinale");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-duplicate-material.json");
  await app.press("读取 GOOD 文件");
  expect(app.texts().join("\n")).toContain("材料标识重复：Mora");
  expect(app.texts()).not.toContain("预览背包导入至 UID 123450123");

  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/inventory-good-leyline-partial.json");
  await app.press("读取 GOOD 文件");
  expect(app.texts()).toContain("文件包含未完整共享的背包数据，请导出完整的武器、圣遗物和材料。");
  expect(app.texts()).not.toContain("预览背包导入至 UID 123450123");
}, 60000);

test("opens the launcher home and reaches installation controls", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("原神启动器");
  await app.press("管理游戏");
  expect(app.texts()).not.toContain("选择游戏目录");
  await app.press("更换目录");
  expect(app.texts()).toContain("选择游戏目录");
  expect(app.texts()).not.toContain("普通启动");
});

windowsTest("opens a separate achievement tab from the launcher sidebar", async () => {
  const app = await open(".");
  await app.press("成就管理");
  expect(app.texts()).toContain("读取 UIAF 文件");
  expect(app.texts()).not.toContain("读取 UIGF 文件");
});

windowsTest("saves and clears manual achievement progress by UID without authorization", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  await app.press("角色资料");
  await app.type("game-uid", "123450017");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  expect(app.texts().some(line => line === "成就目录 · 原神 7.2" || line === "成就目录 · 原神 7.3")).toBe(true);
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");
  await app.press("id:achievement-collection-1");
  expect(app.texts()).not.toContain("人铸赋形 · 成就 80007 · 未完成");
  expect(app.texts()).toContain("尘世巡游·第一辑 · 已完成 0/6 · 原石 0/30");
  await app.press("标记完成：风与异乡人（80001）");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 已完成 · 进度未记录");
  expect(app.texts()).toContain("完成时间未知 · 来源：手动标记");
  expect(app.texts()).toContain("尘世巡游·第一辑 · 已完成 1/6 · 原石 5/30");

  await app.press("角色资料");
  await app.type("game-uid", "123450117");
  await app.press("创建 UID 数据空间");
  const reopened = await open(".");
  await reopened.press("成就管理");
  expect(reopened.texts()).toContain("UID 123450117 的成就合辑");
  expect(reopened.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");
  await reopened.press("标记完成：风与异乡人（80001）");
  await reopened.press("角色资料");
  await reopened.press("切换至 UID：123450017");
  await reopened.press("成就管理");
  expect(reopened.texts()).toContain("风与异乡人 · 成就 80001 · 已完成 · 进度未记录");
  expect(reopened.texts()).toContain("完成时间未知 · 来源：手动标记");
  await reopened.press("取消完成：风与异乡人（80001）");
  expect(reopened.texts()).toContain("风与异乡人 · 成就 80001 · 未完成 · 进度未记录");
  await reopened.press("标记完成：风与异乡人（80001）");

  await reopened.press("角色资料");
  await reopened.press("资料管理");
  reopened.onDialog(() => "确认删除 UID：123450017");
  await reopened.press("删除历史记录");
  await reopened.waitFor("已清除 UID 123450017 的本机历史记录");
  await reopened.press("成就管理");
  expect(reopened.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");
  await reopened.press("角色资料");
  await reopened.press("切换至 UID：123450117");
  await reopened.press("成就管理");
  expect(reopened.texts()).toContain("风与异乡人 · 成就 80001 · 已完成 · 进度未记录");
});

windowsTest("browses the achievement catalog by name, description, ID, version and completion", async () => {
  const app = await open(".");
  await app.press("角色资料");
  await app.type("game-uid", "123450217");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.press("下一页");
  expect(app.texts().some(line => line.startsWith("已完成 0 项 · 共 1909 项 · 第 2/"))).toBe(true);
  await app.type("achievement-search", "寒冬的冒险家");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 未完成");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 2 阶段 · 目标 7 · 成就 86103 · 未完成");
  await app.clear("achievement-search");
  await app.type("achievement-search", "86102");
  expect(app.texts()).toContain("已完成 0 项 · 共 1 项 · 第 1/1 页");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 未完成");
  await app.clear("achievement-search");
  await app.type("achievement-search", "完成7个大世界限时挑战");
  await app.press("版本：全部版本");
  await app.press("v7.2");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 2 阶段 · 目标 7 · 成就 86103 · 未完成");
  expect(app.texts()).not.toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 未完成");
  await app.press("id:achievement-status-complete");
  expect(app.texts()).toContain("未找到匹配的成就");
  await app.press("id:achievement-status-incomplete");
  await app.press("标记完成：寒冬的冒险家·其二（86103）");
  expect(app.texts()).toContain("未找到匹配的成就");
  await app.press("id:achievement-status-complete");
  expect(app.texts()).toContain("已完成 1 项 · 共 1 项 · 第 1/1 页");
  expect(app.texts().some(line => line.includes("寒冬的冒险家·其二") && line.includes("已完成 2/3"))).toBe(true);
});

windowsTest("combines collection, status, hidden, search and version achievement filters", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  await app.press("角色资料");
  await app.type("game-uid", "123450617");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");

  await app.press("id:achievement-collection-17");
  expect(app.texts()).toContain("心跳的记忆 · 已完成 0/57 · 原石 0/570");
  await app.press("id:achievement-hide-filter");
  expect(app.texts()).toContain("全部 (38)");

  await app.press("版本：全部版本");
  await app.press("v1.4");
  expect(app.texts()).toContain("全部 (8)");
  expect(app.texts()).toContain("仅隐藏成就");

  await app.type("achievement-search", "辣椒");
  expect(app.texts()).toContain("全部 (1)");
  expect(app.texts()).toContain("未完成 (1)");
  expect(app.texts()).toContain("已完成 (0)");
  expect(app.texts()).toContain("辣椒英雄 · 成就 84107 · 未完成");
  expect(app.shows("id:achievement-row-84107 >> text:隐藏")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("视频教程");

  await app.press("标记完成：辣椒英雄（84107）");
  expect(app.texts()).toContain("辣椒英雄 · 成就 84107 · 已完成 · 进度未记录");
  expect(app.texts()).toContain("完成时间未知 · 来源：手动标记");
  expect(app.texts()).toContain("未完成 (0)");
  expect(app.texts()).toContain("已完成 (1)");
  await app.press("id:achievement-status-complete");
  expect(app.texts()).toContain("辣椒英雄 · 成就 84107 · 已完成 · 进度未记录");
  await app.clear("achievement-search");
  expect(app.texts()).toContain("全部 (8)");
  expect(app.texts()).toContain("未完成 (7)");
  expect(app.texts()).toContain("已完成 (1)");
  expect(app.texts()).toContain("已完成 1 项 · 共 1 项 · 第 1/1 页");
  expect(app.texts().join("\n")).not.toContain("慧眼识妖！");
}, 60000);

windowsTest("progressive achievement stages inline, cascade and persist across restarts", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  await app.press("角色资料");
  await app.type("game-uid", "123450717");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.type("achievement-search", "寒冬的冒险家·其二");

  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 未完成");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 2 阶段 · 目标 7 · 成就 86103 · 未完成");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 3 阶段 · 目标 14 · 成就 86104 · 未完成");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 0/3 阶段");
  expect(app.shows("id:achievement-group-86102 >> text:I")).toBe(true);
  expect(app.shows("id:achievement-group-86102 >> text:II")).toBe(true);
  expect(app.shows("id:achievement-group-86102 >> text:III")).toBe(true);
  expect(app.shows("id:achievement-group-86102 >> text:原石 5")).toBe(true);
  expect(app.shows("id:achievement-group-86102 >> text:原石 10")).toBe(true);
  expect(app.shows("id:achievement-group-86102 >> text:原石 20")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("展开阶段");
  expect(app.texts().join("\n")).not.toContain("收起阶段");
  expect(app.texts().join("\n")).not.toContain("视频教程");

  await app.press("标记完成：寒冬的冒险家·其二（86103）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 已完成 · 进度未记录");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 2 阶段 · 目标 7 · 成就 86103 · 已完成 · 进度未记录");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 3 阶段 · 目标 14 · 成就 86104 · 未完成");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 2/3 阶段");
  expect(app.shows("id:achievement-group-toggle-86102 >> text:−")).toBe(true);
  expect(app.texts()).toContain("至冬·冰与苍星的圣都·其之二 · 已完成 2/16 · 原石 15/155");

  await app.press("标记整组完成：寒冬的冒险家·其二（86102）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 3/3 阶段");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 3 阶段 · 目标 14 · 成就 86104 · 已完成 · 进度未记录");
  expect(app.shows("id:achievement-group-toggle-86102 >> text:☑")).toBe(true);
  expect(app.texts()).toContain("至冬·冰与苍星的圣都·其之二 · 已完成 3/16 · 原石 35/155");

  await app.press("取消完成：寒冬的冒险家·其二（86102）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 1 阶段 · 目标 3 · 成就 86102 · 未完成 · 进度未记录");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 2 阶段 · 目标 7 · 成就 86103 · 未完成 · 进度未记录");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 第 3 阶段 · 目标 14 · 成就 86104 · 未完成 · 进度未记录");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 0/3 阶段");
  expect(app.shows("id:achievement-group-toggle-86102 >> text:☐")).toBe(true);
  expect(app.texts()).toContain("至冬·冰与苍星的圣都·其之二 · 已完成 0/16 · 原石 0/155");

  await app.press("标记整组完成：寒冬的冒险家·其二（86102）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 3/3 阶段");
  await app.press("取消整组完成：寒冬的冒险家·其二（86102）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 0/3 阶段");
  await app.press("标记整组完成：寒冬的冒险家·其二（86102）");
  expect(app.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 3/3 阶段");

  const reopened = await open(".", { width: 1040, height: 720 });
  await reopened.press("成就管理");
  await reopened.type("achievement-search", "寒冬的冒险家·其二");
  expect(reopened.texts()).toContain("寒冬的冒险家·其二 · 共 35 原石 · 已完成 3/3 阶段");
  expect(reopened.texts()).toContain("寒冬的冒险家·其二 · 第 3 阶段 · 目标 14 · 成就 86104 · 已完成 · 进度未记录");
}, 60000);

windowsTest("confirms achievement collection batch toggles with keyboard, filters and restart", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  await app.press("角色资料");
  await app.type("game-uid", "123450318");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.press("id:achievement-collection-17");
  expect(app.texts()).toContain("心跳的记忆 · 已完成 0/57 · 原石 0/570");
  expect(app.texts()).toContain("隐藏成就 0/38");
  await app.press("id:achievement-hide-filter");
  expect(app.texts()).toContain("全部 (38)");
  await app.press("标记完成：辣椒英雄（84107）");
  expect(app.texts()).toContain("心跳的记忆 · 已完成 1/57 · 原石 5/570");
  expect(app.texts()).toContain("隐藏成就 1/38");

  await app.press("全选本合辑");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);
  expect(app.texts()).toContain("全选本合辑？");
  expect(app.texts()).toContain("合辑：心跳的记忆 · 将变更 56 项目录成就");

  // 默认聚焦「取消」：Enter 不写入，关闭后焦点归还到触发按钮。
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.texts()).toContain("心跳的记忆 · 已完成 1/57 · 原石 5/570");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  // Esc 关闭不写入，并把焦点归还到触发按钮。
  await app.keyboard.press("escape");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.texts()).toContain("心跳的记忆 · 已完成 1/57 · 原石 5/570");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  // 点击「取消」关闭不写入，焦点仍归还到触发按钮。
  await app.press("id:achievement-batch-cancel");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.texts()).toContain("心跳的记忆 · 已完成 1/57 · 原石 5/570");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  // 焦点限制在弹窗内：两次 Tab 从「取消」经确认按钮回到「取消」，Enter 仍不写入。
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.texts()).toContain("心跳的记忆 · 已完成 1/57 · 原石 5/570");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(true);

  // Tab 从「取消」移到确认按钮，Enter 执行全选。
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:achievement-batch-dialog")).toBe(false);
  expect(app.texts()).toContain("心跳的记忆 · 已完成 57/57 · 原石 570/570");
  expect(app.texts()).toContain("已完成 57/57 · 100%");
  expect(app.texts()).toContain("原石 570/570");
  expect(app.texts()).toContain("取消全选本合辑");
  expect(app.texts()).toContain("全部 (38)");
  expect(app.texts().some(line => line.startsWith("已完成 38 项 · 共 38 项"))).toBe(true);
  expect(app.texts()).toContain("辣椒英雄 · 成就 84107 · 已完成 · 进度未记录");

  await app.press("导出 UIAF v1.1");
  const exportLine = app
    .texts()
    .find(line => line.startsWith("UID 123450318 的 UIAF v1.1 已导出："));
  expect(exportLine).toBeDefined();
  const exportPath = exportLine?.split("已导出：")[1] ?? "";

  // 仅展示「未完成」时，取消全选仍作用于整个合辑的 57 项，而非筛选出的 38 项。
  await app.press("id:achievement-status-incomplete");
  expect(app.texts()).toContain("未找到匹配的成就");
  expect(app.texts()).toContain("取消全选本合辑");
  await app.press("取消全选本合辑");
  expect(app.texts()).toContain("取消全选本合辑？");
  expect(app.texts()).toContain("合辑：心跳的记忆 · 将变更 57 项目录成就");
  await app.press("id:achievement-batch-confirm");
  expect(app.texts()).toContain("心跳的记忆 · 已完成 0/57 · 原石 0/570");
  expect(app.texts()).toContain("已完成 0/57 · 0%");
  expect(app.texts()).toContain("原石 0/570");
  expect(app.texts()).toContain("全选本合辑");
  expect(app.texts().some(line => line.startsWith("已完成 0 项 · 共 38 项"))).toBe(true);
  expect(app.texts()).toContain("辣椒英雄 · 成就 84107 · 未完成 · 进度未记录");

  // 重启后取消全选状态保持。
  const cancelled = await open(".", { width: 1040, height: 720 });
  await cancelled.press("成就管理");
  await cancelled.press("id:achievement-collection-17");
  expect(cancelled.texts()).toContain("心跳的记忆 · 已完成 0/57 · 原石 0/570");
  expect(cancelled.texts()).toContain("全选本合辑");

  // 导入全选后导出的 UIAF，验证导出与完成状态一致。
  await cancelled.type("uiaf-file", exportPath);
  await cancelled.press("读取 UIAF 文件");
  expect(cancelled.texts().join("\n")).toContain("已导入 UID 123450318 的成就进度");
  expect(cancelled.texts()).toContain("心跳的记忆 · 已完成 57/57 · 原石 570/570");
  expect(cancelled.texts()).toContain("取消全选本合辑");

  // 重启后全选状态保持。
  const completed = await open(".", { width: 1040, height: 720 });
  await completed.press("成就管理");
  await completed.press("id:achievement-collection-17");
  expect(completed.texts()).toContain("心跳的记忆 · 已完成 57/57 · 原石 570/570");
  expect(completed.texts()).toContain("取消全选本合辑");

  // 批量写入覆盖多阶段成就的全部子阶段。
  await completed.press("id:achievement-collection-2");
  expect(completed.texts()).toContain("冒险手艺 · 已完成 0/7 · 原石 0/80");
  await completed.press("全选本合辑");
  expect(completed.texts()).toContain("合辑：冒险手艺 · 将变更 7 项目录成就");
  await completed.press("id:achievement-batch-confirm");
  expect(completed.texts()).toContain("冒险手艺 · 已完成 7/7 · 原石 80/80");
  expect(completed.texts()).toContain("生存专家 · 共 35 原石 · 已完成 3/3 阶段");
  expect(completed.texts()).toContain("生存专家 · 第 3 阶段 · 目标 40 · 成就 80010 · 已完成 · 进度未记录");
}, 60000);

windowsTest("switches achievement collections from the narrow selector bar", async () => {
  const app = await open(".", { width: 480, height: 640 });
  await app.press("角色资料");
  await app.type("game-uid", "123450418");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  expect(app.shows("id:achievement-collection-switch")).toBe(true);
  expect(app.shows("id:achievement-collection-sidebar")).toBe(false);
  expect(app.texts()).toContain("当前合辑 · 全部成就");
  await app.press("id:achievement-collection-switch-toggle");
  await app.press("id:achievement-collection-1");
  expect(app.texts()).toContain("当前合辑 · 尘世巡游·第一辑");
  expect(app.texts()).toContain("尘世巡游·第一辑");
  expect(app.texts()).toContain("已完成 0/6 · 0%");
  expect(app.texts()).toContain("原石 0/30");
}, 60000);

windowsTest("guides a UIAF whose declared UID space is absent", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  await app.press("角色资料");
  await app.type("game-uid", "123450519");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.type("uiaf-file", "tests/data/uiaf-v1.1-unknown-uid.json");
  await app.press("读取 UIAF 文件");
  expect(app.texts()).toContain("文件声明的 UID 为 999999999，请先在角色资料中创建该数据空间");
  expect(app.texts()).toContain("前往角色资料");
  await app.press("id:uiaf-import-cancel");
  expect(app.texts().join("\n")).not.toContain("导入前备份：");
  await app.press("角色资料");
  await app.type("game-uid", "999999999");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");
}, 60000);

windowsTest("backups then imports UIAF directly and selects a UID only when needed", async () => {
  const app = await open(".");
  await app.press("角色资料");
  await app.type("game-uid", "123450018");
  await app.press("创建 UID 数据空间");
  await app.type("game-uid", "123450019");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.type("uiaf-file", "tests/data/uiaf-v1.1.json");
  await app.press("读取 UIAF 文件");
  expect(app.texts()).toContain("文件未声明 UID，请选择导入目标");
  expect(app.texts()).not.toContain("备份并确认导入");
  await app.press("id:uiaf-import-cancel");
  expect(app.texts().some(line => line.startsWith("暂无成就进度"))).toBe(true);
  expect(app.texts().join("\n")).not.toContain("导入前备份：");
  await app.keyboard.press("enter");
  expect(app.texts()).toContain("文件未声明 UID，请选择导入目标");
  await app.press("导入至 UID 123450018");
  expect(app.texts().join("\n")).toContain("已导入 UID 123450018 的成就进度。导入前备份：");
  expect(app.texts().join("\n")).toContain("导入至 UID 123450018：新增 2，更新 0，无变化 0");
  expect(app.texts().some(line => line.startsWith("暂无成就进度"))).toBe(true);
  expect(app.texts().join("\n")).not.toContain("预览导入");

  await app.press("角色资料");
  await app.press("切换至 UID：123450018");
  await app.press("成就管理");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 已领取 · 进度 1");
  expect(app.texts()).toContain("完成时间：2020-09-25 00:00:00 (UTC+8) · 来源：UIAF 导入");
  expect(app.texts()).toContain("千嶂万仞 · 成就 80002 · 未完成 · 进度 30");
  await app.clear("uiaf-file");
  await app.type("uiaf-file", "tests/data/uiaf-v1.1.json");
  await app.press("读取 UIAF 文件");
  await app.press("导入至 UID 123450018");
  expect(app.texts().join("\n")).toContain("导入至 UID 123450018：新增 0，更新 0，无变化 2");
  expect(app.texts().join("\n")).toContain("重复 2，冲突 0（冲突按状态、进度与完成时间自动合并）");
  expect(app.texts().join("\n")).not.toContain("导入前备份：");

  await app.clear("uiaf-file");
  await app.type("uiaf-file", "tests/data/uiaf-v1.1-overlap.json");
  await app.press("读取 UIAF 文件");
  expect(app.texts().join("\n")).toContain("已导入 UID 123450018 的成就进度。导入前备份：");
  expect(app.texts().join("\n")).toContain("导入至 UID 123450018：新增 1，更新 1，无变化 1");
  expect(app.texts().join("\n")).toContain("重复 1，冲突 1（冲突按状态、进度与完成时间自动合并）");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 已领取 · 进度 40");
  expect(app.texts()).toContain("完成时间：2020-09-24 00:00:00 (UTC+8) · 来源：UIAF 导入");
  expect(app.texts().join("\n")).toContain("人铸赋形 · 成就 80007");
  await app.press("标记完成：千嶂万仞（80002）");
  expect(app.texts()).toContain("千嶂万仞 · 成就 80002 · 已完成 · 进度 30");
  await app.press("取消完成：千嶂万仞（80002）");
  expect(app.texts()).toContain("千嶂万仞 · 成就 80002 · 未完成 · 进度 30");

  const reopened = await open(".", { width: 1040, height: 720 });
  await reopened.press("成就管理");
  expect(reopened.texts()).toContain("完成时间：2020-09-24 00:00:00 (UTC+8) · 来源：UIAF 导入");
  await reopened.press("id:achievement-collection-outside");
  expect(reopened.texts()).toContain("成就 999999 · 已完成 · 进度 2");
  expect(reopened.texts()).toContain("完成时间未知 · 来源：UIAF 导入");
  await reopened.press("导出 UIAF v1.1");
  const exportPrefix = "UID 123450018 的 UIAF v1.1 已导出：";
  const exported = reopened.texts().find(line => line.startsWith(exportPrefix));
  expect(typeof exported).toBe("string");
  await reopened.type("uiaf-file", exported!.slice(exportPrefix.length));
  await reopened.press("读取 UIAF 文件");
  expect(reopened.texts().join("\n")).toContain("重复 3，冲突 0（冲突按状态、进度与完成时间自动合并）");
  expect(reopened.texts().join("\n")).not.toContain("预览导入");
});

windowsTest("confirms plugin injection toggle and persists master switch across restarts", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  expect(app.shows("id:launcher-page-title >> text:插件管理")).toBe(true);
  expect(app.shows("id:plugins-risk-card")).toBe(true);
  expect(app.shows("id:plugins-management-area")).toBe(false);
  expect(app.texts()).toContain("在游戏启动时注入插件需管理员权限，可能存在反作弊拦截或账号封禁风险，请谨慎开启。");

  const offSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(offSwitchColor).toBeTruthy();
  const copy = app.texts().join("\n");
  // 内部实现细节与规格明确禁止的旧文案；产品词由各自功能用例正向覆盖。
  for (const forbidden of ["[General]", "plugins-state.json", "跨重启保持", "扩展"]) {
    expect(copy).not.toContain(forbidden);
  }

  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("开启插件注入？");

  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(false);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);

  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(false);

  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-open-folder")).toBe(true);
  expect(app.texts()).toContain("暂未发现游戏插件");

  const reopenedOn = await open(".", { width: 1040, height: 800 });
  await reopenedOn.press("id:nav-plugins");
  expect(reopenedOn.shows("id:plugins-management-area")).toBe(true);

  await reopenedOn.press("id:plugins-injection-switch");
  expect(reopenedOn.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(reopenedOn.shows("id:plugins-management-area")).toBe(false);

  const reopenedOff = await open(".", { width: 1040, height: 800 });
  await reopenedOff.press("id:nav-plugins");
  expect(reopenedOff.shows("id:plugins-management-area")).toBe(false);
});

windowsTest("installs plugins from the preset catalog, direct link, and local zips with safe rejection", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  expect(app.shows("id:plugins-management-area")).toBe(true);

  // 预置仓库：夹具目录列出 .zip 资产，一键下载安装，独立开关默认开启。
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));
  expect(app.texts()).toContain("FufuUnlockerIsland.zip");
  expect(app.texts()).toContain("FufuWrappedPlugin.zip");
  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.texts().some(t => t.startsWith("已安装「UnlockerIsland」")));
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(true);
  expect(app.texts()).toContain("1.0.0");
  expect(app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor)
    .toBe(app.viewStyle("id:plugins-injection-switch")?.backgroundColor);

  // 自定义直链：v2 压缩包以同名外置目录更新插件，程序文件替换为 2.0.0。
  await app.press("id:plugins-get");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-v2.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.startsWith("已更新「UnlockerIsland」")));
  expect(app.texts()).toContain("2.0.0");
  expect(app.texts()).not.toContain("1.0.0");

  // 升级由单元测试覆盖配置值、追加节与淘汰节；此处仅验证端到端版本替换。
  await app.press("id:plugins-get-close");

  // 本地导入：单层外置目录压缩包安装为独立插件。
  await app.press("id:plugins-get");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-wrapped.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.startsWith("已安装「WrappedTool」")));

  // 非法包：缺少入口 dll、路径穿越与损坏压缩包均给出明确提示，不污染插件列表。
  await app.clear("plugins-url-input");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-broken.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("缺少入口 .dll 或 config.ini")));
  await app.clear("plugins-url-input");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-traversal.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("不安全路径")));
  await app.clear("plugins-url-input");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-corrupt.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("已损坏")));
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugin-card-FufuWrappedPlugin")).toBe(true);
  expect(app.texts()).not.toContain("plugin-fufu-broken");
  expect(app.texts()).not.toContain("CorruptPlugin");

  // 重启后插件列表与默认开启的独立开关保持不变。
  const reopened = await open(".", { width: 1040, height: 800 });
  await reopened.press("id:nav-plugins");
  await reopened.waitUntil(() => reopened.shows("id:plugin-card-FufuUnlockerIsland"));
  expect(reopened.shows("id:plugin-card-FufuWrappedPlugin")).toBe(true);
  expect(reopened.viewStyle("id:plugin-toggle-FufuWrappedPlugin")?.backgroundColor)
    .toBe(reopened.viewStyle("id:plugins-injection-switch")?.backgroundColor);
}, 60000);

windowsTest("clears only the chosen UID history via keyboard while preserving other UIDs and export files", async () => {
  const app = await open(".", { width: 1024, height: 1000 });
  await app.press("角色资料");
  await app.type("game-uid", "123450582");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.press("标记完成：风与异乡人（80001）");

  await app.press("角色资料");
  await app.type("game-uid", "123450581");
  await app.press("创建 UID 数据空间");
  await app.press("成就管理");
  await app.press("标记完成：风与异乡人（80001）");
  await app.press("导出 UIAF v1.1");
  const exportLine = app.texts().find(line => line.startsWith("UID 123450581 的 UIAF v1.1 已导出："));
  expect(exportLine).toBeDefined();
  const exportPath = exportLine?.split("已导出：")[1] ?? "";

  await app.press("角色资料");
  await app.press("资料管理");
  await app.keyboard.press("tab");
  app.onDialog(() => "取消");
  await app.keyboard.press("enter");
  expect(app.dialogs()[0]).toMatchObject({
    title: "删除 UID 123450581 的历史记录？",
    message: "将清除 UID 123450581 在本机数据库中的祈愿、成就、已拥有角色、背包快照与养成计划。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。",
    buttons: ["取消", "确认删除 UID：123450581"],
  });
  expect(app.dialogs()[0].message).not.toContain("手填库存");
  expect(app.dialogs()[0].message).not.toContain("备份文件");
  expect(app.texts()).not.toContain("已清除 UID 123450581 的本机历史记录");

  // Focus returns to 删除历史记录 after cancel; Enter opens the dialog again to confirm.
  app.onDialog(() => "确认删除 UID：123450581");
  await app.keyboard.press("enter");
  await app.waitFor("已清除 UID 123450581 的本机历史记录");
  expect(app.texts()).toContain("当前游戏 UID：123450581");

  // Target UID records are cleared, while the exported UIAF file remains readable.
  await app.press("成就管理");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");

  // The exported UIAF file remains readable and imports directly without a preview.
  await app.press("成就管理");
  await app.type("uiaf-file", exportPath);
  await app.press("读取 UIAF 文件");
  expect(app.texts().join("\n")).toContain("已导入 UID 123450581 的成就进度。导入前备份：");
  expect(app.texts().join("\n")).not.toContain("预览导入");

  // Other UID's records remain intact.
  await app.press("角色资料");
  await app.press("切换至 UID：123450582");
  await app.press("成就管理");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 已完成 · 进度未记录");
}, 60000);

windowsTest("analyzes single-page wish overview, filters records, and imports UIGF directly", async () => {
  const app = await open(".", { width: 1024, height: 1000 });

  await app.press("角色资料");
  await app.type("game-uid", "123450542");
  await app.press("创建 UID 数据空间");
  await app.type("game-uid", "123450541");
  await app.press("创建 UID 数据空间");

  // Empty UID: banner plus four zero-draw pool cards.
  await app.press("祈愿分析");
  expect(app.texts()).toContain("当前游戏 UID：123450541");
  expect(app.texts()).toContain("UID 123450541 暂无祈愿记录");
  expect(app.texts()).toContain("UIGF 规范");
  expect(app.texts()).toContain("导出 UIGF v4.2");
  expect(app.texts()).toContain("导入 UIGF");
  for (const card of [
    "wish-pool-standard",
    "wish-pool-character",
    "wish-pool-weapon",
    "wish-pool-chronicled",
  ]) {
    expect(app.shows(`id:${card} >> text:0 抽`)).toBe(true);
    expect(app.shows(`id:${card} >> text:暂无 5★ 记录`)).toBe(true);
  }
  for (const card of ["wish-pool-standard", "wish-pool-weapon", "wish-pool-chronicled"]) {
    expect(app.shows(`id:${card} >> text:5★ 平均`)).toBe(true);
    expect(app.shows(`id:${card} >> text:-`)).toBe(true);
  }
  expect(app.shows("id:wish-pool-character >> text:5★ 平均 / UP")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:- / - (0)")).toBe(true);

  // Single recognized group with an existing UID: skip preview, back up, and import directly.
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.0-initial.json");
  await app.press("开始导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("已导入 UID 123450541 的祈愿记录：新增 11，重复 0，冲突 0。导入前备份：")),
  );
  expect(app.shows("id:wish-import-dialog")).toBe(false);
  expect(app.shows("id:wish-import-panel")).toBe(false);
  expect(app.shows("id:wish-import-preview")).toBe(false);
  const directLine = app.texts().find(t =>
    t.startsWith("已导入 UID 123450541 的祈愿记录：新增 11，重复 0，冲突 0。导入前备份："),
  );
  const backupPath = directLine?.split("导入前备份：")[1] ?? "";
  expect(backupPath).not.toBe("");

  expect(app.texts()).toContain("UID 123450541 的祈愿统计 · 共 11 抽");
  expect(app.texts()).toContain("UID 123450541 的抽卡明细");
  expect(app.texts()).toContain("共 11 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-1002 >> text:神里绫华")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:角色")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:5★")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:2025-10-01 08:01:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-1002 >> text:≥2/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-1001 >> text:—")).toBe(true);
  expect(app.shows("id:wish-detail-row-1003 >> text:≥3/10")).toBe(true);
  expect(app.shows("id:wish-detail-row-1004 >> text:2/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-3001 >> text:≥1/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-3002 >> text:?")).toBe(true);
  expect(app.texts()).toContain(
    "保底估算要求最近一次对应星级至今的同池记录完整；历史缺失或存在星级未知记录时，仅能确定已导入末尾至少未出货的抽数范围，UIGF 无法确认是否漏抽或漏导入。",
  );
  expect(app.texts()).toContain(
    "集录祈愿与溯光祈愿共享 90 抽保底（UIGF 代码 500），估算需要两个祈愿的完整近期记录。",
  );
  expect(app.shows("id:wish-pool-character >> text:5 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:起止日期：2025-10-01")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:5★ 平均 / UP")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2.00 / - (0)")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:5★ 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2 [40.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:4★ 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:1 [20.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:3★ 统计")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2 [40.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:距上次五星：1 / 90 抽 · 最多再抽 89 次")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:刻晴")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:歪")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:神里绫华")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:≥2")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:up!")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:2 抽")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:起止日期：2025-10-02")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:距上次五星未知（80 抽上限）· 缺少五星记录 · 已导入末尾至少 2 抽未出五星")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:暂无 5★ 记录")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:3 抽")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:起止日期：2025-10-03")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:5★ 统计")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:1 [33.33%]")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:星级未知")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:距上次五星未知（90 抽上限）· 近期有星级未知记录 · 已导入末尾至少 1 抽未出五星")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:迪卢克")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:≥1")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:up!")).toBe(false);
  expect(app.shows("id:wish-pool-chronicled >> text:歪")).toBe(false);
  expect(app.shows("id:wish-pool-standard >> text:1 抽")).toBe(true);
  expect(app.shows("id:wish-pool-standard >> text:起止日期：2025-10-04")).toBe(true);

  // The in-card 5★ / 4★ switch updates both the pity bar and the progress rows.
  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-pool-character >> text:距上次四星：2 / 10 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:诺艾尔")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:≥3")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:刻晴")).toBe(false);
  await app.press("wish-pool-character-five-star");
  expect(app.shows("id:wish-pool-character >> text:刻晴")).toBe(true);
  await app.press("wish-pool-standard-four-star");
  expect(app.shows("id:wish-pool-standard >> text:安柏")).toBe(true);
  expect(app.shows("id:wish-pool-standard >> text:距上次四星：0 / 10 抽")).toBe(true);
  await app.press("wish-pool-chronicled-four-star");
  expect(app.shows("id:wish-pool-chronicled >> text:暂无 4★ 记录")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:距上次四星未知 · 近期有星级未知记录 · 已导入末尾至少 1 抽未出四星")).toBe(true);

  // The backup path from the summary is readable on disk.
  await app.press("导入 UIGF");
  await app.type("uigf-file", backupPath);
  await app.press("开始导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("导入至 UID 123450541：新增 0，重复 0，冲突 0")),
  );
  await app.press("取消");

  // Multi-group file: modal ownership selection, skipped games, then direct backup + write.
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.1-multi.json");
  await app.press("开始导入");
  expect(app.shows("id:wish-import-dialog")).toBe(true);
  expect(app.texts()).toContain("选择 UIGF 导入归属");
  expect(app.texts()).toContain("已跳过其他游戏数据：崩坏：星穹铁道、绝区零");
  expect(app.texts()).toContain("目标 UID：123450541（仅写入该 UID，不影响其他 UID）");
  expect(app.texts()).toContain("导入至 UID 123450541：新增 2，重复 1，冲突 1");
  expect(app.texts()).toContain("冲突记录将跳过，已保存记录会保留");
  await app.press("备份并导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("已导入 UID 123450541 的祈愿记录：新增 2，重复 1，冲突 1。导入前备份：")),
  );
  expect(app.shows("id:wish-import-dialog")).toBe(false);
  expect(app.texts()).toContain("UID 123450541 的祈愿统计 · 共 13 抽");
  expect(app.shows("id:wish-pool-character >> text:6 抽")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:2.00 / 4.00 (1)")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:温迪")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:up!")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:天空之翼")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:≥3")).toBe(true);

  // Unrecognized group: choose a target UID explicitly, then back up and write.
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.1-multi.json");
  await app.press("开始导入");
  await app.press("记录组 2（UID 无法识别 · 2 条）");
  expect(app.texts()).toContain("文件 UID 无法识别，请明确选择导入目标");
  await app.press("导入至 UID 123450542");
  expect(app.texts()).toContain("已选目标 UID 123450542");
  expect(app.texts()).toContain("导入至 UID 123450542：新增 2，重复 0，冲突 0");
  await app.press("备份并导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("已导入 UID 123450542 的祈愿记录：新增 2，重复 0，冲突 0。导入前备份：")),
  );

  // Esc closes the ownership modal without writing anything.
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.1-multi.json");
  await app.press("开始导入");
  expect(app.shows("id:wish-import-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:wish-import-dialog")).toBe(false);
  expect(app.texts()).toContain("已取消 UIGF 导入，本机祈愿记录未变更");
  expect(app.texts()).toContain("UID 123450541 的祈愿统计 · 共 13 抽");
  await app.press("取消");

  // The detail table combines pool, rarity, item-kind, and keyword filters.
  expect(app.texts()).toContain("UID 123450541 的抽卡明细");
  expect(app.texts()).toContain("共 13 条 · 第 1/1 页 · 时间 UTC+8");
  await app.type("wish-search", "15501");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.texts().some(t => t.includes("天空之翼"))).toBe(true);
  await app.clear("wish-search");
  await app.type("wish-search", "1006");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.texts().some(t => t.includes("温迪"))).toBe(true);
  await app.clear("wish-search");
  expect(app.texts()).toContain("共 13 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-pool-weapon");
  expect(app.texts()).toContain("共 3 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-rarity-5");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-2003 >> text:天空之翼")).toBe(true);
  expect(app.shows("id:wish-detail-row-2001 >> text:西风剑")).toBe(false);
  await app.press("id:wish-filter-kind-character");
  expect(app.texts()).toContain("当前筛选条件下没有匹配的祈愿记录");
  await app.press("id:wish-filter-rarity-all");
  await app.press("id:wish-filter-kind-all");
  expect(app.texts()).toContain("共 3 条 · 第 1/1 页 · 时间 UTC+8");
  await app.type("wish-search", "天空");
  expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.texts().some(t => t.includes("天空之翼"))).toBe(true);
  expect(app.texts().some(t => t.includes("西风剑"))).toBe(false);
  await app.press("清空筛选");
  expect(app.texts()).toContain("共 13 条 · 第 1/1 页 · 时间 UTC+8");

  // Leave a filter active; switching UID must start from the new UID's full table.
  await app.press("id:wish-filter-pool-character");
  expect(app.texts()).toContain("共 6 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("角色资料");
  await app.press("切换至 UID：123450542");
  await app.press("祈愿分析");
  expect(app.texts()).toContain("UID 123450542 的祈愿统计 · 共 2 抽");
  expect(app.texts()).toContain("UID 123450542 的抽卡明细");
  expect(app.texts()).toContain("共 2 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.texts().some(t => t.includes("匣里灭辰"))).toBe(true);
  expect(app.texts().some(t => t.includes("胡桃"))).toBe(true);
  expect(app.texts().some(t => t.includes("天空之翼"))).toBe(false);
  expect(app.shows("id:wish-detail-row-9002 >> text:2025-10-06 08:01:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-9002 >> text:4★")).toBe(true);

  // Reopen, verify persisted records, and round-trip UIGF v4.2 export.
  const reopened = await open(".", { width: 1024, height: 1000 });
  await reopened.press("祈愿分析");
  expect(reopened.texts()).toContain("当前游戏 UID：123450542");
  expect(reopened.texts()).toContain("UID 123450542 的祈愿统计 · 共 2 抽");
  await reopened.press("导出 UIGF v4.2");
  const exportLine = reopened.texts().find(t => t.startsWith("UID 123450542 的 UIGF v4.2 已导出："));
  expect(exportLine).toBeDefined();
  const exportPath = exportLine?.split("已导出：")[1] ?? "";
  await reopened.press("导入 UIGF");
  await reopened.type("uigf-file", exportPath);
  await reopened.press("开始导入");
  await reopened.waitUntil(() =>
    reopened.texts().some(t => t.startsWith("导入至 UID 123450542：新增 0，重复 2，冲突 0")),
  );
  expect(reopened.texts().some(t => t.includes("没有可导入的新增记录"))).toBe(true);
  expect(reopened.shows("id:wish-import-dialog")).toBe(false);
  await reopened.press("取消");

  await reopened.press("角色资料");
  await reopened.press("切换至 UID：123450541");
  await reopened.press("祈愿分析");
  expect(reopened.texts()).toContain("UID 123450541 的祈愿统计 · 共 13 抽");
}, 60000);

windowsTest("keeps every wish pity record in the scrollable pool card", async () => {
  const app = await open(".", { width: 1024, height: 1000 });

  await app.press("角色资料");
  await app.type("game-uid", "123450543");
  await app.press("创建 UID 数据空间");
  await app.press("祈愿分析");
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.2-pity-history.json");
  await app.press("开始导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("已导入 UID 123450543 的祈愿记录：新增 22，重复 0，冲突 0")),
  );

  expect(app.shows("id:wish-pool-character-progress >> text:测试五星一")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress >> text:测试五星八")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress >> text:测试五星九")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress >> text:测试五星十")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:1.00 / 1.00 (9)")).toBe(true);

  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-pool-character-progress >> text:测试四星一")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress >> text:测试四星十二")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:距上次四星：0 / 10 抽")).toBe(true);
}, 60000);

windowsTest("paginates the wish detail table at fifty rows and shows UTC+8 times", async () => {
  const app = await open(".", { width: 1024, height: 1000 });

  await app.press("角色资料");
  await app.type("game-uid", "123450544");
  await app.press("创建 UID 数据空间");
  await app.press("祈愿分析");
  await app.press("导入 UIGF");
  await app.type("uigf-file", "tests/data/uigf-v4.2-detail-page.json");
  await app.press("开始导入");
  await app.waitUntil(() =>
    app.texts().some(t => t.startsWith("已导入 UID 123450544 的祈愿记录：新增 55，重复 0，冲突 0")),
  );

  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-55 >> text:明细55")).toBe(true);
  expect(app.shows("id:wish-detail-row-6 >> text:明细06")).toBe(true);
  expect(app.shows("id:wish-detail-row-5 >> text:明细05")).toBe(false);
  expect(app.shows("id:wish-detail-row-50 >> text:10/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-10 >> text:≥10/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-55 >> text:2025-11-01 08:54:00")).toBe(true);

  await app.press("id:wish-filter-kind-character");
  expect(app.texts()).toContain("共 11 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-54 >> text:明细54")).toBe(false);
  await app.press("id:wish-filter-kind-all");
  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");

  await app.press("下一页");
  expect(app.texts()).toContain("共 55 条 · 第 2/2 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-5 >> text:明细05")).toBe(true);
  expect(app.shows("id:wish-detail-row-1 >> text:明细01")).toBe(true);
  expect(app.shows("id:wish-detail-row-55 >> text:明细55")).toBe(false);
  expect(app.shows("id:wish-detail-row-1 >> text:2025-11-01 08:00:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-5 >> text:≥5/10")).toBe(true);

  await app.press("上一页");
  expect(app.texts()).toContain("共 55 条 · 第 1/2 页 · 时间 UTC+8");

  await app.setViewport(480, 1000);
  await app.scroll("id:wish-detail-scroll", 600);
  expect(app.shows("id:wish-detail-row-55 >> text:明细55")).toBe(true);
  await app.scroll("id:wish-detail-scroll", -600);
}, 60000);

windowsTest("keeps plugin injection state and Plugins folder independent of UID history deletion", async () => {
  const app = await open(".", { width: 1040, height: 800 });

  await app.press("id:nav-plugins");
  if (!app.shows("id:plugins-management-area")) {
    await app.press("id:plugins-injection-switch");
    await app.press("id:plugins-confirm-accept");
  }
  await app.press("id:plugins-get");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));
  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.texts().some(t => t.includes("「UnlockerIsland」")));
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(true);
  const onColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  if (app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor !== onColor) {
    await app.press("id:plugin-toggle-FufuUnlockerIsland");
  }

  await app.press("id:nav-profile");
  await app.type("game-uid", "123450631");
  await app.press("创建 UID 数据空间");
  await app.press("id:nav-achievements");
  await app.press("标记完成：风与异乡人（80001）");

  // 关闭插件注入并删除该 UID 历史；插件安装与开关状态不随 UID 记录清理。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-FufuUnlockerIsland");
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-management-area")).toBe(false);

  await app.press("id:nav-profile");
  await app.press("资料管理");
  app.onDialog(() => "确认删除 UID：123450631");
  await app.press("删除历史记录");
  await app.waitFor("已清除 UID 123450631 的本机历史记录");

  await app.press("id:nav-achievements");
  expect(app.texts()).toContain("风与异乡人 · 成就 80001 · 未完成");

  await app.press("id:nav-plugins");
  expect(app.shows("id:plugins-management-area")).toBe(false);
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(true);
  const offColor = app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor;
  expect(offColor).not.toBe(app.viewStyle("id:plugins-injection-switch")?.backgroundColor);
}, 60000);
