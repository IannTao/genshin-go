// Headless TSX contract for the shared filter-toolbar primitives from issue
// 330 Phase 1 + Phase 2 Batch 0: ToolbarCard/FilterBar/ToolbarGroup,
// InlineField, FilterChip `.chip` + `.gg-pill-btn` variants, Button sm/xs
// sizes, the B-05 220px filter-bar search token and the xs ghost reset button.
import { expect, open, test } from "nsh/test";
import {
  BUTTON_SM_HEIGHT,
  BUTTON_SM_PADDING_X,
  FILTER_BAR_SEARCH_WIDTH_220,
  TOOLBAR_PILL_GAP,
  TOOLBAR_PILL_HEIGHT,
  TOOLBAR_PILL_PADDING_X,
} from "../../ui/design/spacing";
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
    platform: "windows",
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
  // Layout coordinates snap to the Windows device grid, so tolerate <1px.
  expect(Math.abs(chipIcon.width - 14)).toBeLessThanOrEqual(0.8);
  expect(Math.abs(chipIcon.height - 14)).toBeLessThanOrEqual(0.8);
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

  // Phase 2 Batch 0 tokens stay pinned to the design measurements.
  expect(TOOLBAR_PILL_HEIGHT).toBe(28);
  expect(TOOLBAR_PILL_PADDING_X).toBe(10);
  expect(TOOLBAR_PILL_GAP).toBe(4);
  expect(FILTER_BAR_SEARCH_WIDTH_220).toBe(220);
  expect(BUTTON_SM_HEIGHT).toBe(28);
  expect(BUTTON_SM_PADDING_X).toBe(10);

  // W-06 `.gg-pill-btn`: 28px transparent pill, 10px horizontal padding, 6px
  // radius, 1px transparent border, 13px/400 mutedInk label, 4px gap and a 14px
  // optional icon; hover is navHoverBg + ink.
  const pill = required(app, "id:probe-pill");
  expect(pill.height).toBe(28);
  const pillStyle = app.viewStyle("id:probe-pill");
  expect(isTransparentColor(pillStyle?.backgroundColor)).toBe(true);
  expect(isTransparentColor(pillStyle?.borderColors?.[0])).toBe(true);
  expect(pillStyle?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(pillStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const pillLabel = app.spanStyle("id:probe-pill >> text:全部");
  expect(pillLabel.fontSize).toBe(13);
  expect(pillLabel.fontWeight).toBe(400);
  expect(pillLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.mutedInk));
  const pillIcon = required(app, "id:probe-pill-icon");
  expect(Math.abs(pillIcon.width - 14)).toBeLessThanOrEqual(0.8);
  expect(Math.abs(pillIcon.height - 14)).toBeLessThanOrEqual(0.8);
  expect(Math.abs(pillIcon.x - pill.x - 11)).toBeLessThanOrEqual(1.5);
  const pillText = required(app, "id:probe-pill >> text:全部");
  expect(Math.abs(pillText.x - (pillIcon.x + pillIcon.width) - 4)).toBeLessThanOrEqual(1.5);

  // Selected pill keeps navActiveBg/navActiveInk, reveals the 1px border and
  // lifts the label weight to 500.
  const selectedPill = required(app, "id:probe-pill-selected");
  expect(selectedPill.height).toBe(28);
  const selectedPillStyle = app.viewStyle("id:probe-pill-selected");
  expect(selectedPillStyle?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(
    selectedPillStyle?.borderColors?.every(
      (color) => color.toLowerCase() === resolvedColor(LIGHT.border),
    ),
  ).toBe(true);
  expect(selectedPillStyle?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(selectedPillStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const selectedPillLabel = app.spanStyle("id:probe-pill-selected >> text:5星");
  expect(selectedPillLabel.fontSize).toBe(13);
  expect(selectedPillLabel.fontWeight).toBe(500);
  expect(selectedPillLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.navActiveInk));

  // Pill disabled state blocks interaction and lowers opacity like shared controls.
  const disabledPill = required(app, "id:probe-pill-disabled");
  expect(disabledPill.height).toBe(28);
  expect(app.accessibility("id:probe-pill-disabled")?.disabled).toBe(true);
  expect(app.viewStyle("id:probe-pill-disabled")?.opacity).toBe(0.5);

  // Hover on a non-selected pill switches surface to navHoverBg and label ink.
  await app.hover("id:probe-pill");
  await app.wait(40);
  expect(app.viewStyle("id:probe-pill")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navHoverBg),
  );
  expect(app.spanStyle("id:probe-pill >> text:全部").color.toLowerCase()).toBe(
    resolvedColor(LIGHT.ink),
  );
  // Hover on a selected pill keeps the selected surface and ink.
  await app.hover("id:probe-pill-selected");
  await app.wait(40);
  expect(app.viewStyle("id:probe-pill-selected")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(
    app.spanStyle("id:probe-pill-selected >> text:5星").color.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.navActiveInk));

  // Profile `.gg-btn.is-sm`: 28px height, 10px horizontal padding, 13px/500
  // label; existing xs reset contract above stays 12px.
  const smButton = required(app, "id:probe-button-sm");
  expect(smButton.height).toBe(28);
  const smLabel = app.spanStyle("id:probe-button-sm >> text:应用");
  expect(smLabel.fontSize).toBe(13);
  expect(smLabel.fontWeight).toBe(500);
  const smText = required(app, "id:probe-button-sm >> text:应用");
  expect(Math.abs(smText.x - smButton.x - 11)).toBeLessThanOrEqual(1.5);

  // B-05 `.filter-bar` search consumes the 220px token on a 32px sm input.
  const filterSearchLabel = required(app, "id:probe-filter-search-label");
  const filterSearchShell = required(app, "id:probe-filter-search-shell");
  expect(Math.abs(filterSearchShell.width - 220)).toBeLessThanOrEqual(1.5);
  expect(filterSearchShell.height).toBe(32);
  expect(Math.abs(centerY(filterSearchLabel) - centerY(filterSearchShell))).toBeLessThanOrEqual(1);
  expect(
    Math.abs(filterSearchShell.x - (filterSearchLabel.x + filterSearchLabel.width) - 6),
  ).toBeLessThanOrEqual(1);
  expect(app.shows("text:按名称、词条或角色搜索")).toBe(true);

  // Legacy stacked CompactField stays intact for non-toolbar dense rows.
  const stackedLabel = required(app, "id:probe-compact-label");
  const stackedControl = required(app, "id:probe-compact-control");
  expect(stackedControl.y).toBeGreaterThanOrEqual(stackedLabel.y + stackedLabel.height - 0.5);
});
