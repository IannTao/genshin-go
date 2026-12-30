// Real Windows window keyboard contract for the shared TSX ConfirmDialog.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

function findAccessibilityNode(
  app: TestApp,
  role: string,
  name: string,
): AccessibilityNode | undefined {
  return accessibilityNodes(app.accessibility()).find(
    (node) => node.role === role && node.name === name,
  );
}

const ALERT_DIALOG_ROLE = "alert" + "dialog";

test("shared ConfirmDialog satisfies the five Windows keyboard focus contracts", async () => {
  const app = await open("../tests/.fixture/ConfirmDialogProbe.tsx", { width: 760, height: 600 });
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("确认删除历史记录？");
  expect(findAccessibilityNode(app, ALERT_DIALOG_ROLE, "确认删除历史记录？")?.role).toBe(
    ALERT_DIALOG_ROLE,
  );
  expect(findAccessibilityNode(app, "header", "确认删除历史记录？")?.level).toBe(2);
  expect(app.shows("id:confirm-dialog-danger-icon")).toBe(true);
  const footerHairline = app.layout("id:confirm-dialog-footer-hairline");
  expect(footerHairline).toBeDefined();
  // Logical 1px hairline; real Windows grid layout can report a fractional
  // height under display DPI scaling (e.g. 0.8 at 125%).
  expect(footerHairline?.height).toBeGreaterThan(0);
  expect(footerHairline?.height).toBeLessThanOrEqual(1.5);

  // Default focus is 取消: Enter safely cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  await app.waitFor("id:confirm-dialog", { state: "gone" });
  expect(app.texts()).toContain("已取消");

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows("id:confirm-dialog")).toBe(true);

  // Two Tabs stay trapped between 取消 and 删除 and wrap back to 取消.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:confirm-dialog", { state: "gone" });
  expect(app.texts()).toContain("已取消");

  // Escape cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:confirm-dialog")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:confirm-dialog", { state: "gone" });
  expect(app.texts()).toContain("已取消");

  // Tab moves from 取消 to 删除, and Enter confirms the destructive action.
  await app.keyboard.press("enter");
  expect(app.shows("id:confirm-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:confirm-dialog", { state: "gone" });
  expect(app.texts()).toContain("已删除");
});

test("shared ConfirmDialog wraps Shift+Tab backwards inside the two-button contract", async () => {
  const app = await open("../tests/.fixture/ConfirmDialogProbe.tsx", { width: 760, height: 600 });
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:confirm-dialog")).toBe(true);

  // Default focus is 取消; Shift+Tab wraps backwards to 删除 and Enter confirms.
  await app.keyboard.press("shift+tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:confirm-dialog", { state: "gone" });
  expect(app.texts()).toContain("已删除");
});
