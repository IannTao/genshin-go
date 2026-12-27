// Real Windows window keyboard contract for the TSX artifact preset deletion
// dialog, including hidden embedded Workbench keyboard pass-through.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

test("TSX preset delete dialog keeps the five Windows keyboard focus contracts", async () => {
  const app = await open("../ProfileApp.tsx", { width: 1200, height: 1100, colorScheme: "light" });
  await app.press("id:nav-profile");
  await app.press("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-character-detail-manage-presets")).toBe(true);
  await app.press("id:profile-character-detail-manage-presets");
  await app.waitFor("id:profile-character-detail-presets");
  expect(app.shows("id:profile-character-detail-preset-0-delete")).toBe(true);
  expect(
    app.viewStyle("id:profile-character-detail-preset-0")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.card));

  await app.press("id:profile-character-detail-preset-0-delete");
  expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);
  expect(app.texts()).toContain("删除预设「混合配装」？");

  // Default focus is 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  await app.waitFor("id:profile-preset-delete-dialog", { state: "gone" });
  expect(app.shows("id:profile-character-detail-preset-0-name >> text:混合配装")).toBe(true);

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);

  // Two Tabs stay trapped between 取消 and 确认删除, wrapping back to 取消.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:profile-preset-delete-dialog", { state: "gone" });
  expect(app.shows("id:profile-character-detail-preset-0-name >> text:混合配装")).toBe(true);

  // Escape cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:profile-preset-delete-dialog", { state: "gone" });

  // Tab moves from 取消 to 确认删除; Enter deletes the preset.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-preset-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("暂无圣遗物预设");
  await app.waitFor("id:profile-preset-delete-dialog", { state: "gone" });
  expect(app.shows("id:profile-character-detail-preset-empty")).toBe(true);
});
