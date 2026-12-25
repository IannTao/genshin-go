import { expect, open, test } from "nsh/test";
import { LIGHT, rarityIconColors } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function expectText(app: TestApp, testId: string, text: string) {
  expect(app.shows(`id:${testId} >> text:${text}`)).toBe(true);
}

test(
  "drives TSX roster detail, artifact presets, editor validation, wear receipts and persistence",
  async () => {
    const app = await open("./ProfileApp.tsx", {
      width: 1200,
      height: 1100,
      colorScheme: "light",
    });
    await app.press("id:nav-profile");
    expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
    expect(app.shows("id:profile-roster-panel")).toBe(true);
    expect(app.texts()).toContain("当前游戏 UID：123450991");
    expect(app.shows("id:roster-character-open-Traveler-Anemo")).toBe(true);
    expect(app.shows("id:roster-character-open-Amber-Pyro")).toBe(true);
    expect(app.viewStyle("id:profile-uid-strip")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(
      app.viewStyle("id:roster-character-open-Traveler-Anemo")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.card));
    expect(
      app
        .viewStyle("id:roster-character-icon-Traveler-Anemo-placeholder")
        ?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 5).background));
    expect(
      app.viewStyle("id:roster-character-icon-Amber-Pyro-placeholder")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 4).background));

    await app.press("id:roster-character-open-Traveler-Anemo");
    expect(app.shows("id:profile-character-detail")).toBe(true);
    expect(app.texts()).toContain("角色详情：空");
    expectText(app, "profile-character-detail-element", "元素");
    expectText(app, "profile-character-detail-element", "风 · 稀有度：5 星");
    expectText(app, "profile-character-detail-level", "等级");
    expectText(app, "profile-character-detail-level", "80 · 突破 5");
    expectText(app, "profile-character-detail-constellation", "命座");
    expectText(app, "profile-character-detail-constellation", "4");
    expectText(app, "profile-character-detail-talents", "天赋");
    expectText(app, "profile-character-detail-talents", "6/7/8");
    expectText(
      app,
      "profile-character-detail-artifact-flower",
      "生之花 · 未识别的圣遗物 · +20 · 生命值",
    );
    expect(app.shows("id:profile-character-detail-artifact-plume")).toBe(true);
    expect(app.shows("id:profile-character-detail-artifact-icon-flower")).toBe(true);
    expect(
      app
        .viewStyle("id:profile-character-detail-artifact-icon-flower-placeholder")
        ?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(rarityIconColors(LIGHT, 5).background));
    expectText(app, "profile-character-detail-preset-0-name", "混合配装");
    expectText(
      app,
      "profile-character-detail-preset-0-slots",
      "生之花：未识别的圣遗物 +20 生命值（缺失） ｜ 死之羽：未识别的圣遗物 +20 生命值（缺失） ｜ 时之沙：未识别的圣遗物 +20 生命值（缺失） ｜ 空之杯：未识别的圣遗物 +20 生命值（缺失） ｜ 理之冠：未识别的圣遗物 +20 生命值（缺失）",
    );
    expect(app.shows("id:profile-character-detail-preset-create")).toBe(true);
    expect(app.shows("id:profile-preset-error")).toBe(false);
    expect(app.shows("id:profile-character-detail-preset-readonly")).toBe(false);
    expect(app.viewStyle("id:profile-character-detail-summary")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(app.viewStyle("id:profile-character-detail-preset-0")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(
      app.viewStyle("id:profile-character-detail-artifact-list")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));

    await app.press("id:profile-character-detail-preset-create");
    expectText(app, "profile-preset-editor", "新建圣遗物预设");
    expect(app.viewStyle("id:profile-preset-editor")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(
      app.viewStyle("id:profile-preset-editor-slots")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expectText(app, "profile-preset-editor-name-label", "预设名称");
    expect(app.shows("id:profile-preset-editor-name-field >> label:预设名称")).toBe(true);
    await app.type("profile-preset-editor-name", "测试配装");
    await app.press("id:profile-preset-editor-save");
    await app.waitUntil(() =>
      app.texts().some((text) => text.includes("至少需要绑定一件圣遗物")),
    );

    await app.press("id:profile-preset-editor-current-flower");
    await app.waitFor(
      "id:profile-preset-editor-slot-flower-selected >> text:已选：未识别的圣遗物 +20 生命值",
    );
    await app.press("id:profile-preset-editor-clear-flower");
    expectText(
      app,
      "profile-preset-editor-slot-flower-summary",
      "生之花：空位",
    );
    await app.press("id:profile-preset-editor-warehouse-flower");
    await app.waitFor("id:profile-preset-picker-title >> text:从仓库选择：生之花");
    expectText(
      app,
      "profile-preset-picker-artifact-0-summary",
      "未识别的圣遗物 · +20 · 主词条：生命值 · 副词条：暴击率 +6.6",
    );
    await app.press("id:profile-preset-picker-sort");
    await app.waitFor(
      "id:profile-preset-picker-artifact-0-summary >> text:未识别的圣遗物 · +4 · 主词条：生命值 · 副词条：暴击率 +6.6",
    );
    await app.press("id:profile-preset-picker-filter-0");
    await app.waitFor("id:profile-preset-picker-artifact-0-select");
    expect(app.shows("id:profile-preset-picker-artifact-1-summary")).toBe(false);
    await app.press("id:profile-preset-picker-artifact-0-select");
    expect(app.shows("id:profile-preset-picker")).toBe(false);
    expectText(
      app,
      "profile-preset-editor-slot-flower-selected",
      "已选：未识别的圣遗物 +20 生命值",
    );
    await app.press("id:profile-preset-editor-save");
    expect(app.shows("id:profile-preset-editor")).toBe(false);
    expectText(app, "profile-character-detail-preset-0-name", "混合配装");
    expectText(app, "profile-character-detail-preset-1-name", "测试配装");

    await app.press("id:profile-character-detail-preset-1-edit");
    await app.clear("profile-preset-editor-name");
    await app.type("profile-preset-editor-name", "重命名配装");
    await app.press("id:profile-preset-editor-save");
    await app.waitFor(
      "id:profile-character-detail-preset-1-name >> text:重命名配装",
    );

    await app.press("id:profile-character-detail-preset-1-delete");
    expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);
    expectText(app, "profile-preset-delete-body", "UID 123450991 · 角色 旅行者 · 预设「重命名配装」。删除后无法恢复，该角色的其他预设与圣遗物仓库记录会保留。");
    await app.press("id:profile-preset-delete-cancel");
    expect(app.shows("id:profile-preset-delete-dialog")).toBe(false);
    expectText(app, "profile-character-detail-preset-1-name", "重命名配装");
    await app.press("id:profile-character-detail-preset-1-delete");
    await app.press("id:profile-preset-delete-confirm");
    expect(app.shows("id:profile-character-detail-preset-1-name")).toBe(false);

    await app.press("id:profile-character-detail-preset-0-auto-toggle");
    await app.waitFor(
      "id:profile-character-detail-preset-0-automation >> text:自动穿戴：已开启（等待全局自动穿戴开启）",
    );
    await app.press("id:profile-character-detail-preset-0-auto-config");
    expect(app.shows("id:profile-character-detail-preset-0-auto-panel")).toBe(true);
    expect(
      app.viewStyle("id:profile-character-detail-preset-0-auto-panel")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expectText(app, "profile-character-detail-preset-0-scene-input-label", "场景编号");
    expect(
      app.shows("id:profile-character-detail-preset-0-scene-input-field >> label:手动输入场景编号"),
    ).toBe(true);
    await app.press("id:profile-character-detail-preset-0-scene-add-current");
    await app.waitFor(
      "id:profile-character-detail-preset-0-auto-scenes >> text:场景条件：2001",
    );
    await app.press("id:profile-character-detail-preset-0-team-member-0");
    await app.waitFor(
      "id:profile-character-detail-preset-0-auto-team >> text:队伍条件：旅行者 + 安柏",
    );

    await app.press("id:profile-character-detail-preset-0-wear");
    expect(app.shows("id:profile-character-detail-preset-0-wear-picker")).toBe(true);
    expect(
      app.viewStyle("id:profile-character-detail-preset-0-wear-picker")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.subtleCellBg));
    expectText(
      app,
      "profile-character-detail-preset-0-wear-picker-title",
      "选择穿戴游戏角色",
    );
    await app.press("id:profile-character-detail-preset-0-wear-confirm");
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
    expectText(
      app,
      "profile-character-detail-refreshed-flower",
      "生之花 · 已装备",
    );

    await app.press("id:profile-character-detail-back");
    expect(app.shows("id:profile-roster-panel")).toBe(true);
    expect(app.shows("id:roster-character-open-Amber-Pyro")).toBe(true);
  },
  60000,
);

test(
  "projects growth stock gaps and returns from material detail with edits intact",
  async () => {
    const app = await open("./ProfileApp.tsx", {
      width: 1200,
      height: 1100,
      colorScheme: "light",
    });
    await app.press("id:nav-profile");
    await app.press("id:profile-tab-growth");
    expect(app.viewStyle("id:growth-picker")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    await app.type("growth-search", "安柏");
    expect(app.shows("id:growth-picker >> text:搜索角色")).toBe(true);
    await app.press("id:growth-search-item-10000021");
    expect(app.viewStyle("id:profile-growth-editor")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(app.shows("id:profile-growth-editor-title")).toBe(true);
    expect(app.texts()).toContain("安柏的养成计划");
    expect(app.viewStyle("id:profile-growth-progress")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.subtleCellBg),
    );
    expectText(app, "growth-target-level-label", "目标等级");
    expect(app.shows("id:growth-target-level-field >> label:目标等级")).toBe(true);
    await app.clear("growth-target-level");
    await app.type("growth-target-level", "2");
    await app.waitUntil(() =>
      app.texts().some((text) => text.includes("经验书折算 · 需求 1000 · 缺口 0")),
    );
    expect(app.texts()).toContain("摩拉 · 需求 200 · 库存 7000000 · 缺口 0");

    await app.clear("growth-target-level");
    await app.type("growth-target-level", "21");
    await app.clear("growth-target-phase");
    await app.type("growth-target-phase", "1");
    await app.waitUntil(() =>
      app.texts().some((text) => text.includes("小灯草 · 需求 3 · 库存 0 · 缺口 3")),
    );
    await app.press("id:growth-material-link-100055");
    expect(app.shows("id:encyclopedia-detail-materials-smalllampgrass")).toBe(true);
    expect(app.texts()).toContain("材料 小灯草");
    await app.press("id:encyclopedia-detail-back");
    expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
    expect(app.shows("id:profile-growth-panel")).toBe(true);
    expect(app.texts()).toContain("安柏的养成计划");
    expect(
      app.texts().some((text) => text.includes("小灯草 · 需求 3 · 库存 0 · 缺口 3")),
    ).toBe(true);
  },
  60000,
);
