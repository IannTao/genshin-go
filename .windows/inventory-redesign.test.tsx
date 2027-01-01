// Wide-desktop contract for the inventory scheme A redesign: master-detail
// inspector, illustrated artifact set popover, dual grid/table views, secure
// export confirm dialog and the snapshot compare tab.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";
import {
  expectPageHeaderActionRow,
  hasSnappedBorderWidth,
} from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

function requireLayout(app: TestApp, testID: string) {
  const layout = app.layout(testID);
  if (!layout) throw new Error(`missing layout: ${testID}`);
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

async function importSnapshot(app: TestApp, file: string, uid: string) {
  await app.press("id:inventory-import-toggle");
  await app.waitFor("id:inventory-import-panel");
  await app.clear("inventory-file");
  await app.type("inventory-file", file);
  await app.press("id:inventory-import-read");
  if (!app.shows(`id:inventory-import-preview-${uid}`)) {
    await app.waitFor(`id:inventory-import-preview-${uid}`);
  }
  await app.press(`id:inventory-import-preview-${uid}`);
  await app.press("id:inventory-import-confirm");
  await app.waitFor("id:inventory-import-panel", { state: "gone" });
}

test("keeps the inventory redesign contracts in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450901");
  await app.press("id:nav-inventory");
  await importSnapshot(app, "tests/data/good-v3-inventory.json", "123450901");
  await app.waitUntil(() =>
    app.shows("id:inventory-status-strip >> text:导入的背包快照文件"),
  );

  // NSH 0.12 PageHeader contract: the three header actions stay on one row and
  // the category tabs start directly below the single-line title row (no +48px
  // wrap shift that pushes the tabs, filter bar, status strip and list down).
  await app.waitFor("id:inventory-category-tabs");
  expectPageHeaderActionRow(app, [
    "inventory-export-snapshot",
    "inventory-import-toggle",
    "inventory-sync-toggle",
  ]);
  const inventoryHeader = requireLayout(app, "id:launcher-page-title");
  const inventoryTabs = requireLayout(app, "id:inventory-category-tabs");
  const firstContentGap = inventoryTabs.y - (inventoryHeader.y + inventoryHeader.height);
  expect(firstContentGap).toBeGreaterThanOrEqual(0);
  expect(firstContentGap).toBeLessThanOrEqual(16);

  // B-05 main filter bar: compact 10px 12px ToolbarCard surface, 220px sm
  // search, inline FilterChip groups, sort select and icon view switcher on a
  // single row, with reset revealed only while a filter is active.
  await app.waitFor("id:inventory-toolbar");
  const weaponToolbar = requireLayout(app, "id:inventory-toolbar");
  const weaponToolbarStyle = app.viewStyle("id:inventory-toolbar");
  expect(weaponToolbarStyle?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.card.toLowerCase()}ff`,
  );
  expect(
    weaponToolbarStyle?.borderColors?.every(
      (color) => color.toLowerCase() === `${LIGHT.border.toLowerCase()}ff`,
    ),
  ).toBe(true);
  expect(hasSnappedBorderWidth(app, weaponToolbarStyle)).toBe(true);
  expect(weaponToolbarStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const weaponToolbarLeft = requireLayout(app, "id:inventory-toolbar-left");
  const weaponToolbarRight = requireLayout(app, "id:inventory-toolbar-right");
  expect(Math.abs(weaponToolbarLeft.x - weaponToolbar.x - 13)).toBeLessThanOrEqual(2);
  expect(
    Math.abs(
      weaponToolbar.x +
        weaponToolbar.width -
        (weaponToolbarRight.x + weaponToolbarRight.width) -
        13,
    ),
  ).toBeLessThanOrEqual(2);
  expect(Math.abs(weaponToolbarLeft.y - weaponToolbar.y - 11)).toBeLessThanOrEqual(2);
  expect(weaponToolbarRight.x).toBeGreaterThan(
    weaponToolbarLeft.x + weaponToolbarLeft.width,
  );
  expect(app.shows("id:inventory-filter-reset")).toBe(false);

  const searchShell = requireLayout(app, "id:inventory-search-shell");
  expect(Math.abs(searchShell.width - 220)).toBeLessThanOrEqual(1.5);
  expect(searchShell.height).toBe(32);
  expect(app.shows("text:按名称、词条或角色搜索")).toBe(true);
  const rarityAll = requireLayout(app, "id:inventory-filter-rarity-all");
  expect(rarityAll.height).toBe(28);
  expect(app.shows("id:inventory-filter-rarity-all >> text:全部星级")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-all >> text:全类型")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-sword >> text:单手剑")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-claymore >> text:双手剑")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-polearm >> text:长柄武器")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-bow >> text:弓")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-catalyst >> text:法器")).toBe(true);
  const claymoreChip = requireLayout(app, "id:inventory-filter-weapon-type-claymore");
  expect(claymoreChip.height).toBe(28);
  const lockedChip = requireLayout(app, "id:inventory-filter-locked-locked");
  expect(lockedChip.height).toBe(28);
  expect(app.shows("id:inventory-filter-locked-locked-icon")).toBe(true);
  expect(
    Math.abs(requireLayout(app, "id:inventory-filter-locked-locked-icon").width - 14),
  ).toBeLessThanOrEqual(1);
  expect(app.shows("id:inventory-filter-locked-locked >> text:已锁定")).toBe(true);
  expect(app.shows("id:inventory-filter-equipped-equipped >> text:已装备")).toBe(true);
  expect(app.spanStyle("id:inventory-filter-equipped-equipped >> text:已装备").fontSize).toBe(12);
  expect(app.spanStyle("id:inventory-filter-equipped-equipped >> text:已装备").fontWeight).toBe(500);

  const sortSelect = requireLayout(app, "id:inventory-order");
  expect(sortSelect.height).toBe(32);
  expect(app.shows("id:inventory-order >> text:按品质")).toBe(true);
  const viewSwitch = requireLayout(app, "id:inventory-view");
  const toolbarRow = [
    searchShell,
    rarityAll,
    requireLayout(app, "id:inventory-filter-weapon-type-all"),
    claymoreChip,
    lockedChip,
    requireLayout(app, "id:inventory-filter-equipped-equipped"),
    sortSelect,
    viewSwitch,
  ];
  for (const control of toolbarRow) {
    expect(Math.abs(centerY(control) - centerY(searchShell))).toBeLessThanOrEqual(2);
  }
  expect(Math.abs(lockedChip.y - requireLayout(app, "id:inventory-filter-equipped-equipped").y)).toBeLessThanOrEqual(1);

  await app.press("id:inventory-order");
  await app.waitFor("id:inventory-order-menu");
  expect(app.shows("id:inventory-sort-rarity >> text:按品质")).toBe(true);
  expect(app.shows("id:inventory-sort-name >> text:按名称")).toBe(true);
  expect(app.shows("id:inventory-sort-level >> text:按等级")).toBe(true);
  await app.press("id:inventory-sort-name");
  await app.waitFor("id:inventory-order >> text:按名称");
  await app.press("id:inventory-order");
  await app.waitFor("id:inventory-order-menu");
  await app.press("id:inventory-sort-rarity");
  await app.waitFor("id:inventory-order >> text:按品质");

  await app.press("id:inventory-filter-weapon-type-bow");
  await app.waitUntil(() => app.texts().some((text) => text.includes("共 1 项")));
  expect(app.shows("id:inventory-weapon-card-1")).toBe(false);
  expect(app.accessibility("id:inventory-filter-weapon-type-bow")?.selected).toBe(true);
  expect(app.shows("id:inventory-filter-reset")).toBe(true);
  const weaponReset = requireLayout(app, "id:inventory-filter-reset");
  expect(weaponReset.height).toBe(28);
  expect(isTransparentColor(app.viewStyle("id:inventory-filter-reset")?.backgroundColor)).toBe(true);
  expect(isTransparentColor(app.viewStyle("id:inventory-filter-reset")?.borderColors?.[0])).toBe(true);
  expect(app.spanStyle("id:inventory-filter-reset >> text:重置").fontSize).toBe(12);
  expect(app.spanStyle("id:inventory-filter-reset >> text:重置").fontWeight).toBe(500);
  expect(Math.abs(centerY(weaponReset) - centerY(sortSelect))).toBeLessThanOrEqual(2);
  await app.press("id:inventory-filter-reset");
  await app.waitUntil(
    () => app.shows("id:inventory-filter-reset") === false && app.shows("id:inventory-weapon-card-1"),
  );
  expect(app.accessibility("id:inventory-filter-weapon-type-all")?.selected).toBe(true);
  expect(app.texts().some((text) => text.includes("共 4 项"))).toBe(true);

  // Materials keep the B-05 search/rarity/sort/view row but hide the weapon
  // type and lock/equipment status chips.
  await app.press("id:inventory-category-materials");
  await app.waitFor("id:inventory-material-card-0");
  expect(app.shows("id:inventory-filter-rarity-all")).toBe(true);
  expect(app.shows("id:inventory-search-shell")).toBe(true);
  expect(app.shows("id:inventory-order >> text:按品质")).toBe(true);
  expect(app.shows("id:inventory-filter-locked-locked")).toBe(false);
  expect(app.shows("id:inventory-filter-equipped-equipped")).toBe(false);
  expect(app.shows("id:inventory-filter-weapon-type-all")).toBe(false);
  expect(app.shows("id:inventory-filter-slot-all")).toBe(false);
  await app.press("id:inventory-category-weapons");
  await app.waitFor("id:inventory-weapon-card-0");

  await app.press("id:inventory-category-artifacts");
  await app.waitFor("id:inventory-list");
  expect(app.shows("id:inventory-inspector")).toBe(true);
  await app.waitFor("id:inventory-inspector-empty");
  expect(app.shows("id:inventory-inspector-name")).toBe(false);
  await app.press("id:inventory-artifact-card-0");
  await app.waitFor("id:inventory-inspector-name");
  expect(app.layout("id:inventory-inspector-icon")?.width).toBe(64);
  expect(app.texts()).not.toContain("元素类型");
  expect(app.shows("id:inventory-filter-rarity")).toBe(true);
  expect(app.shows("id:inventory-filter-slot")).toBe(true);
  expect(app.shows("id:inventory-filter-locked")).toBe(true);
  expect(app.shows("id:inventory-filter-equipped")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-all")).toBe(false);
  expect(app.shows("id:inventory-filter-slot-all >> text:全部位")).toBe(true);
  expect(app.shows("id:inventory-artifact-filters")).toBe(false);
  const artifactToolbar = requireLayout(app, "id:inventory-toolbar");
  expect(app.viewStyle("id:inventory-toolbar")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.card.toLowerCase()}ff`,
  );
  const setTrigger = requireLayout(app, "id:inventory-set-filter");
  expect(setTrigger.height).toBe(32);
  expect(app.shows("id:inventory-set-filter >> text:套装")).toBe(true);
  const artifactRow = [
    requireLayout(app, "id:inventory-search-shell"),
    requireLayout(app, "id:inventory-filter-rarity-all"),
    requireLayout(app, "id:inventory-filter-slot-all"),
    setTrigger,
    requireLayout(app, "id:inventory-filter-locked-locked"),
    requireLayout(app, "id:inventory-filter-equipped-equipped"),
    requireLayout(app, "id:inventory-order"),
    requireLayout(app, "id:inventory-view"),
  ];
  for (const control of artifactRow) {
    expect(control.y).toBeGreaterThanOrEqual(artifactToolbar.y);
    expect(control.y + control.height).toBeLessThanOrEqual(
      artifactToolbar.y + artifactToolbar.height + 0.5,
    );
    expect(Math.abs(centerY(control) - centerY(artifactRow[0]))).toBeLessThanOrEqual(2);
  }

  // Custom illustrated set popover: all option, flower icon, count/check, Esc restores focus.
  await app.press("id:inventory-set-filter");
  await app.waitFor("id:inventory-set-popover");
  expect(app.shows("id:inventory-set-option-all >> text:全部套装")).toBe(true);
  expect(app.shows("id:inventory-set-option-GladiatorsFinale")).toBe(true);
  expect(app.layout("id:inventory-set-option-GladiatorsFinale-icon")?.width).toBe(24);
  expect(app.shows("id:inventory-set-option-GladiatorsFinale >> text:1 件")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:inventory-set-popover", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:inventory-set-popover");
  await app.press("id:inventory-category-weapons");
  await app.waitFor("id:inventory-set-popover", { state: "gone" });
  await app.press("id:inventory-category-artifacts");
  await app.waitFor("id:inventory-list");

  await app.press("id:inventory-set-filter");
  await app.waitFor("id:inventory-set-popover");
  await app.press("id:inventory-set-option-GladiatorsFinale");
  await app.waitFor("id:inventory-set-popover", { state: "gone" });
  expect(app.shows("id:inventory-set-filter-icon")).toBe(true);
  expect(app.shows("id:inventory-set-option-GladiatorsFinale-check")).toBe(false);
  expect(app.shows("id:inventory-filter-reset")).toBe(true);
  await app.press("id:inventory-filter-reset");
  await app.waitUntil(() => app.shows("id:inventory-filter-reset") === false);
  await app.waitFor("id:inventory-list");
  expect(app.shows("id:inventory-set-filter-icon")).toBe(false);
  expect(app.accessibility("id:inventory-filter-locked-locked")?.selected).toBe(false);
  expect(app.accessibility("id:inventory-filter-equipped-equipped")?.selected).toBe(false);

  // Dual grid / DataTable views with selected row surface.
  await app.press("id:inventory-view-table");
  await app.waitFor("id:inventory-table");
  expect(app.layout("id:inventory-table-head")?.height).toBe(36);
  expect(Math.abs((app.layout("id:inventory-artifact-row-0")?.height ?? 0) - 38)).toBeLessThanOrEqual(1);
  await app.press("id:inventory-artifact-row-1");
  expect(app.accessibility("id:inventory-artifact-row-1")?.selected).toBe(true);
  await app.press("id:inventory-view-grid");
  await app.waitFor("id:inventory-list");

  // Export summary confirm dialog: default focus is Cancel, Enter cancels and restores focus.
  await app.press("id:inventory-export-snapshot");
  await app.waitFor("id:inventory-export-dialog");
  expect(app.shows("id:inventory-export-summary")).toBe(true);
  expect(app.texts()).toContain("导出 UID 123450901 的背包快照？");
  await app.keyboard.press("enter");
  await app.waitFor("id:inventory-export-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:inventory-export-dialog");
  await app.keyboard.press("escape");
  await app.waitFor("id:inventory-export-dialog", { state: "gone" });

  // Single snapshot leaves the compare tab in a concise empty state with one primary CTA.
  await app.press("id:inventory-category-compare");
  await app.waitFor("id:inventory-compare-empty");
  expect(app.texts()).toContain("背包快照不足 2 份");
  expect(app.shows("id:inventory-compare-empty-import")).toBe(true);
  expect(
    app.viewStyle("id:inventory-import-toggle")?.backgroundColor?.toLowerCase(),
  ).not.toBe(`${LIGHT.primaryBg}ff`);

  // A second snapshot enables the compare projection.
  await app.press("id:inventory-compare-empty-import");
  await app.waitFor("id:inventory-import-panel");
  await app.clear("inventory-file");
  await app.type("inventory-file", "tests/data/good-v3-inventory-later.json");
  await app.press("id:inventory-import-read");
  await app.press("id:inventory-import-preview-123450901");
  await app.press("id:inventory-import-confirm");
  await app.waitFor("id:inventory-import-panel", { state: "gone" });
  await app.waitFor("id:inventory-compare-mora");
  expect(app.shows("id:inventory-compare-base")).toBe(true);
  expect(app.shows("id:inventory-compare-target")).toBe(true);
  const compareToolbar = requireLayout(app, "id:inventory-compare-toolbar");
  const compareToolbarStyle = app.viewStyle("id:inventory-compare-toolbar");
  expect(compareToolbarStyle?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.card.toLowerCase()}ff`,
  );
  expect(compareToolbarStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  expect(hasSnappedBorderWidth(app, compareToolbarStyle)).toBe(true);
  const compareBase = requireLayout(app, "id:inventory-compare-base");
  const compareTarget = requireLayout(app, "id:inventory-compare-target");
  const compareBaseLabel = requireLayout(app, "id:inventory-compare-base-label");
  const compareTargetLabel = requireLayout(app, "id:inventory-compare-target-label");
  expect(compareBase.height).toBe(32);
  expect(compareTarget.height).toBe(32);
  expect(Math.abs(compareBase.width - 268)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(compareTarget.width - 268)).toBeLessThanOrEqual(1.5);
  expect(compareBaseLabel.x).toBeGreaterThanOrEqual(compareToolbar.x);
  expect(compareTarget.x + compareTarget.width).toBeLessThanOrEqual(
    compareToolbar.x + compareToolbar.width,
  );
  for (const [label, control] of [
    [compareBaseLabel, compareBase],
    [compareTargetLabel, compareTarget],
  ] as const) {
    expect(Math.abs(centerY(label) - centerY(control))).toBeLessThanOrEqual(1);
    expect(Math.abs(control.x - (label.x + label.width) - 6)).toBeLessThanOrEqual(1);
  }
  expect(app.shows("id:inventory-compare-base-label >> text:基准快照")).toBe(true);
  expect(app.shows("id:inventory-compare-target-label >> text:对比快照")).toBe(true);
  expect(app.shows("id:inventory-compare-mora >> text:+400")).toBe(true);
  expect(
    app.shows("id:inventory-compare-weapons >> text:所选快照未同时包含武器记录"),
  ).toBe(true);

  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:inventory-compare-mora")).toBe(true);
}, 90000);
