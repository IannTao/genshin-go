// Real Windows window contract for plugin EnumSetting keyboard navigation
// through the shared SelectControl dropdown.
import { expect, open, test } from "nsh/test";

test("plugin EnumSetting supports full keyboard navigation and returns focus", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("id:nav-plugins");
  const offColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  await app.press("id:plugins-injection-switch");
  await app.waitFor("id:plugins-confirm-dialog");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offColor,
  );
  await app.press("放插件");
  await app.press("重新打开启动器");
  await app.press("id:nav-plugins");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-AlphaTool"));
  expect(app.shows("id:plugin-row-AlphaTool")).toBe(true);

  const trigger = app.accessibility("id:plugin-setting-select-AlphaTool-4");
  expect(trigger?.role).toBe("combobox");
  expect(trigger?.expanded).toBe(false);
  await app.press("id:plugin-setting-select-AlphaTool-4");
  await app.waitFor("id:plugin-setting-popup-AlphaTool-4");
  expect(app.accessibility("id:plugin-setting-popup-AlphaTool-4")?.role).toBe("listbox");
  expect(
    app.accessibility("id:plugin-setting-option-AlphaTool-4-0")?.selected,
  ).toBe(true);
  // ArrowDown moves to 稳定, Enter selects it, and the menu closes with focus
  // restored to the trigger (Enter reopens from there); Escape closes too.
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:plugin-setting-popup-AlphaTool-4"));
  expect(app.texts()).toContain("稳定");
  await app.keyboard.press("enter");
  await app.waitFor("id:plugin-setting-popup-AlphaTool-4");
  await app.keyboard.press("home");
  await app.keyboard.press("escape");
  expect(app.shows("id:plugin-setting-popup-AlphaTool-4")).toBe(false);
  await app.keyboard.press("enter");
  await app.waitFor("id:plugin-setting-popup-AlphaTool-4");
  await app.keyboard.press("arrowup");
  await app.keyboard.press("space");
  expect(app.shows("id:plugin-setting-popup-AlphaTool-4")).toBe(false);
  expect(app.texts()).toContain("极速");
});
