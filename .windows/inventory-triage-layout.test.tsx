// Wide-desktop layout contract for the inventory artifact triage and filter views.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";
import { hasSnappedBorderWidth } from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

async function createUidSpace(app: TestApp, uid: string) {
  await app.press("id:nav-account");
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
    }
  } else if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
  }
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`layout missing: ${selector}`);
  }
  return box;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

function expectToolbarCard(app: TestApp, selector: string) {
  const style = app.viewStyle(selector);
  expect(style?.backgroundColor?.toLowerCase()).toBe(`${LIGHT.card.toLowerCase()}ff`);
  expect(
    style?.borderColors?.every(
      (color) => color.toLowerCase() === `${LIGHT.border.toLowerCase()}ff`,
    ),
  ).toBe(true);
  expect(hasSnappedBorderWidth(app, style)).toBe(true);
  expect(style?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
}

test("keeps inventory artifact cards, triage rows and farm rules inside the wide content shell", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450903");
  await app.press("id:nav-inventory");
  await app.press("id:inventory-import-toggle");
  await app.type("inventory-file", "tests/data/good-v3-artifact-triage-layout.json");
  await app.press("id:inventory-import-read");
  await app.press("id:inventory-import-preview-123450903");
  await app.press("id:inventory-import-confirm");
  await app.waitUntil(() =>
    app.shows("id:inventory-status-strip >> text:导入的背包快照文件"),
  );

  await app.press("id:inventory-category-artifacts");
  await app.waitUntil(() => app.shows("id:inventory-list"));
  const shell = required(app, "id:launcher-page-shell");
  const cards = [0, 1, 2].map((index) => required(app, `id:inventory-artifact-card-${index}`));
  expect(Math.abs(cards[0].y - cards[1].y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(cards[1].y - cards[2].y)).toBeLessThanOrEqual(0.5);
  expect(cards[0].x).toBeLessThan(cards[1].x);
  expect(cards[1].x).toBeLessThan(cards[2].x);
  expect(cards[2].width).toBeLessThanOrEqual(500.5);
  for (const card of cards) {
    expect(card.x + card.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  }
  const inspector = required(app, "id:inventory-inspector");
  expect(inspector.width).toBe(360);
  expect(inspector.x).toBeGreaterThan(cards[2].x + cards[2].width - 0.5);
  expect(inspector.x + inspector.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  await app.waitFor("id:inventory-inspector-empty");
  expect(app.shows("id:inventory-inspector-name")).toBe(false);
  await app.press("id:inventory-artifact-card-0");
  await app.waitFor("id:inventory-inspector-name");
  expect(required(app, "id:inventory-inspector-icon").width).toBe(64);

  await app.press("id:inventory-artifact-view-triage");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 8 件")),
  );
  const settings = required(app, "id:inventory-triage-settings");
  expect(settings.x + settings.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expectToolbarCard(app, "id:inventory-triage-settings");
  const triageReset = required(app, "id:inventory-triage-reset");
  expect(triageReset.height).toBe(28);
  expect(isTransparentColor(app.viewStyle("id:inventory-triage-reset")?.backgroundColor)).toBe(true);
  expect(isTransparentColor(app.viewStyle("id:inventory-triage-reset")?.borderColors?.[0])).toBe(true);
  expect(app.spanStyle("id:inventory-triage-reset >> text:恢复默认").fontSize).toBe(12);
  expect(app.spanStyle("id:inventory-triage-reset >> text:恢复默认").fontWeight).toBe(500);
  const triageLevel = required(app, "id:inventory-triage-level");
  const triageLevelLabel = required(app, "id:inventory-triage-level-label");
  expect(triageLevel.height).toBe(32);
  expect(Math.abs(centerY(triageLevel) - centerY(triageLevelLabel))).toBeLessThanOrEqual(1);
  expect(Math.abs(triageLevel.x - (triageLevelLabel.x + triageLevelLabel.width) - 6)).toBeLessThanOrEqual(1);
  expect(app.shows("id:inventory-triage-level-label >> text:高等级保护阈值")).toBe(true);
  const triageChip = required(app, "id:inventory-triage-filter-all");
  expect(triageChip.height).toBe(28);
  const triageList = required(app, "id:inventory-triage-list");
  expect(triageList.x + triageList.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const triageCard = required(app, "id:inventory-triage-card-0");
  const triageRules = required(app, "id:inventory-triage-rules-0");
  expect(triageCard.x + triageCard.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(triageRules.x + triageRules.width).toBeLessThanOrEqual(triageCard.x + triageCard.width + 0.5);
  await app.waitFor("id:inventory-inspector-empty");
  await app.press("id:inventory-triage-card-0");
  await app.waitFor("id:inventory-inspector-conclusion");
  expect(app.shows("id:inventory-inspector-conclusion")).toBe(true);

  await app.press("id:inventory-artifact-view-filters");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已合并 13 个配装目标")),
  );
  const filterList = required(app, "id:inventory-filter-list");
  expect(filterList.x + filterList.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const filterSlot = required(app, "id:inventory-filter-slot-0-0");
  expect(filterSlot.x + filterSlot.width).toBeLessThanOrEqual(filterList.x + filterList.width + 0.5);
  const filterCards = [0, 1, 2].map((index) => required(app, `id:inventory-filter-set-${index}`));
  expect(Math.abs(filterCards[0].y - filterCards[1].y)).toBeLessThanOrEqual(0.5);
  expect(filterCards[0].x).toBeLessThan(filterCards[1].x);
  expect(filterCards[1].x).toBeLessThan(filterCards[2].x);

  await app.press("id:inventory-artifact-view-enhance");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("强化推荐 · 共")),
  );
  const enhanceToolbar = required(app, "id:inventory-enhance-toolbar");
  expect(enhanceToolbar.x + enhanceToolbar.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expectToolbarCard(app, "id:inventory-enhance-toolbar");
  const enhanceTarget = required(app, "id:inventory-enhance-target");
  const enhanceTargetLabel = required(app, "id:inventory-enhance-target-label");
  expect(enhanceTarget.height).toBe(32);
  expect(Math.abs(centerY(enhanceTarget) - centerY(enhanceTargetLabel))).toBeLessThanOrEqual(1);
  expect(Math.abs(enhanceTarget.x - (enhanceTargetLabel.x + enhanceTargetLabel.width) - 6)).toBeLessThanOrEqual(1);
  expect(app.shows("id:inventory-enhance-target-label >> text:目标角色")).toBe(true);
  const enhanceSort = required(app, "id:inventory-enhance-sort");
  const enhanceSortLabel = required(app, "id:inventory-enhance-sort-label");
  expect(Math.abs(centerY(enhanceSort) - centerY(enhanceSortLabel))).toBeLessThanOrEqual(1);
  expect(Math.abs(enhanceSort.x - (enhanceSortLabel.x + enhanceSortLabel.width) - 6)).toBeLessThanOrEqual(1);
  expect(app.shows("id:inventory-enhance-sort-label >> text:排序方式")).toBe(true);
  const enhanceRestore = required(app, "id:inventory-enhance-restore-all");
  expect(enhanceRestore.height).toBe(28);
  expect(isTransparentColor(app.viewStyle("id:inventory-enhance-restore-all")?.backgroundColor)).toBe(true);
  expect(isTransparentColor(app.viewStyle("id:inventory-enhance-restore-all")?.borderColors?.[0])).toBe(true);
  expect(app.spanStyle("id:inventory-enhance-restore-all >> text:恢复全部移出").fontSize).toBe(12);
  const enhanceList = required(app, "id:inventory-enhance-list");
  expect(enhanceList.x + enhanceList.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const enhanceCard = required(app, "id:inventory-enhance-card-0");
  expect(enhanceCard.x + enhanceCard.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(enhanceCard.width).toBeLessThanOrEqual(500.5);
  const enhanceRemove = required(app, "id:inventory-enhance-remove-0");
  expect(enhanceRemove.x + enhanceRemove.width).toBeLessThanOrEqual(enhanceCard.x + enhanceCard.width + 0.5);

  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:inventory-enhance-card-0")).toBe(true);
  expect(app.shows("id:inventory-inspector")).toBe(true);
});
