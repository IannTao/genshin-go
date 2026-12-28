// Real Windows contracts for the owned-character planner: wide-desktop column
// layout, offline save confirmation keyboard defaults and focus restoration.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`planner layout missing: ${selector}`);
  }
  return box;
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
  const toolbar = required(app, "id:planner-toolbar");
  const toolbarFields = required(app, "id:planner-toolbar-fields");
  const toolbarActions = required(app, "id:planner-optimize-actions");
  expect(toolbar.width).toBeLessThanOrEqual(shell.width + 0.5);
  expect(toolbarActions.x).toBeGreaterThan(toolbarFields.x);
  expect(Math.abs(toolbarActions.y - toolbarFields.y)).toBeLessThanOrEqual(4);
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
  const settings = required(app, "id:planner-resource-toolbar");
  const resourceFields = required(app, "id:planner-resource-toolbar-fields");
  const resourceActions = required(app, "id:planner-resource-toolbar-actions");
  const elixir = required(app, "id:planner-resource-elixir-card");
  const dust = required(app, "id:planner-resource-dust-card");
  expect(settings.width).toBeLessThanOrEqual(shell.width + 0.5);
  expect(resourceActions.x).toBeGreaterThan(resourceFields.x);
  expect(Math.abs(resourceActions.y - resourceFields.y)).toBeLessThanOrEqual(4);
  expect(dust.x).toBeGreaterThanOrEqual(elixir.x + elixir.width - 0.5);
  expect(dust.x + dust.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(app.shows("id:planner-resource-elixir-list-header-item")).toBe(true);
  expect(app.shows("id:planner-resource-dust-list-header-item")).toBe(true);
  expect(app.shows("id:planner-resource-farm-card")).toBe(false);
  await app.press("id:planner-resource-initial-four");
  await app.press("id:planner-resource-progress-trigger");
  await app.waitFor("id:planner-resource-enlightenment-popover");
  await app.waitFor("id:planner-resource-progress-4");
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
