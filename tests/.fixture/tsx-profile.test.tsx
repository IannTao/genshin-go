import { expect, test } from "nsh/test";
import { LIGHT, rarityIconColors } from "../../ui/design/tokens";
import {
  openProfileApp,
  openProfilePage,
  pressWhenReady,
  waitForBackground,
  waitForGone,
  waitForText,
} from "./ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof openProfileApp>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function expectText(app: TestApp, testId: string, text: string) {
  expect(app.shows(`id:${testId} >> text:${text}`)).toBe(true);
}

test(
  "drives TSX roster detail, artifact presets, editor validation, wear receipts and persistence",
  async () => {
    const app = await openProfileApp({
      width: 1200,
      height: 1100,
      colorScheme: "light",
    });
    await openProfilePage(app);
    await app.waitFor("id:roster-character-open-Traveler-Anemo", {
      timeout: 12000,
    });
    expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
    expect(app.shows("id:profile-roster-panel")).toBe(true);
    expect(app.texts()).toContain("UID 123450991");
    expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(true);
    expect(app.shows("id:roster-character-open-Amber-Pyro")).toBe(true);
    expect(app.shows("id:profile-header-actions")).toBe(true);
    expect(app.shows("id:roster-search")).toBe(true);
    expect(app.shows("id:roster-element-all")).toBe(true);
    expect(app.shows("id:roster-element-pyro")).toBe(true);
    expect(app.texts()).not.toContain("持有名单");
    expect(
      app.viewStyle("id:roster-character-open-Traveler-Anemo")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.card));
    await app.waitFor("id:roster-character-icon-Traveler-Anemo-image", {
      timeout: 12000,
    });
    await app.waitFor("id:roster-character-icon-Amber-Pyro-image", {
      timeout: 12000,
    });
    expect(app.shows("id:roster-character-icon-Traveler-Anemo-placeholder")).toBe(false);
    expect(app.shows("id:roster-character-icon-Amber-Pyro-placeholder")).toBe(false);
    expect(
      app.viewStyle("id:roster-character-icon-Traveler-Anemo")
        ?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 5).background));
    expect(
      app.viewStyle("id:roster-character-icon-Amber-Pyro")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 4).background));

    await pressWhenReady(app, "id:roster-character-open-Traveler-Anemo");
    await app.waitFor("id:profile-character-detail-name >> text:空", {
      timeout: 12000,
    });
    expect(app.shows("id:profile-character-detail")).toBe(true);
    expect(app.shows("id:profile-character-detail-name >> text:空")).toBe(true);
    expect(app.shows("id:profile-character-detail-avatar-strip")).toBe(true);
    expectText(app, "profile-character-detail-element", "单手剑 · 5 星");
    expectText(app, "profile-character-detail-level", "Lv.80");
    expectText(app, "profile-character-detail-constellation", "4命");
    expectText(app, "profile-character-detail-talents", "突破 5 · 天赋 6/7/8");
    expectText(app, "profile-character-detail-library-link", "资料库");
    expect(app.shows("id:profile-character-detail-artifact-count >> text:5 / 5")).toBe(true);
    expect(app.texts()).toContain("管理预设与穿戴（1）");
    expectText(app, "profile-character-detail-artifact-flower", "未识别的圣遗物");
    expectText(app, "profile-character-detail-artifact-flower-main-stat", "生命值");
    expect(app.shows("id:profile-character-detail-artifact-plume")).toBe(true);
    expect(app.shows("id:profile-character-detail-artifact-icon-flower")).toBe(true);
    // The seeded AlphaSet is intentionally not part of the encyclopedia, so
    // only this unresolved artifact keeps a rarity-tinted placeholder.
    expect(app.shows("id:profile-character-detail-artifact-icon-flower-image")).toBe(false);
    expect(
      app
        .viewStyle("id:profile-character-detail-artifact-icon-flower-placeholder")
        ?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 5).background));
    expect(app.shows("id:profile-character-detail-stats-card")).toBe(true);
    expect(app.shows("id:profile-character-detail-constellation-grid")).toBe(true);
    expect(app.shows("id:profile-character-detail-manage-presets")).toBe(true);
    expect(app.viewStyle("id:profile-character-detail-summary")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(
      app.viewStyle("id:profile-character-detail-artifact-flower")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expect(app.viewStyle("id:profile-character-detail-artifact-flower")?.borderWidths?.[0]).toBe(1);
    expect(app.shows("id:profile-character-detail-artifact-empty")).toBe(false);

    await app.press("id:profile-character-detail-manage-presets");
    await app.waitFor("id:preset-selected-wear", { timeout: 12000 });
    await app.waitFor("id:profile-character-detail-preset-0-name >> text:混合配装");
    expect(app.shows("id:profile-character-detail-presets")).toBe(true);
    expect(app.shows("id:preset-list-card")).toBe(true);
    expect(app.shows("id:profile-preset-list-item-1-name >> text:混合配装")).toBe(true);
    expectText(app, "profile-character-detail-preset-0-name", "混合配装");
    expect(app.shows("id:profile-preset-slot-table")).toBe(true);
    expectText(app, "profile-preset-slot-table-header-slot", "部位图");
    expectText(app, "profile-preset-slot-table-header-artifact", "绑定圣遗物");
    expectText(app, "profile-preset-slot-table-header-mainStat", "主词条");
    expectText(app, "profile-preset-slot-table-header-owner", "当前归属");
    expectText(app, "profile-preset-slot-table-header-status", "校验状态");
    for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
      expect(app.shows(`id:profile-preset-slot-row-${slot}`)).toBe(true);
      expect(app.shows(`id:profile-preset-slot-icon-${slot}`)).toBe(true);
    }
    expectText(app, "profile-preset-slot-set-flower", "未识别的圣遗物");
    expectText(app, "profile-preset-slot-main-flower", "生命值");
    expectText(app, "profile-preset-slot-owner-flower", "安柏");
    expectText(app, "profile-preset-slot-status-flower", "从安柏转移");
    expectText(app, "profile-preset-slot-status-sands", "实例缺失");
    expectText(app, "profile-preset-slot-status-goblet", "指纹不符");
    expect(app.shows("id:profile-character-detail-preset-create")).toBe(true);
    expect(app.shows("id:profile-preset-error")).toBe(false);
    expect(app.shows("id:profile-character-detail-preset-readonly")).toBe(false);
    expect(app.viewStyle("id:profile-character-detail-preset-0")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );

    await app.press("id:profile-character-detail-preset-create");
    await app.waitFor("id:profile-preset-editor", { timeout: 12000 });
    await app.waitFor("id:profile-preset-editor-name-field >> label:预设名称");
    expectText(app, "profile-preset-editor", "新建圣遗物预设 · 旅行者");
    expect(app.viewStyle("id:profile-preset-editor")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(
      app.viewStyle("id:profile-preset-editor-candidates")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expectText(app, "profile-preset-editor-name-label", "预设名称");
    expect(app.shows("id:profile-preset-editor-name-field >> label:预设名称")).toBe(true);
    expect(app.shows("id:profile-preset-editor-candidates-empty")).toBe(false);
    expect(app.shows("id:profile-preset-picker-title >> text:仓库候选：生之花")).toBe(true);
    await app.type("profile-preset-editor-name", "测试配装");
    await app.press("id:profile-preset-editor-save");
    await app.waitUntil(() =>
      app.texts().some((text) => text.includes("至少需要绑定一件圣遗物")),
    );

    await app.press("id:profile-preset-editor-current-flower");
    await app.waitFor(
      "id:profile-preset-editor-slot-flower-selected >> text:生命值 · 归属：旅行者",
    );
    expectText(
      app,
      "profile-preset-editor-slot-flower-summary",
      "生之花 · 未识别的圣遗物",
    );
    await app.press("id:profile-preset-editor-clear-flower");
    await app.waitFor(
      "id:profile-preset-editor-slot-flower-summary >> text:生之花 · 空位",
      { timeout: 12000 },
    );
    expectText(
      app,
      "profile-preset-editor-slot-flower-summary",
      "生之花 · 空位",
    );
    expectText(
      app,
      "profile-preset-editor-slot-flower-selected",
      "未绑定圣遗物",
    );
    await app.press("id:profile-preset-editor-warehouse-flower");
    await app.waitFor("id:profile-preset-picker-title >> text:仓库候选：生之花", {
      timeout: 12000,
    });
    await app.waitFor(
      "id:profile-preset-picker-artifact-0-summary >> text:未识别的圣遗物 · +20 · 主词条：生命值",
    );
    expectText(
      app,
      "profile-preset-picker-artifact-0-summary",
      "未识别的圣遗物 · +20 · 主词条：生命值",
    );
    expectText(
      app,
      "profile-preset-picker-artifact-0-substats",
      "副词条：暴击率 +6.6",
    );
    await app.press("id:profile-preset-picker-sort");
    await app.waitFor(
      "id:profile-preset-picker-artifact-0-summary >> text:未识别的圣遗物 · +4 · 主词条：生命值",
      { timeout: 12000 },
    );
    await pressWhenReady(app, "id:profile-preset-picker-filter-0");
    await app.waitUntil(
      () => !app.shows("id:profile-preset-picker-artifact-1-summary"),
      { timeout: 12000 },
    );
    await app.waitFor("id:profile-preset-picker-artifact-0-select");
    expect(app.shows("id:profile-preset-picker-artifact-1-summary")).toBe(false);
    await app.press("id:profile-preset-picker-artifact-0-select");
    await waitForGone(app, "id:profile-preset-picker");
    expect(app.shows("id:profile-preset-picker")).toBe(false);
    await app.waitFor(
      "id:profile-preset-editor-slot-flower-selected >> text:生命值 · 归属：旅行者",
      { timeout: 12000 },
    );
    expectText(
      app,
      "profile-preset-editor-slot-flower-summary",
      "生之花 · 未识别的圣遗物",
    );
    await app.press("id:profile-preset-editor-save");
    await waitForGone(app, "id:profile-preset-editor");
    expect(app.shows("id:profile-preset-editor")).toBe(false);
    await app.waitFor("id:profile-character-detail-preset-1-name >> text:测试配装", {
      timeout: 12000,
    });
    expect(app.shows("id:profile-preset-list-item-1-name >> text:混合配装")).toBe(true);
    expect(app.shows("id:profile-preset-list-item-2-name >> text:测试配装")).toBe(true);

    await app.press("id:profile-character-detail-preset-1-edit");
    await app.clear("profile-preset-editor-name");
    await app.type("profile-preset-editor-name", "重命名配装");
    await app.press("id:profile-preset-editor-save");
    await app.waitFor(
      "id:profile-character-detail-preset-1-name >> text:重命名配装",
    );

    await app.press("id:profile-character-detail-preset-1-delete");
    await app.waitFor("id:profile-preset-delete-dialog", { timeout: 12000 });
    expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);
    expectText(app, "profile-preset-delete-body", "UID 123450991 · 角色 旅行者 · 预设「重命名配装」。删除后无法恢复，该角色的其他预设与圣遗物仓库记录会保留。");
    await app.press("id:profile-preset-delete-cancel");
    await waitForGone(app, "id:profile-preset-delete-dialog");
    expect(app.shows("id:profile-preset-delete-dialog")).toBe(false);
    expectText(app, "profile-character-detail-preset-1-name", "重命名配装");
    await app.press("id:profile-character-detail-preset-1-delete");
    await pressWhenReady(app, "id:profile-preset-delete-confirm");
    await app.waitFor(
      "id:profile-character-detail-preset-0-name >> text:混合配装",
    );
    expect(app.shows("id:profile-preset-list-item-2-name")).toBe(false);
    expect(app.shows("id:preset-list-count >> text:1 套")).toBe(true);

    await app.press("id:profile-character-detail-preset-0-auto-config");
    await app.waitFor("id:profile-character-detail-preset-0-auto-panel", {
      timeout: 12000,
    });
    expect(app.shows("id:profile-character-detail-preset-0-auto-panel")).toBe(true);
    expect(
      app.viewStyle("id:profile-character-detail-preset-0-auto-panel")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    await app.press("id:profile-character-detail-preset-0-auto-toggle");
    await app.waitFor(
      "id:profile-character-detail-preset-0-automation >> text:已开启",
    );
    expectText(app, "profile-character-detail-preset-0-scene-input-label", "场景编号");
    expect(
      app.shows("id:profile-character-detail-preset-0-scene-input-field >> label:手动输入场景编号"),
    ).toBe(true);
    await app.press("id:profile-character-detail-preset-0-scene-add-current");
    await app.waitFor(
      "id:profile-character-detail-preset-0-auto-scenes >> text:场景：2001",
    );
    await app.press("id:profile-character-detail-preset-0-team-member-0");
    await app.waitFor(
      "id:profile-character-detail-preset-0-auto-team >> text:队伍：旅行者 + 安柏",
    );

    expect(app.shows("id:profile-character-detail-preset-0-actions")).toBe(true);
    expect(
      app.viewStyle("id:profile-character-detail-preset-0-wear")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.primaryBg));
    await app.press("id:profile-character-detail-preset-0-wear");
    await app.waitFor("id:profile-character-detail-preset-0-wear-picker", {
      timeout: 12000,
    });
    const wearBox = app.layout("id:profile-character-detail-preset-0-wear");
    const editBox = app.layout("id:profile-character-detail-preset-0-edit");
    expect(wearBox && editBox).toBeTruthy();
    expect(Math.abs((wearBox as { y: number }).y - (editBox as { y: number }).y)).toBeLessThanOrEqual(1.5);
    expect(app.shows("id:profile-character-detail-preset-0-wear-picker")).toBe(true);
    expect(
      app.viewStyle("id:profile-character-detail-preset-0-wear-picker")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expectText(
      app,
      "profile-character-detail-preset-0-wear-picker-title",
      "选择穿戴游戏角色",
    );
    await pressWhenReady(app, "id:profile-character-detail-preset-0-wear-confirm");
    await app.waitFor("id:profile-preset-wear-dialog", { timeout: 12000 });
    expect(
      app.texts().some((text) => text.includes("目标角色：旅行者")),
    ).toBe(true);
    expect(
      app.texts().some((text) => text.includes("将从其他角色拆下：安柏")),
    ).toBe(true);
    expect(app.shows("id:profile-preset-wear-dialog-body")).toBe(true);
    expect(
      app.texts().some((text) => text.startsWith("生之花：") && text.includes(" +20 ")),
    ).toBe(true);
    expect(
      app.texts().some((text) => text.startsWith("死之羽：") && text.includes(" +20 ")),
    ).toBe(true);
    await app.press("id:profile-preset-wear-dialog-confirm");
    await app.waitFor(
      "id:profile-character-detail-preset-0-result >> text:上次穿戴：部分装备",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-slot-flower",
      "生之花：已装备",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-slot-plume",
      "死之羽：已装备",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-slot-sands",
      "时之沙：缺失：代理仓库中找不到该实例",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-slot-goblet",
      "空之杯：指纹不符：实例已发生变化",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-slot-circlet",
      "理之冠：游戏拒绝写入该实例",
    );
    expectText(
      app,
      "profile-character-detail-preset-0-result-affected",
      "受影响角色：安柏",
    );
    await app.press("id:profile-tab-roster");
    await app.waitFor("id:profile-character-detail-refreshed-flower");
    expectText(
      app,
      "profile-character-detail-refreshed-flower",
      "生之花 · 已装备",
    );

    await app.press("id:profile-character-detail-back");
    await app.waitFor("id:profile-roster-panel", { timeout: 12000 });
    await app.waitFor("id:roster-character-open-Amber-Pyro");
    expect(app.shows("id:profile-roster-panel")).toBe(true);
    expect(app.shows("id:roster-character-open-Amber-Pyro")).toBe(true);
  },
  60000,
);

test(
  "plans artifact builds, edits targets, runs the optimizer and saves offline presets",
  async () => {
    const app = await openProfileApp({
      width: 1440,
      height: 1200,
      colorScheme: "light",
    });
    await openProfilePage(app);
    await app.waitFor("id:profile-tab-planner", { timeout: 12000 });
    expect(app.shows("id:profile-tab-planner")).toBe(true);
    await app.press("id:profile-tab-planner");
    await app.waitFor("id:profile-planner-panel", { timeout: 12000 });
    await app.waitFor("id:preset-characters-card", { timeout: 12000 });
    expect(app.shows("id:preset-wear-section")).toBe(true);
    await app.press("id:planner-section-optimize");
    await app.waitFor("id:planner-targets-section");
    expect(app.shows("id:preset-wear-section")).toBe(false);
    expect(app.shows("id:preset-characters-card")).toBe(false);
    expect(app.texts()).not.toContain("选择角色");
    expect(app.shows("id:planner-toolbar")).toBe(true);
    expect(app.shows("id:planner-optimize-scenario")).toBe(true);
    expect(app.shows("id:planner-optimize-equipment")).toBe(true);
    expect(app.shows("id:planner-optimize-allocation")).toBe(true);
    expect(app.shows("id:planner-optimize-objective")).toBe(true);
    expect(app.texts().some((text) => text.includes("配置目标（0）"))).toBe(true);
    expect(app.shows("id:planner-target-list-card")).toBe(true);
    expect(app.shows("id:planner-add-target-card")).toBe(true);
    expect(app.texts()).toContain("尚未配置配装目标");

    // Add two roster targets with their default templates.
    await app.press("id:planner-add-target-1001");
    await app.waitUntil(() => app.shows("id:planner-target-fallback-Traveler-main-dps-name"));
    expect(app.shows("id:planner-target-fallback-Traveler-main-dps-icon")).toBe(true);
    await app.press("id:planner-add-target-1002");
    await app.waitUntil(() => app.shows("id:planner-target-fallback-Amber-main-dps-name"));
    expect(app.shows("id:planner-target-fallback-Amber-main-dps-icon")).toBe(true);

    // Reorder priorities with the up control.
    await app.press("id:planner-target-fallback-Amber-main-dps-up");
    await app.waitUntil(() => app.texts().includes("1. 安柏 · 主C"));
    expect(app.texts()).toContain("1. 安柏 · 主C");
    expect(app.texts()).toContain("2. 旅行者 · 主C");
    expect(app.texts()).toContain("已拥有角色均已配置配装目标");

    // Edit the Traveler target: add an accepted main stat, lower crit cap,
    // set an explicit recharge floor and adjust a substat weight.
    await app.press("id:planner-target-fallback-Traveler-main-dps-edit");
    await app.waitFor("id:planner-target-editor");
    await app.press("id:planner-edit-main-goblet-pyro_dmg_");
    await app.clear("planner-edit-substat-critRate_");
    await app.type("planner-edit-substat-critRate_", "85");
    await app.clear("planner-edit-crit");
    await app.type("planner-edit-crit", "120");
    await app.press("id:planner-edit-save");
    await app.waitFor("id:planner-editor-error");
    expect(app.texts()).toContain("暴击率上限需为 0 到 100 的数值");
    await app.clear("planner-edit-crit");
    await app.type("planner-edit-crit", "90");
    await app.clear("planner-edit-energy");
    await app.type("planner-edit-energy", "0");
    await app.press("id:planner-edit-save");
    await app.waitUntil(() => !app.shows("id:planner-target-editor"), {
      timeout: 12000,
    });
    await waitForText(app, "散件 · 暴击率上限 90 · 元素充能下限 0");
    expect(app.shows("id:planner-target-fallback-Traveler-main-dps-summary")).toBe(true);
    expect(app.texts()).toContain("散件 · 暴击率上限 90 · 元素充能下限 0");

    // Switch to the optimizer section, add and edit a simultaneous-use scenario.
    await app.press("id:planner-section-optimize");
    await app.waitFor("id:planner-toolbar");
    expect(app.shows("id:planner-scenario-card")).toBe(true);
    expect(app.texts()).toContain("尚未配置同时使用场景");
    await app.press("id:planner-scenario-add");
    await app.waitFor("id:planner-scenario-editor");
    await app.type("planner-scenario-name", "双队同场");
    await app.press("id:planner-scenario-equipment");
    await app.waitFor("id:planner-scenario-equipment-borrow");
    await app.press("id:planner-scenario-equipment-borrow");
    await app.press("id:planner-scenario-save");
    await app.waitUntil(() => app.shows("id:planner-scenario-scenario-1"));
    expect(app.texts()).toContain("允许借用其他角色装备 · 按优先级独占");
    await app.press("id:planner-scenario-scenario-1-edit");
    await app.press("id:planner-scenario-allocation");
    await app.waitFor("id:planner-scenario-allocation-independent");
    await app.press("id:planner-scenario-allocation-independent");
    await app.press("id:planner-scenario-save");
    await app.waitUntil(() => app.texts().includes("允许借用其他角色装备 · 独立求最优"), {
      timeout: 12000,
    });

    // Run the optimizer off the UI thread and inspect completion + per-slot plans.
    await app.waitFor("id:planner-compute", { timeout: 12000 });
    expect(app.enabled("id:planner-compute")).toBe(true);
    await app.press("id:planner-compute");
    await app.waitFor("id:planner-result", { timeout: 15000 });
    expect(app.shows("id:planner-target-list-card")).toBe(false);
    expect(app.shows("id:planner-completion-card")).toBe(true);
    expect(app.texts()).toContain("五部位平均完成度与短板诊断");
    expect(app.texts().some((text) => text.includes("基于背包"))).toBe(true);
    expect(app.shows("id:planner-slot-completion-flower")).toBe(true);
    expect(app.shows("id:planner-slot-completion-circlet")).toBe(true);
    for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
      expect(app.shows(`id:planner-slot-icon-${slot}`)).toBe(true);
      expect(
        app.shows(`id:planner-slot-weak-${slot}`) || app.shows(`id:planner-slot-ok-${slot}`),
      ).toBe(true);
    }
    expect(app.shows("id:planner-result-fallback-Traveler-main-dps")).toBe(true);
    expect(app.shows("id:planner-result-fallback-Amber-main-dps")).toBe(true);
    expect(app.shows("id:planner-result-fallback-Traveler-main-dps-icon")).toBe(true);
    expect(app.shows("id:planner-result-fallback-Amber-main-dps-icon")).toBe(true);
    expect(app.shows("id:planner-result-fallback-Traveler-main-dps-priority")).toBe(true);
    expect(app.shows("id:planner-result-fallback-Traveler-main-dps-slot-flower")).toBe(true);
    for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
      expect(
        app.shows(`id:planner-result-fallback-Traveler-main-dps-slot-${slot}-icon`),
      ).toBe(true);
      // The seeded AlphaSet has no encyclopedia entry, so these result slots
      // explicitly stay on the rarity-tinted placeholder instead of faking an image.
      expect(
        app.shows(
          `id:planner-result-fallback-Traveler-main-dps-slot-${slot}-icon-placeholder`,
        ),
      ).toBe(true);
      expect(
        app.shows(
          `id:planner-result-fallback-Traveler-main-dps-slot-${slot}-icon-image`,
        ),
      ).toBe(false);
    }
    expect(app.shows("id:planner-slot-progress-flower")).toBe(true);
    expect(app.texts().some((text) => text.includes("较当前"))).toBe(true);
    expect(app.texts().some((text) => text.includes("平均分"))).toBe(true);
    expect(app.texts().some((text) => text.includes("达标") || text.includes("短板"))).toBe(true);

    // Save the solved Traveler build as an offline preset; a second save asks
    // for overwrite confirmation before updating the same preset.
    await app.press("id:planner-result-fallback-Traveler-main-dps-save");
    await app.waitUntil(() =>
      app.texts().some((text) => text.startsWith("已保存为圣遗物预设")),
    );
    await app.press("id:planner-result-fallback-Traveler-main-dps-save");
    await app.waitFor("id:planner-save-dialog");
    expect(app.texts().some((text) => text.startsWith("覆盖已有圣遗物预设"))).toBe(true);
    await app.press("id:planner-save-cancel");
    await app.waitUntil(() => !app.shows("id:planner-save-dialog"));
    await app.press("id:planner-result-fallback-Traveler-main-dps-save");
    await app.waitFor("id:planner-save-dialog");
    await app.press("id:planner-save-confirm");
    await app.waitUntil(() =>
      app.texts().some((text) => text.startsWith("已更新圣遗物预设")),
    );
    expect(app.shows("id:planner-save-dialog")).toBe(false);

    // The saved preset appears in the preset list for the selected character.
    await app.press("id:profile-tab-roster");
    await app.waitFor("id:profile-character-detail-manage-presets", {
      timeout: 12000,
    });
    await app.press("id:profile-character-detail-manage-presets");
    await app.waitFor("id:profile-character-detail-presets", { timeout: 12000 });
    await app.waitFor(
      "id:profile-preset-list-item-2-name >> text:旅行者 · 主C配装",
      { timeout: 12000 },
    );
    expect(app.texts()).toContain("旅行者 · 主C配装");
    expect(app.shows("id:profile-preset-list-item-2-name >> text:旅行者 · 主C配装")).toBe(
      true,
    );
    await app.press("id:profile-preset-list-item-2");
    await app.waitFor(
      "id:profile-character-detail-preset-1-name >> text:旅行者 · 主C配装",
      { timeout: 12000 },
    );
    expect(app.shows("id:profile-preset-slot-table")).toBe(true);
  },
  60000,
);

test(
  "calibrates frost and dust planning and runs the explicit long farming comparison",
  async () => {
    const app = await openProfileApp({
      width: 1600,
      height: 1280,
      colorScheme: "light",
    });
    await openProfilePage(app);
    await pressWhenReady(app, "id:profile-tab-planner");
    await app.waitFor("id:profile-planner-panel", { timeout: 12000 });
    await app.press("id:planner-section-optimize");
    await app.waitFor("id:planner-targets-section");
    await app.press("id:planner-add-target-1001");
    await app.waitUntil(() => app.shows("id:planner-target-fallback-Traveler-main-dps-name"));
    await app.press("id:planner-target-fallback-Traveler-main-dps-edit");
    await app.waitFor("id:planner-target-editor");
    await app.press("id:planner-edit-main-goblet-pyro_dmg_");
    await app.press("id:planner-edit-save");
    await app.waitUntil(() => !app.shows("id:planner-target-editor"), {
      timeout: 12000,
    });

    await pressWhenReady(app, "id:planner-section-resource");
    await app.waitFor("id:planner-resource-toolbar", { timeout: 12000 });
    await app.waitUntil(() => app.shows("id:planner-resource-elixir-flower"), {
      timeout: 12000,
    });
    expect(app.shows("id:planner-resource-elixir-card")).toBe(true);
    expect(app.shows("id:planner-resource-dust-card")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list-header-item")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list-header-cost")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list-header-gain")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list-header-prob")).toBe(true);
    expect(app.shows("id:planner-resource-elixir-list-header-rate")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list-header-item")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list-header-cost")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list-header-gain")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list-header-prob")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list-header-rate")).toBe(true);
    expect(app.texts()).toContain("部位与词条");
    expect(app.texts()).toContain("重塑圣遗物");
    expect(app.texts()).toContain("每霜");
    expect(app.texts()).toContain("每尘");
    expect(app.shows("id:planner-resource-progress-pill")).toBe(true);
    expect(app.texts()).toContain("祝圣之霜 12（来自当前背包）");
    expect(app.texts()).toContain("启圣之尘 8（来自当前背包）");

    await app.press("id:planner-resource-elixir-trigger");
    await app.waitFor("id:planner-resource-elixir-popover");
    await app.waitUntil(() => app.value("planner-resource-elixir-budget") === "12", {
      timeout: 12000,
    });
    expect(app.value("planner-resource-elixir-budget")).toBe("12");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-elixir-popover", { state: "gone" });
    await app.press("id:planner-resource-dust-trigger");
    await app.waitFor("id:planner-resource-dust-popover");
    await app.waitUntil(() => app.value("planner-resource-dust-budget") === "8", {
      timeout: 12000,
    });
    expect(app.value("planner-resource-dust-budget")).toBe("8");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-dust-popover", { state: "gone" });

    expect(app.shows("id:planner-resource-elixir-goblet")).toBe(true);
    expect(app.shows("id:planner-resource-dust-list")).toBe(true);
    expect(app.texts()).toContain("初始 4 词条");
    expect(app.texts()).not.toContain("初始 3 词条");

    await pressWhenReady(app, "id:planner-resource-initial-four");
    await waitForBackground(
      app,
      "id:planner-resource-initial-four",
      resolvedColor(LIGHT.switchOnTrack),
    );
    expect(app.viewStyle("id:planner-resource-initial-four")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.switchOnTrack),
    );
    expect(app.texts()).toContain("初始 4 词条");

    await app.press("id:planner-resource-elixir-trigger");
    await app.waitFor("id:planner-resource-elixir-popover");
    await app.clear("planner-resource-elixir-budget");
    await app.type("planner-resource-elixir-budget", "5");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-elixir-popover", { state: "gone" });
    await app.press("id:planner-resource-dust-trigger");
    await app.waitFor("id:planner-resource-dust-popover");
    await app.clear("planner-resource-dust-budget");
    await app.type("planner-resource-dust-budget", "3");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-dust-popover", { state: "gone" });

    await app.press("id:planner-resource-progress-trigger");
    await app.waitFor("id:planner-resource-enlightenment-popover");
    expect(app.texts().some((text) => text.includes("本次保底 2 次"))).toBe(true);
    await app.press("id:planner-resource-progress-5");
    await app.press("id:planner-resource-stage-2");
    await waitForText(app, "5/6 → 6/6 · 触发 4 次保底");
    expect(
      app.texts().some((text) => text.includes("5/6 → 6/6 · 触发 4 次保底")),
    ).toBe(true);
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-enlightenment-popover", { state: "gone" });
    await app.press("id:planner-resource-save");
    await app.waitUntil(
      () => app.texts().some((text) => text.includes("试算值")),
      { timeout: 12000 },
    );
    await app.waitUntil(
      () => app.texts().some((text) => text.includes("祝圣之霜 5（试算值）")),
      { timeout: 12000 },
    );
    await app.waitUntil(
      () => app.texts().some((text) => text.includes("启圣之尘 3（试算值）")),
      { timeout: 12000 },
    );
    expect(
      app.texts().some((text) => text.includes("触发 4 次保底")),
    ).toBe(true);
    await app.press("id:planner-resource-elixir-trigger");
    await app.waitFor("id:planner-resource-elixir-popover");
    await app.waitUntil(() => app.value("planner-resource-elixir-budget") === "5", {
      timeout: 12000,
    });
    expect(app.value("planner-resource-elixir-budget")).toBe("5");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-elixir-popover", { state: "gone" });
    await app.press("id:planner-resource-dust-trigger");
    await app.waitFor("id:planner-resource-dust-popover");
    await app.waitUntil(() => app.value("planner-resource-dust-budget") === "3", {
      timeout: 12000,
    });
    expect(app.value("planner-resource-dust-budget")).toBe("3");
    await app.keyboard.press("escape");
    await app.waitFor("id:planner-resource-dust-popover", { state: "gone" });

    expect(app.shows("id:planner-resource-farm-content")).toBe(false);
    expect(app.shows("id:planner-resource-farm-card")).toBe(false);
    expect(app.texts().some((text) => text.includes("展开 30 天刷本对照"))).toBe(true);
    await app.press("id:planner-resource-farm-title");
    await app.waitFor("id:planner-resource-farm-content", { timeout: 12000 });
    expect(app.texts().some((text) => text.includes("收起 30 天刷本对照"))).toBe(true);
    await app.clear("planner-resource-farm-days");
    await app.type("planner-resource-farm-days", "2");
    await app.clear("planner-resource-farm-resin");
    await app.type("planner-resource-farm-resin", "40");
    await app.press("id:planner-resource-farm-start");
    await app.waitFor("id:planner-resource-farm-result", { timeout: 12000 });
    expect(app.shows("id:planner-resource-farm-natural-gain")).toBe(true);
    expect(app.shows("id:planner-resource-farm-slot-flower")).toBe(true);
    expect(app.shows("id:planner-resource-farm-slot-flower-icon")).toBe(true);
    expect(app.shows("id:planner-resource-farm-slot-circlet")).toBe(true);
    expect(app.shows("id:planner-resource-farm-slot-circlet-icon")).toBe(true);
    expect(app.shows("id:planner-resource-farm-compare-elixir")).toBe(true);
    expect(app.shows("id:planner-resource-farm-compare-elixir-icon")).toBe(true);
    expect(app.shows("id:planner-resource-farm-compare-elixir-slot-icon")).toBe(true);
    expect(app.texts()).toContain("各部位独立统计，不相加");

    await app.clear("planner-resource-farm-days");
    await app.type("planner-resource-farm-days", "365000");
    await app.press("id:planner-resource-farm-start");
    await app.waitFor("id:planner-resource-farm-cancel", { timeout: 12000 });
    await app.waitFor("id:planner-resource-farm-progress-text", {
      timeout: 12000,
    });
    await app.press("id:planner-resource-farm-cancel");
    await app.waitFor("id:planner-resource-farm-cancelled", { timeout: 12000 });
    expect(app.texts()).toContain("已取消长期刷本对照");
  },
  90000,
);

test(
  "projects growth stock gaps and returns from material detail with edits intact",
  async () => {
    const app = await openProfileApp({
      width: 1200,
      height: 1100,
      colorScheme: "light",
    });
    await openProfilePage(app);
    await pressWhenReady(app, "id:profile-tab-growth");
    await app.waitFor("id:growth-toolbar", { timeout: 12000 });
    expect(app.shows("id:growth-tab-all")).toBe(true);
    await app.press("id:growth-add-object");
    await app.waitFor("id:growth-picker", { timeout: 12000 });
    expect(app.shows("text:搜索角色名称")).toBe(true);
    expect(app.shows("text:搜索角色名称或 ID")).toBe(false);
    expect(app.viewStyle("id:growth-picker")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    await app.type("growth-search", "安柏");
    await app.waitFor("id:growth-picker >> text:搜索角色", { timeout: 12000 });
    expect(app.shows("id:growth-picker >> text:搜索角色")).toBe(true);
    await app.waitFor("id:growth-search-icon-10000021", { timeout: 12000 });
    expect(app.shows("id:growth-search-icon-10000021")).toBe(true);
    await app.press("id:growth-search-item-10000021");
    await app.waitFor("id:profile-growth-editor", { timeout: 12000 });
    await waitForText(app, "安柏的养成计划");
    expect(app.viewStyle("id:profile-growth-editor")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(app.viewStyle("id:growth-save")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.primaryBg),
    );
    expect(app.viewStyle("id:growth-add-object")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.subtleBadgeBg),
    );
    expect(app.shows("id:profile-growth-editor-title")).toBe(true);
    expect(app.texts()).toContain("安柏的养成计划");
    expect(app.viewStyle("id:profile-growth-progress")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.subtleCellBg),
    );
    expectText(app, "growth-target-level-label", "目标等级");
    expect(app.shows("id:growth-target-level-field >> label:目标等级")).toBe(true);
    const syncRow = app.layout("id:growth-sync-roster-row");
    const syncButton = app.layout("id:growth-sync-roster");
    expect(syncRow && syncButton).toBeTruthy();
    expect((syncButton as { width: number }).width).toBeLessThan(
      (syncRow as { width: number }).width - 200,
    );
    await app.clear("growth-target-level");
    await app.type("growth-target-level", "2");
    await app.waitUntil(
      () => app.texts().some((text) => text.includes("经验书折算 · 需求 1000 · 缺口 0")),
      { timeout: 12000 },
    );
    expect(app.texts()).toContain("摩拉");
    expect(
      app.texts().some((text) => text.includes("需求 200 · 库存 7000000 · 充足")),
    ).toBe(true);

    await app.clear("growth-target-level");
    await app.type("growth-target-level", "21");
    await app.clear("growth-target-phase");
    await app.type("growth-target-phase", "1");
    await app.waitUntil(
      () => app.texts().some((text) => text.includes("需求 3 · 库存 0 · 缺口 3")),
      { timeout: 12000 },
    );
    await app.waitFor("id:growth-material-100055 >> text:小灯草", {
      timeout: 12000,
    });
    expect(app.shows("id:growth-material-100055 >> text:小灯草")).toBe(true);
    await pressWhenReady(app, "id:growth-material-link-100055");
    await app.waitFor("id:encyclopedia-detail-materials-smalllampgrass", {
      timeout: 12000,
    });
    expect(app.shows("id:encyclopedia-detail-materials-smalllampgrass")).toBe(true);
    expect(app.texts()).toContain("材料 小灯草");
    await app.press("id:encyclopedia-detail-back");
    await app.waitFor("id:launcher-page-title >> text:已拥有角色", {
      timeout: 12000,
    });
    await app.waitFor("id:profile-growth-panel", { timeout: 12000 });
    expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
    expect(app.shows("id:profile-growth-panel")).toBe(true);
    expect(app.texts()).toContain("安柏的养成计划");
    expect(
      app.texts().some((text) => text.includes("需求 3 · 库存 0 · 缺口 3")),
    ).toBe(true);
  },
  60000,
);
