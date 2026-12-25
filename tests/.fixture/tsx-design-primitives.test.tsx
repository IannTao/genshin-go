import { expect, open, test } from "nsh/test";
import { LIGHT, alertColors } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`probe layout missing: ${selector}`);
  }
  return layout;
}

test("shared PropertyRow, NoticeBanner and SelectableButton primitives keep their contract", async () => {
  const app = await open("./DesignPrimitivesProbe.tsx", {
    width: 720,
    height: 600,
    colorScheme: "light",
  });

  expect(app.shows("id:design-probe")).toBe(true);
  expect(app.shows("id:property-regular >> text:规则标签")).toBe(true);
  expect(app.shows("id:property-regular-value")).toBe(true);
  expect(app.shows("id:property-compact >> text:紧凑标签")).toBe(true);
  expect(app.shows("id:property-compact-value")).toBe(true);
  expect(app.shows("id:property-stacked >> text:堆叠标签")).toBe(true);
  expect(app.shows("id:property-stacked-value")).toBe(true);
  const texts = app.texts();
  for (const value of ["规则标签", "12345", "紧凑标签", "67890", "堆叠标签", "42"]) {
    expect(texts).toContain(value);
  }

  // Row variants share the 96px label spine with a 12px column gap.
  for (const prefix of ["property-regular", "property-compact"]) {
    const label = required(app, `id:${prefix}-label`);
    const value = required(app, `id:${prefix}-value`);
    expect(label.width).toBe(96);
    expect(value.x).toBeGreaterThanOrEqual(label.x + label.width + 11.5);
  }
  // Stacked compact layout keeps the value under the label for narrow card grids.
  const stackedLabel = required(app, "id:property-stacked-label");
  const stackedValue = required(app, "id:property-stacked-value");
  expect(stackedValue.y).toBeGreaterThanOrEqual(stackedLabel.y + stackedLabel.height - 0.5);

  // NoticeBanner renders through AlertBanner with mapped tone and hides null notices.
  expect(app.shows("id:notice-warning >> text:警告提示")).toBe(true);
  expect(app.shows("id:notice-empty")).toBe(false);
  expect(app.viewStyle("id:notice-warning")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(alertColors(LIGHT, "warning").background),
  );

  // SelectableButton marks selection through the shared navActive surface.
  const selectedBg = resolvedColor(LIGHT.navActiveBg);
  const idleBg = resolvedColor(LIGHT.card);
  expect(app.viewStyle("id:selectable-a")?.backgroundColor?.toLowerCase()).toBe(selectedBg);
  expect(app.viewStyle("id:selectable-b")?.backgroundColor?.toLowerCase()).toBe(idleBg);
  await app.press("id:selectable-b");
  expect(app.viewStyle("id:selectable-a")?.backgroundColor?.toLowerCase()).toBe(idleBg);
  expect(app.viewStyle("id:selectable-b")?.backgroundColor?.toLowerCase()).toBe(selectedBg);
});
