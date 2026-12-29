// Headless TSX contract for the shared filter-toolbar primitives introduced by
// issue 330 Phase 1: ToolbarCard/FilterBar/ToolbarGroup, InlineField, FilterChip
// `.chip` spec with optional icon, and the xs ghost toolbar reset button.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../ui/design/tokens";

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

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

test("shared filter-toolbar primitives keep the design contract", async () => {
  const app = await open("./ToolbarPrimitivesProbe.tsx", {
    width: 900,
    height: 700,
    colorScheme: "light",
  });
  await app.wait(80);

  const card = required(app, "id:probe-toolbar");
  const cardStyle = app.viewStyle("id:probe-toolbar");
  expect(cardStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(
    cardStyle?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(LIGHT.border)),
  ).toBe(true);
  expect(cardStyle?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(cardStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);

  const left = required(app, "id:probe-toolbar-left");
  const right = required(app, "id:probe-toolbar-right");
  // ToolbarCard padding is 10px 14px and the right group is pinned right by
  // margin-left: auto / space-between.
  expect(Math.abs(left.x - card.x - 15)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(card.x + card.width - (right.x + right.width) - 15)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(left.y - card.y - 11)).toBeLessThanOrEqual(1.5);
  expect(right.x).toBeGreaterThan(left.x + left.width);

  // `.chip` spec: 28px height, radius 6, 12px/500 label, optional 14px icon,
  // selected navActiveBg/navActiveInk and unselected bodyInk.
  const chip = required(app, "id:probe-chip");
  expect(chip.height).toBe(28);
  const chipStyle = app.viewStyle("id:probe-chip");
  expect(chipStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(chipStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(chipStyle?.borderWidths?.every((width) => width === 1)).toBe(true);
  const chipLabel = app.spanStyle("id:probe-chip >> text:仅隐藏");
  expect(chipLabel.fontSize).toBe(12);
  expect(chipLabel.fontWeight).toBe(500);
  expect(chipLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.bodyInk));
  const chipIcon = required(app, "id:probe-chip-icon");
  expect(chipIcon.width).toBe(14);
  expect(chipIcon.height).toBe(14);
  expect(app.shows("id:probe-chip-icon")).toBe(true);

  const selectedChip = required(app, "id:probe-chip-selected");
  expect(selectedChip.height).toBe(28);
  expect(app.viewStyle("id:probe-chip-selected")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  const selectedLabel = app.spanStyle("id:probe-chip-selected >> text:仅委托任务");
  expect(selectedLabel.fontSize).toBe(12);
  expect(selectedLabel.fontWeight).toBe(500);
  expect(selectedLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.navActiveInk));
  expect(app.shows("id:probe-chip-selected-icon")).toBe(true);

  await app.press("id:probe-chip");
  expect(app.viewStyle("id:probe-chip")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(app.spanStyle("id:probe-chip >> text:仅隐藏").color.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveInk),
  );

  // InlineField: 12px/500 label shares the control's center line with a 6px gap.
  const inlineLabel = required(app, "id:probe-inline-label");
  const select = required(app, "id:probe-select");
  expect(select.height).toBe(32);
  expect(Math.abs(centerY(inlineLabel) - centerY(select))).toBeLessThanOrEqual(1);
  expect(Math.abs(select.x - (inlineLabel.x + inlineLabel.width) - 6)).toBeLessThanOrEqual(1);
  const inlineLabelStyle = app.spanStyle("id:probe-inline-label >> text:排序");
  expect(inlineLabelStyle.fontSize).toBe(12);
  expect(inlineLabelStyle.fontWeight).toBe(500);
  expect(inlineLabelStyle.color.toLowerCase()).toBe(resolvedColor(LIGHT.mutedInk));

  // Toolbar search uses the shared 32px sm input, exact 210px width token and
  // the same inline label alignment; placeholder matches the design copy.
  const searchLabel = required(app, "id:probe-search-label");
  const searchShell = required(app, "id:probe-search-shell");
  expect(Math.abs(searchShell.width - 210)).toBeLessThanOrEqual(1.5);
  expect(searchShell.height).toBe(32);
  expect(Math.abs(centerY(searchLabel) - centerY(searchShell))).toBeLessThanOrEqual(1);
  expect(Math.abs(searchShell.x - (searchLabel.x + searchLabel.width) - 6)).toBeLessThanOrEqual(1);
  expect(app.shows("text:名称、描述或编号")).toBe(true);

  // xs ghost toolbar reset: 28px tall, transparent surface/border, 12px/500 ink.
  const reset = required(app, "id:probe-reset");
  expect(reset.height).toBe(28);
  const resetStyle = app.viewStyle("id:probe-reset");
  expect(isTransparentColor(resetStyle?.backgroundColor)).toBe(true);
  expect(isTransparentColor(resetStyle?.borderColors?.[0])).toBe(true);
  const resetLabel = app.spanStyle("id:probe-reset >> text:重置");
  expect(resetLabel.fontSize).toBe(12);
  expect(resetLabel.fontWeight).toBe(500);
  expect(resetLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.ink));

  // Compact FilterBar variant keeps 10px 12px padding, 8px gap and the same
  // card surface/radius/border, with trailing group margin-left auto.
  const bar = required(app, "id:probe-filter-bar");
  const barStyle = app.viewStyle("id:probe-filter-bar");
  expect(barStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(barStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const barLeft = required(app, "id:probe-filter-bar-left");
  const barRight = required(app, "id:probe-filter-bar-right");
  expect(Math.abs(barLeft.x - bar.x - 13)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(bar.y + bar.height - (barRight.y + barRight.height) - 10)).toBeLessThanOrEqual(1.5);
  expect(barRight.x).toBeGreaterThan(barLeft.x + barLeft.width);

  // Legacy stacked CompactField stays intact for non-toolbar dense rows.
  const stackedLabel = required(app, "id:probe-compact-label");
  const stackedControl = required(app, "id:probe-compact-control");
  expect(stackedControl.y).toBeGreaterThanOrEqual(stackedLabel.y + stackedLabel.height - 0.5);
});
