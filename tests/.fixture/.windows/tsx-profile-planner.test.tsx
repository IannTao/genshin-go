// Real Windows contracts for the owned-character planner: wide-desktop column
// layout, offline save confirmation keyboard defaults and focus restoration.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";
import { hasSnappedBorderWidth } from "../ui-test-helpers";
import {
  BUTTON_SM_HEIGHT,
  PROFILE_PLANNER_ALLOCATION_WIDTH,
  PROFILE_PLANNER_EQUIPMENT_WIDTH,
  PROFILE_PLANNER_OBJECTIVE_WIDTH,
  PROFILE_PLANNER_SCENARIO_WIDTH,
  PROFILE_RESOURCE_TARGET_WIDTH,
  TOOLBAR_CONTROL_HEIGHT,
} from "../../../ui/design/spacing";

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`planner layout missing: ${selector}`);
  }
  return box;
}

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function centerY(box: { y: number; height: number }): number {
  return box.y + box.height / 2;
}

function expectToolbarCard(app: TestApp, testID: string) {
  const style = app.viewStyle(`id:${testID}`);
  expect(style?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(
    style?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(LIGHT.border)),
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
  expect(labelStyle.color.toLowerCase()).toBe(resolvedColor(LIGHT.mutedInk));
  return { field, label, control };
}

test("planner keeps wide columns inside the 1920x1280 shell and confirms overwrite safely", async () => {
  const app = await open("../ProfileApp.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-profile");
  await app.press("id:profile-tab-planner");
  await app.waitFor("id:profile-planner-panel");
  await app.press("id:planner-section-optimize");
  await app.waitFor("id:planner-targets-section");
  expect(app.shows("id:preset-wear-section")).toBe(false);
  expect(app.shows("id:preset-characters-card")).toBe(false);
  expect(app.texts()).not.toContain("选择角色");
  await app.press("id:planner-add-target-1001");
  await app.waitUntil(() => app.shows("id:planner-target-fallback-Traveler-main-dps-name"));
  const travelerTargetIcon = required(app, "id:planner-target-fallback-Traveler-main-dps-icon");
  expect(travelerTargetIcon.width).toBe(40);
  expect(travelerTargetIcon.x).toBeLessThan(
    required(app, "id:planner-target-fallback-Traveler-main-dps-name").x,
  );
  await app.press("id:planner-add-target-1002");
  await app.waitUntil(() => app.shows("id:planner-target-fallback-Amber-main-dps-name"));
  expect(app.shows("id:planner-target-fallback-Amber-main-dps-icon")).toBe(true);
  await app.press("id:planner-target-fallback-Traveler-main-dps-edit");
  await app.waitFor("id:planner-target-editor");
  await app.press("id:planner-edit-main-goblet-pyro_dmg_");
  await app.press("id:planner-edit-save");
  await app.waitUntil(() => !app.shows("id:planner-target-editor"));

  const shell = required(app, "id:launcher-page-shell");
  expect(Math.abs(shell.width - 1600)).toBeLessThanOrEqual(1);
  const list = required(app, "id:planner-target-list-card");
  const add = required(app, "id:planner-add-target-card");
  expect(add.x).toBeGreaterThanOrEqual(list.x + list.width - 0.5);
  expect(add.x + add.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);

  await app.press("id:planner-section-optimize");
  await app.waitFor("id:planner-toolbar");
  expectToolbarCard(app, "planner-toolbar");
  const plannerToolbar = expectToolbarGroups(
    app,
    "planner-toolbar",
    "planner-toolbar-fields",
    "planner-optimize-actions",
  );
  const toolbar = plannerToolbar.card;
  const toolbarFields = plannerToolbar.left;
  const toolbarActions = plannerToolbar.right;
  expect(toolbar.width).toBeLessThanOrEqual(shell.width + 0.5);
  expect(toolbarActions.x).toBeGreaterThan(toolbarFields.x);
  expect(Math.abs(toolbarActions.y - toolbarFields.y)).toBeLessThanOrEqual(4);
  const scenario = expectInlineField(
    app,
    "planner-optimize-scenario-field",
    "planner-optimize-scenario-label",
    "使用场景",
    "planner-optimize-scenario",
  );
  const equipment = expectInlineField(
    app,
    "planner-optimize-equipment-field",
    "planner-optimize-equipment-label",
    "借装策略",
    "planner-optimize-equipment",
  );
  const allocation = expectInlineField(
    app,
    "planner-optimize-allocation-field",
    "planner-optimize-allocation-label",
    "分配策略",
    "planner-optimize-allocation",
  );
  const objective = expectInlineField(
    app,
    "planner-optimize-objective-field",
    "planner-optimize-objective-label",
    "评分口径",
    "planner-optimize-objective",
  );
  expect(PROFILE_PLANNER_SCENARIO_WIDTH).toBe(200);
  expect(PROFILE_PLANNER_EQUIPMENT_WIDTH).toBe(220);
  expect(PROFILE_PLANNER_ALLOCATION_WIDTH).toBe(180);
  expect(PROFILE_PLANNER_OBJECTIVE_WIDTH).toBe(180);
  for (const [control, width] of [
    [scenario.control, PROFILE_PLANNER_SCENARIO_WIDTH],
    [equipment.control, PROFILE_PLANNER_EQUIPMENT_WIDTH],
    [allocation.control, PROFILE_PLANNER_ALLOCATION_WIDTH],
    [objective.control, PROFILE_PLANNER_OBJECTIVE_WIDTH],
  ] as const) {
    expect(control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
    expect(Math.abs(control.width - width)).toBeLessThanOrEqual(1.5);
    expect(Math.abs(centerY(control) - centerY(toolbarFields))).toBeLessThanOrEqual(1.5);
  }
  expect(required(app, "id:planner-config-toggle").height).toBe(BUTTON_SM_HEIGHT);
  expect(required(app, "id:planner-compute").height).toBe(BUTTON_SM_HEIGHT);
  expect(Math.abs(centerY(required(app, "id:planner-config-toggle")) - centerY(toolbarActions))).toBeLessThanOrEqual(1.5);
  expect(toolbar.height).toBeLessThan(64);
  expect(app.shows("id:planner-target-list-card")).toBe(true);
  await app.press("id:planner-optimize-equipment");
  await app.waitFor("id:planner-optimize-equipment-borrow");
  await app.press("id:planner-optimize-equipment-borrow");
  await app.press("id:planner-optimize-allocation");
  await app.waitFor("id:planner-optimize-allocation-independent");
  await app.press("id:planner-optimize-allocation-independent");
  await app.press("id:planner-compute");
  await app.waitFor("id:planner-result");
  expect(app.shows("id:preset-wear-section")).toBe(false);
  expect(app.shows("id:preset-characters-card")).toBe(false);
  expect(app.shows("id:planner-target-list-card")).toBe(false);
  const optimizeResult = required(app, "id:planner-result");
  expect(optimizeResult.y).toBeGreaterThanOrEqual(0);
  expect(optimizeResult.y).toBeLessThan(1280);
  const completionCard = required(app, "id:planner-completion-card");
  expect(completionCard.width).toBeLessThanOrEqual(shell.width + 0.5);
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    const slotIcon = required(app, `id:planner-slot-icon-${slot}`);
    expect(slotIcon.width).toBe(24);
    const tile = required(app, `id:planner-slot-completion-${slot}`);
    expect(slotIcon.x).toBeGreaterThanOrEqual(tile.x - 0.5);
    expect(slotIcon.x).toBeLessThan(tile.x + tile.width + 0.5);
  }
  const leftResult = required(app, "id:planner-result-fallback-Traveler-main-dps");
  const rightResult = required(app, "id:planner-result-fallback-Amber-main-dps");
  expect(rightResult.x).toBeGreaterThanOrEqual(leftResult.x + leftResult.width - 0.5);
  expect(rightResult.x + rightResult.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const resultTitleIcon = required(app, "id:planner-result-fallback-Traveler-main-dps-icon");
  const resultTitle = required(app, "id:planner-result-fallback-Traveler-main-dps-title");
  expect(resultTitleIcon.width).toBe(36);
  expect(resultTitleIcon.x).toBeLessThan(resultTitle.x);
  expect(app.shows("id:planner-result-fallback-Traveler-main-dps-priority")).toBe(true);
  const resultDelta = required(app, "id:planner-result-fallback-Traveler-main-dps-delta");
  expect(resultDelta.y).toBeGreaterThan(resultTitle.y);
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    const slotIcon = required(
      app,
      `id:planner-result-fallback-Traveler-main-dps-slot-${slot}-icon`,
    );
    expect(slotIcon.width).toBe(36);
    const slotRow = required(
      app,
      `id:planner-result-fallback-Traveler-main-dps-slot-${slot}`,
    );
    expect(slotIcon.x).toBeGreaterThanOrEqual(slotRow.x - 0.5);
    expect(slotIcon.x).toBeLessThan(slotRow.x + slotRow.width + 0.5);
  }

  await app.press("id:planner-result-fallback-Traveler-main-dps-save");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith("已保存为圣遗物预设")),
  );
  await app.press("id:planner-result-fallback-Traveler-main-dps-save");
  await app.waitFor("id:planner-save-dialog");

  // Default focus is cancel: Enter closes without changing the preset.
  await app.keyboard.press("enter");
  await app.waitFor("id:planner-save-dialog", { state: "gone" });

  // Enter reopens from the restored save trigger; Tab moves to confirm.
  await app.keyboard.press("enter");
  await app.waitFor("id:planner-save-dialog");
  await app.keyboard.press("escape");
  await app.waitFor("id:planner-save-dialog", { state: "gone" });

  await app.keyboard.press("enter");
  await app.waitFor("id:planner-save-dialog");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith("已更新圣遗物预设")),
  );
  await app.waitFor("id:planner-save-dialog", { state: "gone" });

  await app.press("id:planner-section-resource");
  await app.waitFor("id:planner-resource-toolbar");
  expect(app.shows("id:preset-wear-section")).toBe(false);
  expect(app.shows("id:preset-characters-card")).toBe(false);
  await app.waitUntil(() => app.shows("id:planner-resource-elixir-flower"));
  expectToolbarCard(app, "planner-resource-toolbar");
  const resourceToolbar = expectToolbarGroups(
    app,
    "planner-resource-toolbar",
    "planner-resource-toolbar-fields",
    "planner-resource-toolbar-actions",
  );
  const settings = resourceToolbar.card;
  const resourceFields = resourceToolbar.left;
  const resourceActions = resourceToolbar.right;
  const elixir = required(app, "id:planner-resource-elixir-card");
  const dust = required(app, "id:planner-resource-dust-card");
  expect(settings.width).toBeLessThanOrEqual(shell.width + 0.5);
  expect(resourceActions.x).toBeGreaterThan(resourceFields.x);
  expect(Math.abs(resourceActions.y - resourceFields.y)).toBeLessThanOrEqual(4);
  const resourceTarget = expectInlineField(
    app,
    "planner-resource-target-field",
    "planner-resource-target-label",
    "目标角色",
    "planner-resource-target",
  );
  expect(PROFILE_RESOURCE_TARGET_WIDTH).toBe(220);
  expect(resourceTarget.control.height).toBe(TOOLBAR_CONTROL_HEIGHT);
  expect(Math.abs(resourceTarget.control.width - PROFILE_RESOURCE_TARGET_WIDTH)).toBeLessThanOrEqual(1.5);
  for (const id of [
    "planner-resource-elixir-trigger",
    "planner-resource-dust-trigger",
    "planner-resource-progress-trigger",
  ]) {
    const trigger = required(app, `id:${id}`);
    expect(trigger.height).toBe(BUTTON_SM_HEIGHT);
    expect(Math.abs(centerY(trigger) - centerY(resourceFields))).toBeLessThanOrEqual(1.5);
  }
  expect(required(app, "id:planner-resource-save").height).toBe(BUTTON_SM_HEIGHT);
  expect(required(app, "id:planner-resource-farm-title").height).toBe(BUTTON_SM_HEIGHT);
  expect(Math.abs(centerY(required(app, "id:planner-resource-save")) - centerY(resourceActions))).toBeLessThanOrEqual(1.5);
  expect(settings.height).toBeLessThan(64);
  expect(dust.x).toBeGreaterThanOrEqual(elixir.x + elixir.width - 0.5);
  expect(dust.x + dust.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(app.shows("id:planner-resource-elixir-list-header-item")).toBe(true);
  expect(app.shows("id:planner-resource-dust-list-header-item")).toBe(true);
  expect(app.shows("id:planner-resource-farm-card")).toBe(false);
  await app.press("id:planner-resource-initial-four");
  await app.press("id:planner-resource-progress-trigger");
  await app.waitFor("id:planner-resource-enlightenment-popover");
  await app.waitFor("id:planner-resource-progress-4");
  // Popover forms stay stacked CompactField as non-toolbar exceptions.
  expect(app.shows("id:planner-resource-progress-field")).toBe(true);
  expect(app.shows("id:planner-resource-stage-field")).toBe(true);
  await app.press("id:planner-resource-progress-4");
  expect(
    app.texts().some((text) => text.includes("4/6 → 5/6 · 本次保底 2 次")),
  ).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:planner-resource-enlightenment-popover", { state: "gone" });
  await app.press("id:planner-resource-save");
  await app.waitUntil(() => app.texts().some((text) => text.includes("试算值")));
  await app.press("id:planner-resource-farm-title");
  await app.waitFor("id:planner-resource-farm-content");
  const farm = required(app, "id:planner-resource-farm-card");
  expect(farm.width).toBeLessThanOrEqual(shell.width + 0.5);
  await app.clear("planner-resource-farm-days");
  await app.type("planner-resource-farm-days", "2");
  await app.press("id:planner-resource-farm-start");
  await app.waitFor("id:planner-resource-farm-result");
  const resultCard = required(app, "id:planner-resource-farm-result");
  expect(resultCard.width).toBeLessThanOrEqual(shell.width + 0.5);
});
