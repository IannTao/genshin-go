// Real Windows window contracts for the issue 303 owned-character redesign:
// 1600px ceiling, four-column roster cards, 276px hero + three rows detail,
// five-column artifact layout, 344px growth dashboard column, anchored craft
// popover and split preset editor.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`profile layout missing: ${selector}`);
  }
  return box;
}

test("keeps the profile redesign wide layout and craft popover anchored in a real window", async () => {
  const app = await open("../ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.waitFor("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-tab-roster-count >> text:2")).toBe(true);
  expect(app.shows("id:profile-tab-growth-count >> text:0")).toBe(true);
  expect(app.shows("id:profile-tab-planner-count >> text:1")).toBe(true);
  expect(app.texts().some((text) => text.includes("已同步 · "))).toBe(true);
  expect(app.shows("id:profile-proxy-alert")).toBe(false);

  const shell = required(app, "id:launcher-page-shell");
  expect(Math.abs(shell.width - 1600)).toBeLessThanOrEqual(1);
  const traveler = required(app, "id:roster-character-open-Traveler-Anemo");
  const amber = required(app, "id:roster-character-open-Amber-Pyro");
  expect(Math.abs(traveler.y - amber.y)).toBeLessThanOrEqual(1);
  expect(traveler.width).toBeLessThan(430);
  expect(traveler.width).toBeGreaterThan(300);
  const elementIcon = required(app, "id:roster-element-icon-Traveler-Anemo");
  expect(Math.abs(elementIcon.width - 17)).toBeLessThanOrEqual(1);
  expect(
    app.viewStyle("id:roster-character-open-Traveler-Anemo")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.card));

  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail");
  const hero = required(app, "id:profile-character-detail-summary");
  expect(Math.abs(hero.width - 276)).toBeLessThanOrEqual(1);
  expect(hero.height).toBeGreaterThanOrEqual(500);
  const portrait = required(app, "id:profile-character-detail-gacha");
  expect(portrait.height).toBeGreaterThanOrEqual(500);
  expect(hero.height).toBeGreaterThanOrEqual(portrait.height + 80);
  expect(Math.abs(required(app, "id:detail-avatar-image-1001").width - 44)).toBeLessThanOrEqual(1);
  const topbar = required(app, "id:profile-character-detail-topbar");
  expect(topbar.width).toBeGreaterThan(1200);
  const weapon = required(app, "id:profile-character-detail-weapon");
  const talents = required(app, "id:profile-character-detail-talents-card");
  expect(talents.x).toBeGreaterThanOrEqual(weapon.x + weapon.width - 0.5);
  for (const id of [
    "profile-character-detail-talent-normalAttack-icon",
    "profile-character-detail-passive-0-icon",
    "profile-character-detail-constellation-icon-1",
    "profile-character-detail-constellation-icon-5",
  ]) {
    expect(app.viewStyle(`id:${id}`)?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.abilityIconBg),
    );
  }
  expect(
    app.viewStyle("id:profile-character-detail-weapon-icon")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.rarityIconOneBg));
  const weaponIcon = required(app, "id:profile-character-detail-weapon-icon");
  expect(Math.abs(weaponIcon.width - 68)).toBeLessThanOrEqual(1);
  expect(Math.abs(weaponIcon.height - 68)).toBeLessThanOrEqual(1);
  expect(weaponIcon.x).toBeGreaterThan(weapon.x + weapon.width / 2);
  const passives = required(app, "id:profile-character-detail-passives");
  const planTalents = required(app, "id:profile-character-detail-plan-talents");
  expect(passives.x).toBeLessThan(planTalents.x);
  expect(Math.abs(passives.y - planTalents.y)).toBeLessThanOrEqual(12);
  const artifacts = required(app, "id:profile-character-detail-artifacts");
  expect(artifacts.y).toBeGreaterThanOrEqual(weapon.y + weapon.height - 0.5);
  const slots = ["flower", "plume", "sands", "goblet", "circlet"].map((slot) =>
    required(app, `id:profile-character-detail-artifact-${slot}`),
  );
  const sameRow = slots.every((slot) => Math.abs(slot.y - slots[0].y) <= 1.5);
  expect(sameRow).toBe(true);
  for (let index = 1; index < slots.length; index += 1) {
    expect(slots[index].x).toBeGreaterThanOrEqual(
      slots[index - 1].x + slots[index - 1].width - 0.5,
    );
  }
  expect(required(app, "id:profile-character-detail-artifact-plume-substat-critRate_-rolls").width).toBeGreaterThan(0);
  const stats = required(app, "id:profile-character-detail-stats-card");
  const constellations = required(app, "id:profile-character-detail-constellations-card");
  expect(constellations.x).toBeGreaterThanOrEqual(stats.x + stats.width - 0.5);
  expect(
    app.viewStyle("id:profile-character-detail-manage-presets")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.primaryBg));
  expect(app.texts()).toContain("管理预设与穿戴（1）");
  expect(app.shows("id:profile-character-detail-stats-summary >> text:基础 + 武器 + 圣遗物词条汇总")).toBe(true);
  expect(app.shows("id:profile-character-detail-constellation-level-6 >> text:第六层")).toBe(true);

  await app.press("id:profile-tab-growth");
  await app.waitFor("id:profile-growth-panel");
  const left = required(app, "id:growth-left-column");
  const right = required(app, "id:growth-right-column");
  const toolbar = required(app, "id:growth-toolbar");
  const columns = required(app, "id:growth-columns");
  expect(Math.abs(left.width - 344)).toBeLessThanOrEqual(1);
  expect(right.x).toBeGreaterThanOrEqual(left.x + left.width - 0.5);
  expect(right.x + right.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(toolbar.width).toBeLessThanOrEqual(shell.width + 0.5);
  expect(columns.y).toBeGreaterThanOrEqual(toolbar.y + toolbar.height - 0.5);
  expect(required(app, "id:growth-tab-all")).toBeTruthy();
  expect(required(app, "id:growth-summary-mora-exp")).toBeTruthy();
  expect(required(app, "id:growth-summary-other")).toBeTruthy();

  await app.press("id:growth-add-object");
  await app.waitFor("id:growth-picker");
  expect(app.shows("text:搜索角色名称")).toBe(true);
  expect(app.shows("text:搜索角色名称或 ID")).toBe(false);
  await app.type("growth-search", "安柏");
  await app.waitFor("id:growth-search-icon-10000021");
  const growthCandidateIcon = required(app, "id:growth-search-icon-10000021");
  expect(growthCandidateIcon.width).toBe(32);
  expect(growthCandidateIcon.x).toBeLessThan(
    required(app, "id:growth-search-item-10000021").x,
  );
  const candidate = required(app, "id:growth-search-item-10000021");
  const pickerWidth = required(app, "id:growth-picker").width;
  expect(candidate.width).toBeLessThan(360);
  expect(candidate.width).toBeGreaterThanOrEqual(180);
  expect(candidate.width).toBeLessThan(pickerWidth - 400);
  expect(app.viewStyle("id:growth-picker-kind-character")).toBeTruthy();
  await app.press("id:growth-search-item-10000021");
  await app.waitFor("id:profile-growth-editor");
  expect(app.shows("id:growth-plan-growth-10000021-steps")).toBe(false);
  expect(required(app, "id:growth-target-level-field")).toBeTruthy();
  expect(app.viewStyle("id:growth-add-object")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.viewStyle("id:growth-save")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "40");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "2");
  await app.waitFor("id:growth-material-104112-craft");
  await app.press("id:growth-material-104112-trigger");
  await app.waitFor("id:growth-craft-popover");
  const cell = required(app, "id:growth-material-104112-trigger");
  const popover = required(app, "id:growth-craft-popover");
  expect(popover.x).toBeGreaterThanOrEqual(0);
  expect(popover.x).toBeLessThan(cell.x + cell.width + 80);
  expect(popover.y).toBeGreaterThanOrEqual(0);
  await app.keyboard.press("escape");
  await app.waitFor("id:growth-craft-popover", { state: "gone" });

  await app.press("id:profile-tab-planner");
  await app.waitFor("id:profile-planner-panel");
  await app.waitFor("id:profile-character-detail-presets");
  const presetList = required(app, "id:preset-list-card");
  const presetDetail = required(app, "id:profile-character-detail-preset-0");
  expect(Math.abs(presetList.width - 364)).toBeLessThanOrEqual(1);
  expect(presetDetail.x).toBeGreaterThanOrEqual(presetList.x + presetList.width - 0.5);
  expect(presetDetail.x + presetDetail.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const slotTable = required(app, "id:profile-preset-slot-table");
  expect(slotTable.width).toBeLessThanOrEqual(presetDetail.width + 0.5);
  expect(required(app, "id:profile-preset-slot-icon-flower").width).toBe(32);
  expect(required(app, "id:preset-list-card").width).toBeGreaterThanOrEqual(363.5);
  expect(
    app.viewStyle("id:profile-character-detail-preset-0-wear")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.primaryBg));
  expect(
    app.viewStyle("id:profile-character-detail-preset-create")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.card));
  const editAction = required(app, "id:profile-character-detail-preset-0-edit");
  const deleteAction = required(app, "id:profile-character-detail-preset-0-delete");
  const wearAction = required(app, "id:profile-character-detail-preset-0-wear");
  expect(editAction.x + editAction.width).toBeLessThanOrEqual(deleteAction.x + 0.5);
  expect(deleteAction.x + deleteAction.width).toBeLessThanOrEqual(wearAction.x + 0.5);
  expect(app.shows("id:profile-character-detail-preset-0-auto-panel")).toBe(false);
  await app.press("id:profile-character-detail-preset-create");
  await app.waitFor("id:profile-preset-editor");
  const editorCard = required(app, "id:profile-preset-editor");
  expect(editorCard.x).toBeGreaterThanOrEqual(presetList.x + presetList.width - 0.5);
  const editorSlots = required(app, "id:profile-preset-editor-slots");
  const candidates = required(app, "id:profile-preset-editor-candidates");
  expect(candidates.x).toBeGreaterThanOrEqual(editorSlots.x + editorSlots.width - 0.5);
  expect(app.shows("id:profile-preset-picker")).toBe(true);
  expect(app.layout("id:profile-preset-picker-artifact-0-icon")?.width).toBe(48);
  expect(app.layout("id:profile-preset-editor-slot-flower-icon")?.width).toBe(32);
  await app.press("id:profile-preset-editor-clear-flower");
  await app.press("id:profile-preset-editor-warehouse-flower");
  await app.waitFor("id:profile-preset-picker");
  expect(app.layout("id:profile-preset-picker-artifact-0-icon")?.width).toBe(48);
}, 90000);
