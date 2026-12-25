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
  await app.press("id:planner-add-target-1001");
  await app.waitUntil(() => app.shows("id:planner-target-fallback-Traveler-main-dps-name"));
  await app.press("id:planner-add-target-1002");
  await app.waitUntil(() => app.shows("id:planner-target-fallback-Amber-main-dps-name"));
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
  await app.waitFor("id:planner-optimize-card");
  await app.press("id:planner-optimize-equipment");
  await app.waitFor("id:planner-optimize-equipment-borrow");
  await app.press("id:planner-optimize-equipment-borrow");
  await app.press("id:planner-optimize-allocation");
  await app.waitFor("id:planner-optimize-allocation-independent");
  await app.press("id:planner-optimize-allocation-independent");
  await app.press("id:planner-compute");
  await app.waitFor("id:planner-result");
  const scenario = required(app, "id:planner-scenario-card");
  const optimize = required(app, "id:planner-optimize-card");
  expect(optimize.x).toBeGreaterThanOrEqual(scenario.x + scenario.width - 0.5);
  const leftResult = required(app, "id:planner-result-fallback-Traveler-main-dps");
  const rightResult = required(app, "id:planner-result-fallback-Amber-main-dps");
  expect(rightResult.x).toBeGreaterThanOrEqual(leftResult.x + leftResult.width - 0.5);
  expect(rightResult.x + rightResult.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);

  await app.press("id:planner-result-fallback-Traveler-main-dps-save");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith("已保存为圣遗物预设")),
  );
  await app.press("id:planner-result-fallback-Traveler-main-dps-save");
  await app.waitFor("id:planner-save-dialog");

  // Default focus is cancel: Enter closes without changing the preset.
  await app.keyboard.press("enter");
  expect(app.shows("id:planner-save-dialog")).toBe(false);

  // Enter reopens from the restored save trigger; Tab moves to confirm.
  await app.keyboard.press("enter");
  await app.waitFor("id:planner-save-dialog");
  await app.keyboard.press("escape");
  expect(app.shows("id:planner-save-dialog")).toBe(false);

  await app.keyboard.press("enter");
  await app.waitFor("id:planner-save-dialog");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith("已更新圣遗物预设")),
  );
  expect(app.shows("id:planner-save-dialog")).toBe(false);
});
