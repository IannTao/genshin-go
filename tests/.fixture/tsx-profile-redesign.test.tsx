import { expect, open, test } from "nsh/test";
import { DARK, LIGHT, type Palette } from "../../ui/design/tokens";
import {
  BUTTON_SM_HEIGHT,
  PROFILE_ROSTER_SEARCH_MAX_WIDTH,
  PROFILE_ROSTER_SEARCH_MIN_WIDTH,
  PROFILE_ROSTER_WEAPON_WIDTH,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_SORT_WIDTH,
} from "../../ui/design/spacing";

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) throw new Error(`layout missing: ${selector}`);
  return layout;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function expectToolbarCard(app: TestApp, testID: string, palette: Palette = LIGHT) {
  const style = app.viewStyle(`id:${testID}`);
  expect(style?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.card));
  expect(
    style?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(palette.border)),
  ).toBe(true);
  expect(style?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(style?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
}

function expectToolbarGroups(
  app: TestApp,
  testID: string,
  leftID: string,
  rightID: string,
) {
  const card = required(app, `id:${testID}`);
  const left = required(app, `id:${leftID}`);
  const right = required(app, `id:${rightID}`);
  // `.gg-toolbar` card: 1px border + 10px 14px padding, right group pinned to
  // the trailing edge and both groups on one centered row.
  expect(Math.abs(left.x - card.x - 15)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(right.x + right.width - card.x - card.width + 15)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(centerY(left) - centerY(right))).toBeLessThanOrEqual(1.5);
  expect(left.y).toBeGreaterThanOrEqual(card.y + 9.5);
  expect(left.y + left.height).toBeLessThanOrEqual(card.y + card.height - 9.5);
  expect(right.x).toBeGreaterThan(left.x + left.width - 0.5);
  return { card, left, right };
}

function expectInlineField(
  app: TestApp,
  fieldID: string,
  labelID: string,
  labelText: string,
  controlID: string,
  palette: Palette = LIGHT,
) {
  const field = required(app, `id:${fieldID}`);
  const label = required(app, `id:${labelID}`);
  const control = required(app, `id:${controlID}`);
  expect(Math.abs(centerY(label) - centerY(control))).toBeLessThanOrEqual(1);
  expect(Math.abs(label.x - field.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(control.x - (label.x + label.width) - 6)).toBeLessThanOrEqual(1);
  const labelStyle = app.spanStyle(`id:${labelID} >> text:${labelText}`);
  expect(labelStyle.fontSize).toBe(12);
  expect(labelStyle.fontWeight).toBe(500);
  expect(labelStyle.color.toLowerCase()).toBe(resolvedColor(palette.mutedInk));
  return { field, label, control };
}

function expectFilterChip(
  app: TestApp,
  testID: string,
  label: string,
  selected: boolean,
  palette: Palette = LIGHT,
) {
  const box = required(app, `id:${testID}`);
  expect(box.height).toBe(28);
  const style = app.viewStyle(`id:${testID}`);
  expect(style?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(selected ? palette.navActiveBg : palette.card),
  );
  expect(style?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(palette.border))).toBe(true);
  expect(style?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(style?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const text = app.spanStyle(`id:${testID} >> text:${label}`);
  expect(text.fontSize).toBe(12);
  expect(text.fontWeight).toBe(500);
  expect(text.color.toLowerCase()).toBe(
    resolvedColor(selected ? palette.navActiveInk : palette.bodyInk),
  );
}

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

function blend(foreground: string, background: string, alpha: number): string {
  const parse = (hex: string) => {
    const value = hex.replace("#", "");
    return [0, 2, 4].map((index) => parseInt(value.slice(index, index + 2), 16));
  };
  const front = parse(foreground);
  const back = parse(background);
  const mixed = front.map((channel, index) =>
    Math.round(channel * alpha + back[index] * (1 - alpha)),
  );
  return `#${mixed.map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
}

test("redesigns my characters roster with search, pure element icons and rich detail rows", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-header-actions")).toBe(true);
  expect(app.shows("id:profile-header-status")).toBe(true);
  expect(app.shows("id:profile-uid-strip")).toBe(false);
  expect(app.shows("id:profile-tab-roster >> text:我的角色")).toBe(true);
  expect(app.shows("id:profile-tab-roster-count >> text:2")).toBe(true);
  expect(app.shows("id:profile-tab-growth >> text:养成计划")).toBe(true);
  expect(app.shows("id:profile-tab-growth-count >> text:0")).toBe(true);
  expect(app.shows("id:profile-tab-planner >> text:圣遗物预设与配装")).toBe(true);
  expect(app.shows("id:profile-tab-planner-count >> text:1")).toBe(true);
  expect(app.texts()).not.toContain("持有名单");
  expect(app.texts().some((text) => text.includes("已同步 ·"))).toBe(true);
  expect(app.shows("id:profile-proxy-status >> text:代理已连接")).toBe(true);
  expect(app.shows("id:profile-proxy-alert")).toBe(false);
  expect(app.shows("id:roster-search")).toBe(true);
  expect(app.shows("id:roster-filter-weapon")).toBe(true);
  expect(app.shows("id:roster-sort")).toBe(true);
  expect(app.shows("id:roster-search-icon")).toBe(true);
  expect(app.shows("id:roster-search-label >> text:搜索")).toBe(true);
  expect(app.shows("id:roster-weapon-label >> text:武器")).toBe(true);
  expect(app.shows("id:roster-sort-label >> text:排序")).toBe(true);
  expect(app.texts()).toContain("共 2 / 2 名角色 · 点击卡片进入角色详情");

  // Roster toolbar: shared ToolbarCard with 10x14 padding, left/right groups
  // pinned to opposite edges, inline sm controls on one 1920 row.
  expect(PROFILE_ROSTER_SEARCH_MIN_WIDTH).toBe(260);
  expect(PROFILE_ROSTER_SEARCH_MAX_WIDTH).toBe(520);
  expect(PROFILE_ROSTER_WEAPON_WIDTH).toBe(132);
  expect(TOOLBAR_SORT_WIDTH).toBe(148);
  expect(TOOLBAR_CONTROL_HEIGHT).toBe(32);
  expectToolbarCard(app, "roster-toolbar", LIGHT);
  const rosterToolbar = expectToolbarGroups(
    app,
    "roster-toolbar",
    "roster-toolbar-left",
    "roster-toolbar-right",
  );
  const search = expectInlineField(
    app,
    "roster-search-field",
    "roster-search-label",
    "搜索",
    "roster-search-shell",
  );
  const weapon = expectInlineField(
    app,
    "roster-weapon-field",
    "roster-weapon-label",
    "武器",
    "roster-filter-weapon",
  );
  const sort = expectInlineField(
    app,
    "roster-sort-field",
    "roster-sort-label",
    "排序",
    "roster-sort",
  );
  expect(search.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(search.control.width).toBeLessThanOrEqual(PROFILE_ROSTER_SEARCH_MAX_WIDTH + 1.5);
  expect(search.control.width).toBeGreaterThanOrEqual(200);
  expect(weapon.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(Math.abs(weapon.control.width - PROFILE_ROSTER_WEAPON_WIDTH)).toBeLessThanOrEqual(1.5);
  expect(sort.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(Math.abs(sort.control.width - TOOLBAR_SORT_WIDTH)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(centerY(search.control) - centerY(weapon.control))).toBeLessThanOrEqual(1.5);
  expect(Math.abs(centerY(weapon.control) - centerY(sort.control))).toBeLessThanOrEqual(1.5);
  expect(rosterToolbar.card.height).toBeLessThan(60);
  expect(app.shows("id:roster-search-icon")).toBe(true);

  // Pure icon element strip stays on one row below the toolbar card.
  const elementStrip = required(app, "id:roster-element-filter");
  const elementBar = required(app, "id:roster-element-bar");
  expect(elementStrip.y).toBeGreaterThanOrEqual(
    rosterToolbar.card.y + rosterToolbar.card.height - 0.5,
  );
  expect(app.shows("id:roster-element-all >> text:全部")).toBe(true);
  for (const key of ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]) {
    const button = required(app, `id:roster-element-${key}`);
    expect(Math.abs(centerY(button) - centerY(elementBar))).toBeLessThanOrEqual(1.5);
  }
  expect(elementBar.y + elementBar.height).toBeLessThanOrEqual(
    elementStrip.y + elementStrip.height + 0.5,
  );

  // Dark theme repaints the same shared toolbar surface and labels.
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:roster-toolbar")?.backgroundColor?.toLowerCase() ===
      resolvedColor(DARK.card),
    { timeout: 5000 },
  );
  expectToolbarCard(app, "roster-toolbar", DARK);
  expectInlineField(
    app,
    "roster-search-field",
    "roster-search-label",
    "搜索",
    "roster-search-shell",
    DARK,
  );
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:roster-toolbar")?.backgroundColor?.toLowerCase() ===
      resolvedColor(LIGHT.card),
    { timeout: 5000 },
  );
  await app.press("id:roster-sort");
  await app.waitFor("id:roster-sort-talent");
  expect(app.shows("id:roster-sort-talent >> text:天赋总和")).toBe(true);
  await app.press("id:roster-sort-talent");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:roster-sort >> text:天赋总和")).toBe(true);
  for (const key of ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]) {
    expect(app.shows(`id:roster-element-${key}`)).toBe(true);
    expect(app.shows(`id:roster-element-${key} >> text:火`)).toBe(false);
  }
  expect(app.shows("id:roster-element-all >> text:全部")).toBe(true);

  expect(app.shows("id:roster-character-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-level-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-element-icon-Traveler-Anemo")).toBe(true);
  expect(app.layout("id:roster-element-icon-Traveler-Anemo")?.width).toBe(17);
  expect(app.viewStyle("id:roster-element-icon-Traveler-Anemo")?.borderWidths?.[0] ?? 0).toBe(0);
  expect(app.shows("id:roster-weapon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-weapon-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-artifact-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-artifact-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-constellation-Traveler-Anemo >> text:4命")).toBe(true);
  expect(
    app.texts().some((text) => text.includes("精炼3阶 80级")),
  ).toBe(true);
  expect(
    app.texts().some((text) => text.includes("圣遗物套装：")),
  ).toBe(true);
  expect(app.texts()).toContain("天赋：6、7、8");

  await app.type("roster-search", "安柏");
  await app.waitFor("id:roster-character-open-Amber-Pyro");
  expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(false);
  expect(app.texts()).toContain("共 1 / 2 名角色 · 点击卡片进入角色详情");
  await app.clear("roster-search");
  await app.press("id:roster-element-pyro");
  await app.waitFor("id:roster-character-open-Amber-Pyro");
  expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(false);
  await app.press("id:roster-element-all");
  await app.press("id:roster-element-geo");
  await app.waitFor("id:roster-filter-empty");
  expect(app.texts()).toContain("没有符合当前筛选条件的角色");
  await app.press("id:roster-filter-clear");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");

  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail");
  expect(app.shows("id:profile-character-detail-avatar-strip")).toBe(true);
  expect(app.layout("id:detail-avatar-image-1001")?.width).toBe(44);
  expect(app.layout("id:detail-avatar-image-1001")?.height).toBe(44);
  expect(app.shows("id:detail-avatar-dot-1001")).toBe(true);
  expect(app.shows("id:profile-character-detail-gacha")).toBe(true);
  expect(app.layout("id:profile-character-detail-gacha")?.height).toBeGreaterThanOrEqual(500);
  const hero = app.layout("id:profile-character-detail-summary");
  const portrait = app.layout("id:profile-character-detail-gacha");
  expect(hero && portrait).toBeTruthy();
  expect((hero as { height: number }).height).toBeGreaterThanOrEqual(
    (portrait as { height: number }).height + 80,
  );
  expect(app.shows("id:profile-character-detail-foot")).toBe(true);
  expect(app.shows("id:profile-character-detail-element >> text:单手剑 · 5 星")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation >> text:4命")).toBe(true);
  expect(app.shows("id:profile-character-detail-level >> text:Lv.80")).toBe(true);
  expect(
    app.shows("id:profile-character-detail-talents >> text:突破 5 · 天赋 6/7/8"),
  ).toBe(true);
  expect(app.shows("id:profile-character-detail-library-link")).toBe(true);
  expect(app.shows("id:profile-character-detail-library-link >> text:资料库")).toBe(true);
  expect(app.shows("id:profile-character-detail-back")).toBe(true);
  expect(app.shows("id:profile-character-detail-back >> text:全部角色 · 2")).toBe(true);

  expect(app.shows("id:profile-character-detail-weapon")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon >> text:单手剑")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon-icon")).toBe(true);
  expect(app.layout("id:profile-character-detail-weapon-icon")?.width).toBe(68);
  expect(app.layout("id:profile-character-detail-weapon-icon")?.height).toBe(68);
  expect(app.shows("id:profile-character-detail-weapon-attack")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon-refinement-badge >> text:精3")).toBe(true);
  const weaponCard = app.layout("id:profile-character-detail-weapon");
  const weaponIcon = app.layout("id:profile-character-detail-weapon-icon");
  expect(weaponCard && weaponIcon).toBeTruthy();
  expect((weaponIcon as { x: number }).x).toBeGreaterThan(
    (weaponCard as { x: number }).x + (weaponCard as { width: number }).width / 2,
  );

  expect(app.shows("id:profile-character-detail-weapon-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-normalAttack-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-elementalSkill-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-elementalBurst-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-passives")).toBe(true);
  expect(app.shows("id:profile-character-detail-plan-talents")).toBe(true);
  const passives = app.layout("id:profile-character-detail-passives");
  const planTalents = app.layout("id:profile-character-detail-plan-talents");
  expect(passives && planTalents).toBeTruthy();
  expect((passives as { x: number }).x).toBeLessThan((planTalents as { x: number }).x);
  expect(
    app.viewStyle("id:profile-character-detail-talent-normalAttack")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.subtleCellBg));
  expect(
    app.viewStyle("id:profile-character-detail-talent-normalAttack")?.borderWidths?.[0],
  ).toBe(1);
  expect(app.texts()).toContain("普通攻击 Lv.6");
  expect(app.texts()).toContain("元素战技 Lv.7");
  expect(app.texts()).toContain("元素爆发 Lv.8");

  expect(app.shows("id:profile-character-detail-artifact-columns")).toBe(true);
  expect(app.shows("id:profile-character-detail-artifacts >> text:圣遗物")).toBe(true);
  expect(app.shows("id:profile-character-detail-artifact-count >> text:5 / 5")).toBe(true);
  expect(
    app.texts().some((text) =>
      text.includes("未识别的圣遗物 5 件 · 最近抓包快照"),
    ),
  ).toBe(true);
  expect(app.viewStyle("id:profile-character-detail-manage-presets")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );
  expect(app.texts()).toContain("管理预设与穿戴（1）");
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    expect(app.shows(`id:profile-character-detail-artifact-${slot}`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-icon-${slot}`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-level`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-main-stat`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-substats`)).toBe(true);
    expect(
      app.viewStyle(`id:profile-character-detail-artifact-${slot}`)?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expect(app.viewStyle(`id:profile-character-detail-artifact-${slot}`)?.borderWidths?.[0]).toBe(1);
  }
  const slotLayouts = ["flower", "plume", "sands", "goblet", "circlet"].map((slot) => {
    const box = app.layout(`id:profile-character-detail-artifact-${slot}`);
    if (!box) throw new Error(`missing artifact slot ${slot}`);
    return box;
  });
  expect(slotLayouts.every((slot) => Math.abs(slot.y - slotLayouts[0].y) <= 1.5)).toBe(true);
  expect(
    app.shows("id:profile-character-detail-artifact-plume-substat-critRate_-rolls >> text:×3"),
  ).toBe(true);
  expect(app.shows("id:profile-character-detail-artifact-set-effects")).toBe(true);
  expect(
    app.viewStyle("id:profile-character-detail-artifact-set-effects")?.borderWidths?.[0],
  ).toBe(1);

  expect(app.shows("id:profile-character-detail-stats-summary >> text:基础 + 武器 + 圣遗物词条汇总")).toBe(true);
  expect(app.texts()).toContain("生命值上限");
  expect(app.texts()).toContain("暴击率 / 暴击伤害");
  expect(app.shows("id:profile-character-detail-stat-crit-pair")).toBe(true);
  expect(app.shows("id:profile-character-detail-stats-disclaimer")).toBe(false);
  expect(app.texts().some((text) => text.includes("不含组队与武器特效"))).toBe(false);
  expect(app.shows("id:profile-character-detail-constellation-grid")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-1")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-6")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-count >> text:4 / 6")).toBe(true);
  for (const [level, label] of [
    [1, "第一层"],
    [2, "第二层"],
    [3, "第三层"],
    [4, "第四层"],
    [5, "第五层"],
    [6, "第六层"],
  ] as const) {
    expect(app.shows(`id:profile-character-detail-constellation-level-${level} >> text:${label}`)).toBe(true);
  }
  expect(app.viewStyle("id:profile-character-detail-constellation-1")?.opacity).toBe(1);
  const lockedOpacity = app.viewStyle("id:profile-character-detail-constellation-5")?.opacity ?? 0;
  expect(Math.abs(lockedOpacity - 0.65) < 0.01).toBe(true);

  await app.press("id:detail-avatar-1002");
  await app.waitFor("id:profile-character-detail-name >> text:安柏");
  expect(app.shows("id:profile-character-detail-name >> text:安柏")).toBe(true);

  await app.press("id:profile-character-detail-add-plan");
  await app.waitFor("id:profile-growth-editor");
  expect(app.texts()).toContain("安柏的养成计划");
}, 60000);

test("shows growth toolbar, three tabs, inline step bars, grouped summary and 3-to-1 craft popover", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.press("id:profile-tab-growth");
  await app.waitFor("id:profile-growth-panel");
  expect(app.shows("id:growth-toolbar")).toBe(true);
  expect(app.shows("id:growth-tab")).toBe(true);
  expect(app.shows("id:growth-tab-all")).toBe(true);
  expect(app.shows("id:growth-tab-character")).toBe(true);
  expect(app.shows("id:growth-tab-weapon")).toBe(true);
  expect(app.texts()).toContain("全部（0）");
  expect(app.texts()).toContain("角色养成");
  expect(app.texts()).toContain("武器养成");
  expect(app.shows("id:growth-stock-note")).toBe(true);
  expect(app.shows("id:growth-sync-all")).toBe(true);
  expect(app.shows("id:growth-add-object")).toBe(true);
  expectToolbarCard(app, "growth-toolbar", LIGHT);
  const growthToolbar = expectToolbarGroups(
    app,
    "growth-toolbar",
    "growth-toolbar-left",
    "growth-toolbar-actions",
  );
  const growthSync = required(app, "id:growth-sync-all");
  const growthAdd = required(app, "id:growth-add-object");
  expect(growthSync.height).toBe(BUTTON_SM_HEIGHT);
  expect(growthAdd.height).toBe(BUTTON_SM_HEIGHT);
  expect(Math.abs(centerY(growthSync) - centerY(growthAdd))).toBeLessThanOrEqual(1);
  expect(Math.abs(centerY(growthSync) - centerY(required(app, "id:growth-tab")))).toBeLessThanOrEqual(1.5);
  expect(growthToolbar.card.height).toBeLessThan(64);
  expect(app.shows("id:growth-left-column")).toBe(true);
  expect(app.shows("id:growth-right-column")).toBe(true);
  expect(app.shows("id:growth-upgradeable-card")).toBe(true);
  expect(app.shows("id:growth-upgradeable-count")).toBe(true);
  expect(app.texts()).toContain("0 项就绪");
  expect(app.shows("id:growth-upgradeable-open-10000032")).toBe(false);
  expect(app.shows("id:growth-today-card")).toBe(true);
  expect(app.shows("id:growth-summary-card")).toBe(true);
  expect(app.shows("id:growth-summary-only-short")).toBe(true);
  expect(app.shows("id:growth-summary-mora-exp")).toBe(true);
  expect(app.shows("id:growth-summary-other")).toBe(true);
  expect(app.texts()).toContain("摩拉与经验");
  expect(app.texts()).toContain("天赋、突破与周本素材");
  await app.waitFor("id:growth-plan-empty");
  expect(app.texts()).toContain("暂无养成计划");
  expect(app.viewStyle("id:growth-add-object")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.viewStyle("id:growth-plan-empty-add")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );

  await app.press("id:growth-plan-empty-add");
  await app.waitFor("id:growth-picker");
  expect(app.shows("id:growth-picker-kind-character")).toBe(true);
  expect(app.shows("id:growth-picker-kind-weapon")).toBe(true);
  expect(app.shows("text:搜索角色名称")).toBe(true);
  expect(app.shows("text:搜索角色名称或 ID")).toBe(false);
  await app.type("growth-search", "不存在的对象zzz");
  await app.waitFor("id:growth-picker-empty");
  expect(app.shows("id:growth-picker-empty >> text:清除搜索")).toBe(true);
  await app.press("id:growth-picker-kind-weapon");
  await app.waitFor("id:weapon-growth-search");
  expect(app.shows("text:搜索武器名称")).toBe(true);
  expect(app.shows("text:搜索武器名称或 ID")).toBe(false);
  await app.type("weapon-growth-search", "无锋剑");
  await app.waitFor("id:weapon-growth-search-icon-11101");
  expect(app.shows("id:weapon-growth-search-icon-11101")).toBe(true);
  await app.press("id:growth-picker-kind-character");
  await app.waitFor("id:growth-search");
  await app.clear("growth-search");

  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-icon-10000021");
  expect(app.shows("id:growth-search-icon-10000021")).toBe(true);
  const singleCandidate = app.layout("id:growth-search-item-10000021");
  const pickerCard = app.layout("id:growth-picker");
  expect(singleCandidate && pickerCard).toBeTruthy();
  expect((singleCandidate as { width: number }).width).toBeLessThan(360);
  expect((singleCandidate as { width: number }).width).toBeGreaterThanOrEqual(180);
  expect((singleCandidate as { width: number }).width).toBeLessThan(
    (pickerCard as { width: number }).width - 400,
  );
  await app.press("id:growth-search-item-10000021");
  await app.waitFor("id:profile-growth-editor");
  await app.waitFor("id:growth-picker", { state: "gone" });
  expect(app.shows("id:growth-plan-growth-10000021-steps")).toBe(false);
  expect(app.shows("id:growth-target-level-field")).toBe(true);
  expect(app.viewStyle("id:growth-add-object")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.viewStyle("id:growth-save")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );
  expect(app.shows("id:growth-sync-roster-row")).toBe(true);
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "40");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "2");
  await app.waitFor("id:growth-material-104112-craft");
  expect(app.shows("id:growth-material-104112-craft >> text:合")).toBe(true);
  expect(app.texts().some((text) => text.includes("合成后足够"))).toBe(true);
  await app.press("id:growth-material-104112-trigger");
  await app.waitFor("id:growth-craft-popover");
  expect(
    app.texts().some((text) => text.includes("合成 ×9 → ×3") && text.includes("合成后已足够")),
  ).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:growth-craft-popover", { state: "gone" });

  await app.press("id:growth-save");
  await app.waitFor("id:growth-plan-growth-10000021");
  expect(app.texts()).toContain("全部（1）");
  expect(app.shows("id:growth-plan-growth-10000021-steps")).toBe(true);
  for (const step of ["level", "normal", "skill", "burst"]) {
    expect(app.shows(`id:growth-plan-growth-10000021-step-${step}`)).toBe(true);
    expect(
      app.shows(`id:growth-plan-growth-10000021-step-${step}-minus`),
    ).toBe(true);
    expect(
      app.shows(`id:growth-plan-growth-10000021-step-${step}-plus`),
    ).toBe(true);
  }
  expect(app.shows("id:growth-plan-growth-10000021-material-craft-104112")).toBe(true);
  expect(app.shows("id:growth-plan-growth-10000021-material-status-104112")).toBe(true);
  expect(app.texts()).toContain("合成后足够");
  expect(app.shows("id:growth-summary-craft-104112")).toBe(true);
  expect(app.shows("id:growth-summary-mora-exp-grid")).toBe(true);
  expect(app.shows("id:growth-summary-other-grid")).toBe(true);
  expect(app.texts().some((text) => text === "已齐")).toBe(true);
  expect(
    app.texts().some(
      (text) => text.startsWith("缺 ") || text.startsWith("需求 "),
    ),
  ).toBe(true);
  await app.press("id:growth-summary-104112-trigger");
  await app.waitFor("id:growth-craft-popover");
  expect(app.shows("id:growth-craft-conversion")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:growth-craft-popover", { state: "gone" });

  await app.press("id:growth-plan-growth-10000021-step-level-minus");
  await app.waitFor("id:profile-growth-editor");
  expect(app.value("growth-target-level")).toBe("30");
  await app.press("id:growth-close-editor");
  await app.waitFor("id:profile-growth-editor", { state: "gone" });
}, 60000);

test("renders ready upgrades as chevron rows and filters character and weapon tabs", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.press("id:profile-tab-growth");
  await app.waitFor("id:growth-toolbar");
  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-icon-10000021");
  await app.press("id:growth-search-item-10000021");
  await app.waitFor("id:profile-growth-editor");
  await app.press("id:growth-save");
  await app.waitFor("id:growth-plan-growth-10000021");
  expect(app.texts()).toContain("全部（1）");
  expect(app.shows("id:growth-plan-growth-10000021-ready")).toBe(true);
  await app.waitFor("id:growth-upgradeable-character-10000021");
  expect(app.shows("id:growth-upgradeable-chevron-10000021")).toBe(true);
  expect(app.shows("id:growth-upgradeable-open-10000021")).toBe(false);
  expect(app.texts()).toContain("1 项就绪");
  await app.press("id:growth-upgradeable-character-10000021");
  await app.waitFor("id:profile-growth-editor");

  await app.press("id:growth-close-editor");
  await app.waitFor("id:profile-growth-editor", { state: "gone" });
  await app.press("id:growth-tab-weapon");
  await app.waitFor("id:growth-plan-empty");
  expect(app.texts()).toContain("暂无武器养成计划");
  expect(app.shows("id:growth-plan-growth-10000021")).toBe(false);
  await app.press("id:growth-tab-character");
  await app.waitFor("id:growth-plan-growth-10000021");
  await app.press("id:growth-tab-all");
  await app.waitFor("id:growth-plan-growth-10000021");
}, 60000);

test("syncs all saved character plans from my characters", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail-add-plan");
  await app.press("id:profile-character-detail-add-plan");
  await app.waitFor("id:profile-growth-editor");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "90");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "6");
  await app.clear("growth-target-normal");
  await app.type("growth-target-normal", "9");
  await app.clear("growth-target-skill");
  await app.type("growth-target-skill", "9");
  await app.clear("growth-target-burst");
  await app.type("growth-target-burst", "9");
  await app.press("id:growth-save");
  await app.waitFor("id:growth-plan-growth-traveler-704");
  await app.press("id:growth-sync-all");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("已同步 1 个角色计划")),
    { timeout: 12000 },
  );
  await app.press("id:growth-plan-growth-traveler-704-open");
  await app.waitFor("id:profile-growth-editor");
  expect(app.value("growth-current-level")).toBe("80");
  expect(app.value("growth-current-phase")).toBe("5");
  expect(app.value("growth-current-normal")).toBe("6");
  expect(app.value("growth-current-skill")).toBe("7");
  expect(app.value("growth-current-burst")).toBe("8");
}, 60000);

test("keeps presets wear panel, slot checklist, collapsed automation rules and split editor", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.press("id:profile-tab-planner");
  await app.waitFor("id:profile-planner-panel");
  expect(app.texts()).toContain("预设与穿戴");
  expect(app.texts()).toContain("多角色配装优化");
  expect(app.texts()).toContain("霜尘规划");
  await app.waitFor("id:profile-character-detail-presets");
  expect(app.shows("id:preset-character-strip")).toBe(true);
  expect(app.shows("id:preset-character-filter-all")).toBe(true);
  expect(app.shows("id:preset-character-filter-1001")).toBe(true);
  expectFilterChip(app, "preset-character-filter-all", "全部角色", true, LIGHT);
  expectFilterChip(app, "preset-character-filter-1001", "旅行者", false, LIGHT);
  const presetSection = required(app, "id:planner-section");
  const presetChars = required(app, "id:preset-characters-card");
  expect(Math.abs(centerY(presetSection) - centerY(presetChars))).toBeLessThanOrEqual(1.5);
  expect(presetChars.x).toBeGreaterThanOrEqual(presetSection.x + presetSection.width - 0.5);
  expect(app.shows("id:profile-character-detail-preset-create")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-create >> text:新建预设")).toBe(true);
  expect(required(app, "id:profile-character-detail-preset-create").height).toBe(BUTTON_SM_HEIGHT);
  // Dark theme keeps the shared `.chip` tint on the preset filter strip.
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:preset-character-filter-all")?.backgroundColor?.toLowerCase() ===
      resolvedColor(DARK.navActiveBg),
    { timeout: 5000 },
  );
  expectFilterChip(app, "preset-character-filter-all", "全部角色", true, DARK);
  expectFilterChip(app, "preset-character-filter-1001", "旅行者", false, DARK);
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:preset-character-filter-all")?.backgroundColor?.toLowerCase() ===
      resolvedColor(LIGHT.navActiveBg),
    { timeout: 5000 },
  );
  expect(app.shows("id:preset-list-card")).toBe(true);
  expect(app.shows("id:preset-list-title")).toBe(true);
  expect(app.texts()).toContain("圣遗物预设列表");
  expect(app.shows("id:preset-list-count >> text:1 套")).toBe(true);
  expect(app.shows("id:profile-preset-list-item-1-name >> text:混合配装")).toBe(true);
  expect(app.shows("id:profile-preset-list-status-1 >> text:异常")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-name >> text:混合配装")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table-header-slot >> text:部位图")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table-header-artifact >> text:绑定圣遗物")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table-header-mainStat >> text:主词条")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table-header-owner >> text:当前归属")).toBe(true);
  expect(app.shows("id:profile-preset-slot-table-header-status >> text:校验状态")).toBe(true);
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    expect(app.shows(`id:profile-preset-slot-row-${slot}`)).toBe(true);
    expect(app.shows(`id:profile-preset-slot-icon-${slot}`)).toBe(true);
  }
  expect(app.shows("id:profile-preset-slot-status-flower >> text:从安柏转移")).toBe(true);
  expect(app.shows("id:profile-preset-slot-status-plume >> text:就绪")).toBe(true);
  expect(app.shows("id:profile-preset-slot-status-sands >> text:实例缺失")).toBe(true);
  expect(app.shows("id:profile-preset-slot-status-goblet >> text:指纹不符")).toBe(true);
  expect(app.shows("id:profile-preset-slot-status-circlet >> text:就绪")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-actions")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-edit >> text:编辑预设")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-delete >> text:删除")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-wear >> text:一键穿戴")).toBe(true);
  const presetWear = app.layout("id:profile-character-detail-preset-0-wear");
  const presetEdit = app.layout("id:profile-character-detail-preset-0-edit");
  expect(presetWear && presetEdit).toBeTruthy();
  expect(
    Math.abs((presetWear as { y: number }).y - (presetEdit as { y: number }).y),
  ).toBeLessThanOrEqual(1.5);
  expect(app.shows("id:profile-character-detail-preset-0-auto-panel")).toBe(false);
  expect(app.shows("id:profile-character-detail-preset-0-auto-config")).toBe(true);
  expect(
    app.shows("id:profile-character-detail-preset-0-automation >> text:未开启"),
  ).toBe(true);
  expect(
    app.shows(
      "id:profile-character-detail-preset-0-auto-summary >> text:场景：不限制",
    ),
  ).toBe(true);
  expect(
    app.shows(
      "id:profile-character-detail-preset-0-auto-summary >> text:队伍：不限制",
    ),
  ).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-0-auto-global-hint")).toBe(true);
  await app.press("id:profile-character-detail-preset-0-auto-config");
  await app.waitFor("id:profile-character-detail-preset-0-auto-panel");
  expect(app.shows("id:profile-character-detail-preset-0-auto-global-link")).toBe(true);

  await app.press("id:profile-character-detail-preset-create");
  await app.waitFor("id:profile-preset-editor");
  expect(app.shows("id:profile-preset-editor-split")).toBe(true);
  expect(app.shows("id:profile-preset-editor-slots")).toBe(true);
  expect(app.shows("id:profile-preset-editor-candidates")).toBe(true);
  expect(app.shows("id:profile-preset-editor-candidates-empty")).toBe(false);
  expect(app.shows("id:profile-preset-editor-slot-flower-icon")).toBe(true);
  expect(app.shows("id:profile-preset-picker")).toBe(true);
  expect(app.shows("id:profile-preset-picker-title >> text:仓库候选：生之花")).toBe(true);
  expect(app.layout("id:profile-preset-picker-artifact-0-icon")?.width).toBe(48);
  await app.press("id:profile-preset-editor-clear-flower");
  await app.press("id:profile-preset-picker-close");
  await app.waitFor("id:profile-preset-editor-candidates-empty");
  await app.press("id:profile-preset-editor-warehouse-flower");
  await app.waitFor("id:profile-preset-picker");
  expect(app.shows("id:profile-preset-editor-candidates")).toBe(true);
}, 60000);

test("renders high-contrast ability icon badges in light and dark themes", async () => {
  // Token-level WCAG contrast: white line-art icons on the ability badge.
  const white = `#${"ff".repeat(3)}`;
  expect(LIGHT.abilityIconInk.toLowerCase()).toBe(white);
  expect(DARK.abilityIconInk.toLowerCase()).toBe(white);
  expect(contrastRatio(LIGHT.abilityIconInk, LIGHT.abilityIconBg)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(DARK.abilityIconInk, DARK.abilityIconBg)).toBeGreaterThanOrEqual(10);
  // Locked constellations apply opacity 0.65 to the whole tile; the badge
  // must stay legible against the surrounding card after compositing.
  const lockedLightInk = blend(LIGHT.abilityIconInk, LIGHT.card, 0.65);
  const lockedLightBg = blend(LIGHT.abilityIconBg, LIGHT.card, 0.65);
  expect(contrastRatio(lockedLightInk, lockedLightBg)).toBeGreaterThanOrEqual(4.5);
  const lockedDarkInk = blend(DARK.abilityIconInk, DARK.card, 0.65);
  const lockedDarkBg = blend(DARK.abilityIconBg, DARK.card, 0.65);
  expect(contrastRatio(lockedDarkInk, lockedDarkBg)).toBeGreaterThanOrEqual(4.5);

  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail");

  const abilityIcons = [
    "profile-character-detail-talent-normalAttack-icon",
    "profile-character-detail-talent-elementalSkill-icon",
    "profile-character-detail-talent-elementalBurst-icon",
    "profile-character-detail-passive-0-icon",
    "profile-character-detail-constellation-icon-1",
    "profile-character-detail-constellation-icon-5",
  ];
  for (const id of abilityIcons) {
    expect(app.shows(`id:${id}`)).toBe(true);
    expect(app.viewStyle(`id:${id}`)?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.abilityIconBg),
    );
    expect(app.viewStyle(`id:${id}`)?.borderColors?.[0]?.toLowerCase()).toBe(
      resolvedColor(LIGHT.abilityIconBorder),
    );
  }
  const lockedOpacity =
    app.viewStyle("id:profile-character-detail-constellation-5")?.opacity ?? 0;
  expect(Math.abs(lockedOpacity - 0.65) < 0.01).toBe(true);

  // Non-ability icons keep their rarity-tinted slots.
  expect(
    app.viewStyle("id:profile-character-detail-weapon-icon")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.rarityIconOneBg));
  expect(
    app.viewStyle("id:profile-character-detail-artifact-icon-flower")?.backgroundColor?.toLowerCase(),
  ).not.toBe(resolvedColor(LIGHT.abilityIconBg));

  // Theme switches repaint the same badge immediately with dark tokens.
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:profile-character-detail-talent-normalAttack-icon")?.backgroundColor?.toLowerCase() ===
      resolvedColor(DARK.abilityIconBg),
    { timeout: 5000 },
  );
  for (const id of abilityIcons) {
    expect(app.viewStyle(`id:${id}`)?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(DARK.abilityIconBg),
    );
    expect(app.viewStyle(`id:${id}`)?.borderColors?.[0]?.toLowerCase()).toBe(
      resolvedColor(DARK.abilityIconBorder),
    );
  }
  expect(
    app.viewStyle("id:profile-character-detail-weapon-icon")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(DARK.rarityIconOneBg));
}, 60000);
