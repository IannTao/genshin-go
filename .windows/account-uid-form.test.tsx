// Real Windows contract for the account local UID create form: the design
// `account-uiux-plan-b-v5.html` footer is an inline label + input + button row,
// so the page composes InlineField + TextInput instead of a stacked
// CompactField, while keeping validation copy, test IDs and creation behavior.
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../ui/design/tokens";
import { hasSnappedBorderWidth } from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) throw new Error(`layout missing: ${selector}`);
  return layout;
}

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

test("account local UID form stays inline and bounded in light and dark themes", async () => {
  const app = await open("../App.tsx", {
    width: 1080,
    height: 1000,
    colorScheme: "light",
  });
  await app.press("id:nav-account");
  await app.waitFor("id:account-overview-empty");
  if (!app.shows("id:game-uid")) {
    await app.press("id:account-empty-create");
  }
  await app.waitFor("id:game-uid");

  expect(app.shows("id:game-uid-label >> text:新建本地 UID")).toBe(true);
  expect(app.shows("id:game-uid-field >> label:新建本地 UID")).toBe(true);
  const field = required(app, "id:game-uid-field");
  const label = required(app, "id:game-uid-label");
  const shell = required(app, "id:game-uid-shell");
  const button = required(app, "id:account-create-uid");

  // Inline field: label and 36px design input share one centered line with a
  // 6px gap; the button aligns on the same row and the input stays width-bounded.
  const labelCenter = label.y + label.height / 2;
  const shellCenter = shell.y + shell.height / 2;
  expect(Math.abs(labelCenter - shellCenter)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(label.x - field.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(shell.x - (label.x + label.width) - 6)).toBeLessThanOrEqual(1.5);
  expect(shell.x + shell.width).toBeLessThanOrEqual(field.x + field.width + 0.5);
  expect(Math.abs(button.y + button.height / 2 - shellCenter)).toBeLessThanOrEqual(1.5);
  expect(button.x).toBeGreaterThanOrEqual(shell.x + shell.width + 6);
  expect(shell.width).toBeGreaterThanOrEqual(160);

  const labelStyle = app.spanStyle("id:game-uid-label >> text:新建本地 UID");
  expect(labelStyle.fontSize).toBe(12);
  expect(labelStyle.fontWeight).toBe(500);
  expect(labelStyle.color.toLowerCase()).toBe(resolvedColor(LIGHT.mutedInk));
  const shellStyle = app.viewStyle("id:game-uid-shell");
  expect(shell.height).toBe(36);
  expect(shellStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(
    shellStyle?.borderColors?.every(
      (color) => color.toLowerCase() === resolvedColor(LIGHT.border),
    ),
  ).toBe(true);
  expect(hasSnappedBorderWidth(app, shellStyle)).toBe(true);
  expect(shellStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(button.height).toBe(36);
  expect(app.shows("id:account-create-uid >> text:新建")).toBe(true);
  expect(app.enabled("id:account-create-uid")).toBe(false);

  // Invalid input keeps the original error copy below the inline row and does
  // not shift label/input alignment; clearing restores the valid draft flow.
  await app.type("game-uid", "12345678");
  await app.waitFor("id:game-uid-error");
  expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
  const error = required(app, "id:game-uid-error");
  expect(error.y).toBeGreaterThanOrEqual(shell.y + shell.height);
  expect(app.shows("id:game-uid-clear")).toBe(true);
  expect(app.enabled("id:account-create-uid")).toBe(false);
  await app.clear("game-uid");
  await app.type("game-uid", "123456789");
  expect(app.enabled("id:account-create-uid")).toBe(true);

  // Dark theme follows the shared semantic tokens.
  await app.setColorScheme("dark");
  await app.wait(120);
  expect(
    app.spanStyle("id:game-uid-label >> text:新建本地 UID").color.toLowerCase(),
  ).toBe(resolvedColor(DARK.mutedInk));
  expect(
    app.viewStyle("id:game-uid-shell")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(DARK.card));
  await app.setColorScheme("light");
  await app.wait(120);

  // Creating the UID still persists and selects its data space.
  await app.press("id:account-create-uid");
  await app.waitUntil(() =>
    app.shows("id:account-active-uid >> text:UID 123456789"),
  );
}, 60000);
