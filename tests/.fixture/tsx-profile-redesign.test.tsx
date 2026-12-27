import { expect, open, test } from "nsh/test";

test("redesigns my characters roster with search, pure element icons and rich detail rows", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-header-actions")).toBe(true);
  expect(app.shows("id:profile-uid-strip")).toBe(false);
  expect(app.texts()).toContain("我的角色");
  expect(app.texts()).toContain("养成计划");
  expect(app.texts()).toContain("圣遗物预设与配装");
  expect(app.texts()).not.toContain("持有名单");
  expect(app.shows("id:roster-search")).toBe(true);
  expect(app.shows("id:roster-filter-weapon")).toBe(true);
  expect(app.shows("id:roster-sort")).toBe(true);
  for (const key of ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]) {
    expect(app.shows(`id:roster-element-${key}`)).toBe(true);
    expect(app.shows(`id:roster-element-${key} >> text:火`)).toBe(false);
  }
  expect(app.shows("id:roster-element-all >> text:全部")).toBe(true);

  expect(app.shows("id:roster-character-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-level-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-element-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-weapon-icon-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:roster-artifact-icon-Traveler-Anemo")).toBe(true);

  await app.type("roster-search", "安柏");
  await app.waitFor("id:roster-character-open-Amber-Pyro");
  expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(false);
  await app.clear("roster-search");
  await app.press("id:roster-element-pyro");
  await app.waitFor("id:roster-character-open-Amber-Pyro");
  expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(false);
  await app.press("id:roster-element-all");

  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail");
  expect(app.shows("id:profile-character-detail-avatar-strip")).toBe(true);
  expect(app.shows("id:profile-character-detail-gacha")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-weapon-attack")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-normalAttack-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-elementalSkill-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-talent-elementalBurst-icon")).toBe(true);
  expect(app.shows("id:profile-character-detail-passives")).toBe(true);
  expect(app.shows("id:profile-character-detail-artifact-columns")).toBe(true);
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    expect(app.shows(`id:profile-character-detail-artifact-${slot}`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-icon-${slot}`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-level`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-main-stat`)).toBe(true);
    expect(app.shows(`id:profile-character-detail-artifact-${slot}-substats`)).toBe(true);
  }
  expect(app.shows("id:profile-character-detail-artifact-set-effects")).toBe(true);
  expect(
    app.texts().some((text) =>
      text.includes("基础 + 武器 + 圣遗物词条静态汇总，不含组队与武器特效等战斗临时加成"),
    ),
  ).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-grid")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-1")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-6")).toBe(true);

  await app.press("id:detail-avatar-1002");
  await app.waitFor("id:profile-character-detail-name >> text:安柏");
  expect(app.shows("id:profile-character-detail-name >> text:安柏")).toBe(true);

  await app.press("id:profile-character-detail-add-plan");
  await app.waitFor("id:profile-growth-editor");
  expect(app.texts()).toContain("安柏的养成计划");
}, 60000);

test("shows growth dashboard columns, 3-to-1 craft badges and conversion popover", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.press("id:profile-tab-growth");
  await app.waitFor("id:profile-growth-panel");
  expect(app.shows("id:growth-left-column")).toBe(true);
  expect(app.shows("id:growth-right-column")).toBe(true);
  expect(app.shows("id:growth-upgradeable-card")).toBe(true);
  expect(app.shows("id:growth-today-card")).toBe(true);
  expect(app.shows("id:growth-summary-card")).toBe(true);
  expect(app.shows("id:growth-summary-only-short")).toBe(true);

  await app.press("武器养成计划");
  await app.waitFor("id:weapon-growth-search");
  await app.type("weapon-growth-search", "无锋剑");
  await app.waitFor("id:weapon-growth-search-icon-11101");
  expect(app.shows("id:weapon-growth-search-icon-11101")).toBe(true);
  await app.press("角色养成计划");
  await app.waitFor("id:growth-search");

  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-icon-10000021");
  expect(app.shows("id:growth-search-icon-10000021")).toBe(true);
  await app.press("id:growth-search-item-10000021");
  await app.waitFor("id:profile-growth-editor");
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
  expect(app.shows("id:growth-plan-growth-10000021-material-craft-104112")).toBe(true);
  expect(app.shows("id:growth-summary-craft-104112")).toBe(true);
  await app.press("id:growth-summary-104112-trigger");
  await app.waitFor("id:growth-craft-popover");
  expect(app.shows("id:growth-craft-conversion")).toBe(true);
  await app.keyboard.press("escape");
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
  expect(app.shows("id:profile-character-detail-preset-create")).toBe(true);
  expect(app.shows("id:profile-character-detail-preset-create >> text:新建预设")).toBe(true);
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
