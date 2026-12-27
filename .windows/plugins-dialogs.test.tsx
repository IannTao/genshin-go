// Real Windows window keyboard contracts for the Plugins page dialogs:
// injection confirmation, built-in agent disable, external direct-link install,
// plugin deletion and the 680px acquisition content dialog.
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
  await app.waitFor(dialog, { state: "gone" });

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);

  // Two Tabs stay trapped between cancel and confirm, wrapping back to cancel.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor(dialog, { state: "gone" });

  // Escape cancels too, and focus returns to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor(dialog, { state: "gone" });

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
  const offSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;

  await verifyCancelContract(
    app,
    "id:plugins-injection-switch",
    "id:plugins-confirm-dialog",
    "开启插件注入？",
  );
  // Currently open with focus on 取消: Tab moves to 开启注入, Enter confirms.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-confirm-dialog", { state: "gone" });
  expect(app.shows("id:plugins-management-area")).toBe(true);
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offSwitchColor,
  );
  expect(app.texts()).toContain("尚未安装游戏插件");

  // Install one fixture plugin so the delete dialog has a real target.
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  expect(findAccessibilityNode(app, "dialog", "获取插件")?.role).toBe("dialog");
  expect(findAccessibilityNode(app, "header", "获取插件")?.level).toBe(2);
  const cardWidth = app.layout("id:plugins-get-card")?.width ?? 0;
  expect(cardWidth).toBeGreaterThanOrEqual(600);
  expect(cardWidth).toBeLessThanOrEqual(680);
  expect(app.shows("id:plugins-get-tab-catalog")).toBe(true);
  await app.waitUntil(() => app.shows("id:plugins-asset-0"), { timeout: 15000 });
  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:已安装"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.waitFor("id:plugins-get-dialog", { state: "gone" });
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);

  // Acquisition dialog default focus is 关闭: Enter closes and returns focus.
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-get-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // Escape closes and returns focus to the trigger.
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-get-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // Tabbing keeps focus inside the content dialog; Escape still closes it.
  for (let step = 0; step < 12; step += 1) {
    await app.keyboard.press("tab");
  }
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-get-dialog", { state: "gone" });
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);

  // Direct link tab requires confirmation for external archive installation.
  await app.press("id:plugins-get");
  await app.press("id:plugins-get-tab-url");
  expect(app.shows("id:plugins-url-label >> text:直链地址")).toBe(true);
  expect(app.shows("id:plugins-url-field >> label:直链地址")).toBe(true);
  await app.type("plugins-url-input", "https://example.com/plugin.zip");
  await app.press("id:plugins-url-install");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("下载并安装外部插件？");
  // Default focus is 取消: Enter cancels the confirm and leaves acquisition open.
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-url-confirm-dialog", { state: "gone" });
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  // Focus returned to the direct-link install button: Enter reopens the confirm.
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(true);
  // Tab cycles inside the nested confirmation and Escape cancels safely.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-url-confirm-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-url-confirm-dialog", { state: "gone" });
  await app.press("id:plugins-get-close");
  await app.waitFor("id:plugins-get-dialog", { state: "gone" });

  // Stopping the first-party built-in agent requires the same destructive contract.
  await app.press("id:plugin-row-GenshinGoAgent");
  await verifyCancelContract(
    app,
    "id:plugin-toggle-GenshinGoAgent",
    "id:plugins-disable-agent-dialog",
    "停用内置游戏内代理？",
  );
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-disable-agent-dialog", { state: "gone" });
  expect(app.texts()).toContain("代理已停用");
  // Re-enabling the built-in agent is direct and needs no destructive confirmation.
  await app.press("id:plugin-toggle-GenshinGoAgent");
  await app.waitFor("id:plugins-disable-agent-dialog", { state: "gone" });
  expect(app.texts()).not.toContain("代理已停用");

  // Delete requires selecting the plugin in the split console inspector.
  await app.press("id:plugin-row-FufuUnlockerIsland");
  await verifyCancelContract(
    app,
    "id:plugin-delete-FufuUnlockerIsland",
    "id:plugins-delete-dialog",
    "删除插件「UnlockerIsland」？",
  );
  // Focus rests on 取消; Tab moves to 删除插件 and Enter confirms.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:plugins-delete-dialog", { state: "gone" });
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(false);
});
