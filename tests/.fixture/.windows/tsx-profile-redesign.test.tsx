// Real Windows window contracts for the issue 303 owned-character redesign:
// 1600px ceiling, four-column roster cards, 276px hero + three rows detail,
// five-column artifact layout, 344px growth dashboard column, anchored craft
// popover and split preset editor.
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT, type Palette } from "../../../ui/design/tokens";
import { hasSnappedBorderWidth } from "../ui-test-helpers";
import {
  BUTTON_SM_HEIGHT,
  PROFILE_ROSTER_SEARCH_MAX_WIDTH,
  PROFILE_ROSTER_WEAPON_WIDTH,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_SORT_WIDTH,
} from "../../../ui/design/spacing";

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

function centerY(box: { y: number; height: number }): number {
  return box.y + box.height / 2;
}

function expectToolbarCard(app: TestApp, testID: string, palette: Palette = LIGHT) {
  const style = app.viewStyle(`id:${testID}`);
  expect(style?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.card));
  expect(
    style?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(palette.border)),
  ).toBe(true);
  expect(hasSnappedBorderWidth(app, style)).toBe(true);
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
  expect(hasSnappedBorderWidth(app, style)).toBe(true);
  expect(style?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const text = app.spanStyle(`id:${testID} >> text:${label}`);
  expect(text.fontSize).toBe(12);
  expect(text.fontWeight).toBe(500);
  expect(text.color.toLowerCase()).toBe(
    resolvedColor(selected ? palette.navActiveInk : palette.bodyInk),
  );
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

  // Roster `.gg-toolbar` card, inline controls and single-row geometry.
  expectToolbarCard(app, "roster-toolbar", LIGHT);
  const rosterToolbar = expectToolbarGroups(
    app,
    "roster-toolbar",
    "roster-toolbar-left",
    "roster-toolbar-right",
  );
  const rosterSearch = expectInlineField(
    app,
    "roster-search-field",
    "roster-search-label",
    "搜索",
    "roster-search-shell",
  );
  const rosterWeapon = expectInlineField(
    app,
    "roster-weapon-field",
    "roster-weapon-label",
    "武器",
    "roster-filter-weapon",
  );
  const rosterSort = expectInlineField(
    app,
    "roster-sort-field",
    "roster-sort-label",
    "排序",
    "roster-sort",
  );
  expect(rosterSearch.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(rosterSearch.control.width).toBeLessThanOrEqual(PROFILE_ROSTER_SEARCH_MAX_WIDTH + 1.5);
  expect(rosterWeapon.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(Math.abs(rosterWeapon.control.width - PROFILE_ROSTER_WEAPON_WIDTH)).toBeLessThanOrEqual(1.5);
  expect(rosterSort.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(Math.abs(rosterSort.control.width - TOOLBAR_SORT_WIDTH)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(centerY(rosterSearch.control) - centerY(rosterSort.control))).toBeLessThanOrEqual(1.5);
  expect(rosterToolbar.card.height).toBeLessThan(60);
  const elementStrip = required(app, "id:roster-element-filter");
  const elementBar = required(app, "id:roster-element-bar");
  expect(elementStrip.y).toBeGreaterThanOrEqual(
    rosterToolbar.card.y + rosterToolbar.card.height - 0.5,
  );
  for (const key of ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]) {
    const button = required(app, `id:roster-element-${key}`);
    expect(Math.abs(centerY(button) - centerY(elementBar))).toBeLessThanOrEqual(1.5);
  }
  // Dark theme repaints the shared toolbar surface without changing geometry.
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:roster-toolbar")?.backgroundColor?.toLowerCase() ===
      resolvedColor(DARK.card),
    { timeout: 5000 },
  );
  expectToolbarCard(app, "roster-toolbar", DARK);
  await app.press("id:launcher-theme-toggle");
  await app.waitUntil(
    () =>
      app.viewStyle("id:roster-toolbar")?.backgroundColor?.toLowerCase() ===
      resolvedColor(LIGHT.card),
    { timeout: 5000 },
  );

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
  expectToolbarCard(app, "growth-toolbar", LIGHT);
  const growthToolbar = expectToolbarGroups(
    app,
    "growth-toolbar",
    "growth-toolbar-left",
    "growth-toolbar-actions",
  );
  expect(growthToolbar.card.height).toBeLessThan(64);
  expect(required(app, "id:growth-sync-all").height).toBe(BUTTON_SM_HEIGHT);
  expect(required(app, "id:growth-add-object").height).toBe(BUTTON_SM_HEIGHT);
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
  // Preset header stays a non-card `.gg-row-between` sub-bar with shared
  // 28px chip spec and sm create action.
  expectFilterChip(app, "preset-character-filter-all", "全部角色", true, LIGHT);
  expectFilterChip(app, "preset-character-filter-1001", "旅行者", false, LIGHT);
  const presetSection = required(app, "id:planner-section");
  const presetHeader = required(app, "id:preset-characters-card");
  expect(Math.abs(centerY(presetSection) - centerY(presetHeader))).toBeLessThanOrEqual(1.5);
  expect(presetHeader.x).toBeGreaterThanOrEqual(presetSection.x + presetSection.width - 0.5);
  expect(required(app, "id:profile-character-detail-preset-create").height).toBe(
    BUTTON_SM_HEIGHT,
  );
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
