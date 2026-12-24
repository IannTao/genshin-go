// Real Windows window keyboard contracts for the Plugins page dialogs:
// injection confirmation, plugin acquisition and plugin deletion.
import { expect, open, test } from "nsh/test";

type App = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<App["accessibility"]>>;

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

function findAccessibilityNode(
  app: App,
  role: string,
  name: string,
): AccessibilityNode | undefined {
  return accessibilityNodes(app.accessibility()).find(
    (node) => node.role === role && node.name === name,
  );
}

async function verifyCancelContract(
  app: App,
  trigger: string,
  dialog: string,
  title: string,
) {
  await app.press(trigger);
  expect(app.shows(dialog)).toBe(true);
  expect(app.texts()).toContain(title);

  // Default focus is the cancel/close control: Enter cancels and returns focus.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(false);

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);

  // Two Tabs stay trapped between cancel and confirm, wrapping back to cancel.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(false);

  // Escape cancels too, and focus returns to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows(dialog)).toBe(false);

  // Enter reopens from the restored trigger focus, leaving the dialog open.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
}

test("plugin dialogs keep keyboard focus and safe Escape contracts in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("id:nav-plugins");

  await verifyCancelContract(
    app,
    "id:plugins-injection-switch",
    "id:plugins-confirm-dialog",
    "开启插件注入？",
  );
  // Currently open with focus on 取消: Tab moves to 开启注入, Enter confirms.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.texts()).toContain("暂未发现游戏插件");

  // Install one fixture plugin so the delete dialog has a real target.
  await app.press("id:plugins-empty-cta");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  expect(findAccessibilityNode(app, "dialog", "获取插件")?.role).toBe("dialog");
  expect(findAccessibilityNode(app, "header", "获取插件")?.level).toBe(2);
  expect(app.shows("id:plugins-url-label >> text:直链地址")).toBe(true);
  expect(app.shows("id:plugins-url-field >> label:直链地址")).toBe(true);
  expect(app.shows("id:plugins-local-label >> text:本地路径")).toBe(true);
  expect(app.shows("id:plugins-local-field >> label:本地路径")).toBe(true);
  await app.waitUntil(() => app.shows("id:plugins-asset-0"), { timeout: 15000 });
  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(
    () => app.texts().some((text) => text.startsWith("已安装「UnlockerIsland」")),
    { timeout: 15000 },
  );
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugins-get-dialog")).toBe(false);
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(true);

  // Acquisition dialog default focus is 关闭: Enter closes and returns focus.
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-get-dialog")).toBe(false);
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // Escape closes and returns focus to the trigger.
  await app.keyboard.press("escape");
  expect(app.shows("id:plugins-get-dialog")).toBe(false);
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // Tabbing keeps focus inside the content dialog; Escape still closes it.
  for (let step = 0; step < 12; step += 1) {
    await app.keyboard.press("tab");
  }
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:plugins-get-dialog")).toBe(false);
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(true);

  await verifyCancelContract(
    app,
    "id:plugin-delete-FufuUnlockerIsland",
    "id:plugins-delete-dialog",
    "删除插件「UnlockerIsland」？",
  );
  // Focus rests on 取消; Tab moves to 删除插件 and Enter confirms.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-delete-dialog")).toBe(false);
  expect(app.shows("id:plugin-card-FufuUnlockerIsland")).toBe(false);
});
