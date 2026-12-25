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
    height: 1000,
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

  // Card keeps the shared card surface by default, the subtle cell surface
  // when nested, and shared clickable states when onPress is provided.
  const nestedBg = resolvedColor(LIGHT.subtleCellBg);
  expect(app.viewStyle("id:card-default")?.backgroundColor?.toLowerCase()).toBe(idleBg);
  expect(app.viewStyle("id:card-nested")?.backgroundColor?.toLowerCase()).toBe(nestedBg);
  expect(app.viewStyle("id:card-action")?.backgroundColor?.toLowerCase()).toBe(idleBg);
  await app.press("id:card-action");
  expect(app.texts()).toContain("点击卡片 1");

  // Button supports a trailing affordance icon without changing the label.
  expect(app.shows("id:button-trailing >> text:筛选")).toBe(true);
  expect(app.shows("id:button-trailing")).toBe(true);

  // SelectControl dense keeps the compact subtle trigger and menu test ids.
  expect(app.viewStyle("id:dense-select")?.backgroundColor?.toLowerCase()).toBe(nestedBg);
  expect(app.shows("id:dense-select >> text:选项 A")).toBe(true);
  await app.press("id:dense-select");
  expect(app.shows("id:dense-menu")).toBe(true);
  expect(app.shows("id:dense-option-b")).toBe(true);
  await app.press("id:dense-option-b");
  expect(app.shows("id:dense-menu")).toBe(false);
  expect(app.shows("id:dense-select >> text:选项 B")).toBe(true);

  // Pagination shows first/last pages, the current page's neighbors and
  // ellipses for long lists, exposes aria-current on the page and jumps directly.
  expect(app.shows("id:probe-pager")).toBe(true);
  for (const page of [1, 48, 49, 50, 51, 52, 100]) {
    expect(app.shows(`id:probe-pager-page-${page}`)).toBe(true);
  }
  for (const page of [10, 47, 53, 99]) {
    expect(app.shows(`id:probe-pager-page-${page}`)).toBe(false);
  }
  expect(app.texts().filter((text) => text === "…").length).toBe(4);
  expect(app.texts()).toContain("第 50/100 页");
  expect(app.viewStyle("id:probe-pager-page-50")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(app.viewStyle("id:probe-pager-page-49")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  const currentPage = app.accessibility("id:probe-pager-page-50");
  if (!currentPage) {
    throw new Error("current page accessibility node missing");
  }
  expect(currentPage.role).toBe("button");
  expect(currentPage.name).toBe("第 50 页，当前页");
  expect(currentPage.current).toBe("page");
  expect(currentPage.selected).toBe(true);
  const otherPage = app.accessibility("id:probe-pager-page-49");
  if (!otherPage) {
    throw new Error("adjacent page accessibility node missing");
  }
  expect(otherPage.name).toBe("第 49 页");
  expect(otherPage.selected).toBe(false);
  expect(otherPage.current ?? null).toBe(null);

  // A 280px-wide container wraps the long pager without squeezing buttons.
  const narrowBox = required(app, "id:pagination-narrow");
  for (const page of [1, 48, 49, 50, 51, 52, 100]) {
    const button = required(app, `id:probe-narrow-pager-page-${page}`);
    expect(button.width).toBeGreaterThanOrEqual(35.5);
    expect(button.height).toBeGreaterThanOrEqual(35.5);
    expect(button.x).toBeGreaterThanOrEqual(narrowBox.x - 0.5);
    expect(button.x + button.width).toBeLessThanOrEqual(narrowBox.x + narrowBox.width + 0.5);
  }
  const narrowPrev = required(app, "id:probe-narrow-prev");
  const narrowNext = required(app, "id:probe-narrow-next");
  expect(narrowPrev.x).toBeGreaterThanOrEqual(narrowBox.x - 0.5);
  expect(narrowPrev.x + narrowPrev.width).toBeLessThanOrEqual(narrowBox.x + narrowBox.width + 0.5);
  expect(narrowNext.x).toBeGreaterThanOrEqual(narrowBox.x - 0.5);
  expect(narrowNext.x + narrowNext.width).toBeLessThanOrEqual(narrowBox.x + narrowBox.width + 0.5);

  await app.press("id:probe-pager-page-100");
  expect(app.texts()).toContain("第 100/100 页");
  expect(app.shows("id:probe-pager-page-1")).toBe(true);
  expect(app.shows("id:probe-pager-page-96")).toBe(true);
  expect(app.shows("id:probe-pager-page-100")).toBe(true);
  expect(app.shows("id:probe-pager-page-50")).toBe(false);
  expect(app.accessibility("id:probe-pager-page-100")?.current).toBe("page");

  await app.press("id:probe-pager-page-1");
  expect(app.texts()).toContain("第 1/100 页");
  expect(app.shows("id:probe-pager-page-1")).toBe(true);
  expect(app.shows("id:probe-pager-page-2")).toBe(true);
  expect(app.shows("id:probe-pager-page-100")).toBe(true);
  expect(app.shows("id:probe-pager-page-48")).toBe(false);
  expect(app.accessibility("id:probe-pager-prev")?.disabled).toBe(true);
});
