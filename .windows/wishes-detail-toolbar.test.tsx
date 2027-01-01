// Real Windows 1920×1280 contract for the wishes W-06 detail toolbar:
// single-row gg-detail-toolbar (title + pool pills + 1×18 separator + rarity
// pills + inline search + ghost xs clear), transparent pill specs, filter
// stacking/clear behavior and light/dark theme tokens.
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../ui/design/tokens";
import {
  expectPageHeaderActionRow,
  hasSnappedBorderWidth,
} from "../tests/.fixture/ui-test-helpers";
import {
  WISHES_SEARCH_WIDTH,
  WISHES_TOOLBAR_GAP,
  WISHES_TOOLBAR_SEPARATOR_HEIGHT,
} from "../ui/design/spacing";

type App = Awaited<ReturnType<typeof open>>;
const UID = "1987654330";
const SOURCE_FILE = "tests/data/uigf-v4.1-multi.json";

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

function required(app: App, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`layout missing: ${selector}`);
  }
  return layout;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

async function ensureUidSpace(app: App, uid: string) {
  await app.press("id:nav-account");
  if (!app.shows("id:game-uid")) {
    if (app.shows("id:account-overview-empty")) {
      await app.press("id:account-empty-create");
    } else if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
  }
  if (app.shows(`id:account-switch-uid-${uid}`)) {
    await app.press(`id:account-switch-uid-${uid}`);
  } else {
    await app.clear("game-uid");
    await app.type("game-uid", uid);
    await app.press("id:account-create-uid");
  }
  await app.waitUntil(() =>
    app.shows(`id:account-active-uid >> text:UID ${uid}`),
  );
}

async function importWishes(app: App) {
  await app.press("id:nav-wishes");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith(`UID ${UID}`)),
  );
  await app.press("id:wish-import-empty-open");
  await app.waitFor("id:wish-import-panel");
  await app.clear("uigf-file");
  await app.type("uigf-file", SOURCE_FILE);
  await app.press("id:wish-import-start");
  await app.waitFor("id:wish-import-dialog");
  if (app.shows("id:wish-import-group-1")) {
    await app.press("id:wish-import-group-1");
  }
  if (app.shows(`id:wish-import-target-${UID} >> text:导入至 UID ${UID}`)) {
    await app.press(`id:wish-import-target-${UID}`);
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${UID} >> text:已选目标 UID ${UID}`),
    );
  }
  await app.press("id:wish-import-dialog-confirm");
  await app.waitFor("id:wish-import-dialog", { state: "gone" });
  await app.waitFor("id:wish-overview-grid");
  await app.waitFor("id:wish-detail-toolbar");
}

test(
  "wishes W-06 detail toolbar keeps the single-row pill/search/clear contract in light and dark",
  async () => {
    const app = await open("../App.tsx", {
      width: 1920,
      height: 1280,
      colorScheme: "light",
    });
    await ensureUidSpace(app, UID);
    await importWishes(app);
    expectPageHeaderActionRow(app, [
      "wish-sync",
      "wish-import-open",
      "wish-export-open",
      "wish-more-open",
    ]);

    // W-06 tokens stay pinned to the design measurements.
    expect(WISHES_TOOLBAR_GAP).toBe(10);
    expect(WISHES_TOOLBAR_SEPARATOR_HEIGHT).toBe(18);
    expect(WISHES_SEARCH_WIDTH).toBe(248);

    const card = required(app, "id:wish-detail-card");
    const toolbar = required(app, "id:wish-detail-toolbar");
    const title = required(app, "id:wish-detail-title");
    const poolGroup = required(app, "id:wish-filter-pool-group");
    const separator = required(app, "id:wish-detail-toolbar-sep");
    const rarityGroup = required(app, "id:wish-filter-rarity-group");
    const searchField = required(app, "id:wish-search-field");
    const searchShell = required(app, "id:wish-search-shell");

    // Title: 16px semibold ink CardHeading with a 4px trailing offset.
    const titleStyle = app.spanStyle("id:wish-detail-title >> text:抽卡明细");
    expect(titleStyle.fontSize).toBe(16);
    expect(titleStyle.fontWeight).toBe(600);
    expect(titleStyle.color.toLowerCase()).toBe(resolvedColor(LIGHT.ink));
    expect(title.x).toBeGreaterThanOrEqual(toolbar.x - 0.5);
    expect(title.x + title.width).toBeLessThanOrEqual(toolbar.x + toolbar.width + 0.5);

    // Separator: 1×18px BORDER hairline between the pool and rarity pill bars.
    expect(Math.abs(separator.width - 1)).toBeLessThanOrEqual(0.8);
    expect(Math.abs(separator.height - 18)).toBeLessThanOrEqual(0.8);
    expect(
      app.viewStyle("id:wish-detail-toolbar-sep")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.border));

    // 1920×1280 single row: title → pool pills → separator → rarity pills →
    // search stay on one centered line with no wrapping or clamping.
    const allPool = required(app, "id:wish-filter-pool-all");
    const characterPool = required(app, "id:wish-filter-pool-character");
    const weaponPool = required(app, "id:wish-filter-pool-weapon");
    const allRarity = required(app, "id:wish-filter-rarity-all");
    const fiveRarity = required(app, "id:wish-filter-rarity-5");
    const row = [
      title,
      allPool,
      characterPool,
      weaponPool,
      separator,
      allRarity,
      fiveRarity,
      searchShell,
    ];
    for (const item of row) {
      expect(Math.abs(centerY(item) - centerY(allPool))).toBeLessThanOrEqual(2);
    }
    expect(title.x).toBeLessThan(poolGroup.x);
    expect(poolGroup.x + poolGroup.width).toBeLessThanOrEqual(separator.x + 0.5);
    expect(separator.x + separator.width).toBeLessThanOrEqual(rarityGroup.x + 0.5);
    expect(rarityGroup.x + rarityGroup.width).toBeLessThanOrEqual(searchField.x + 0.5);
    expect(searchShell.x + searchShell.width).toBeLessThanOrEqual(
      toolbar.x + toolbar.width + 0.5,
    );
    expect(searchShell.y).toBeGreaterThanOrEqual(toolbar.y - 0.5);
    expect(searchShell.y + searchShell.height).toBeLessThanOrEqual(
      toolbar.y + toolbar.height + 0.5,
    );
    expect(toolbar.x).toBeGreaterThanOrEqual(card.x);
    expect(toolbar.x + toolbar.width).toBeLessThanOrEqual(card.x + card.width + 0.5);
    expect(Math.abs(toolbar.height - 32)).toBeLessThanOrEqual(1.5);
    // Search is pinned to the trailing edge with margin-left:auto while clear
    // is hidden; it never collapses to zero width.
    expect(Math.abs(searchShell.width - 248)).toBeLessThanOrEqual(1.5);
    expect(searchShell.width).toBeGreaterThan(200);
    expect(Math.abs(centerY(searchField) - centerY(searchShell))).toBeLessThanOrEqual(1);
    expect(app.shows("id:wish-filter-clear")).toBe(false);

    // Transparent pool/rarity pills: 28px, radius 6, 1px border, 13px label;
    // selected uses navActiveBg/navActiveInk + 500, unselected is transparent
    // with mutedInk/400 and 10px horizontal padding.
    expect(allPool.height).toBe(28);
    expect(allRarity.height).toBe(28);
    const selectedPillStyle = app.viewStyle("id:wish-filter-pool-all");
    expect(selectedPillStyle?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.navActiveBg),
    );
    expect(selectedPillStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
    expect(
      selectedPillStyle?.borderColors?.every(
        (color) => color.toLowerCase() === resolvedColor(LIGHT.border),
      ),
    ).toBe(true);
    expect(hasSnappedBorderWidth(app, selectedPillStyle)).toBe(true);
    const selectedPoolLabel = app.spanStyle(
      "id:wish-filter-pool-all >> text:全部 (2)",
    );
    expect(selectedPoolLabel.fontSize).toBe(13);
    expect(selectedPoolLabel.fontWeight).toBe(500);
    expect(selectedPoolLabel.color.toLowerCase()).toBe(
      resolvedColor(LIGHT.navActiveInk),
    );
    expect(app.shows("id:wish-filter-pool-all >> text:全部 (2)")).toBe(true);

    const unselectedPillStyle = app.viewStyle("id:wish-filter-pool-weapon");
    expect(isTransparentColor(unselectedPillStyle?.backgroundColor)).toBe(true);
    expect(isTransparentColor(unselectedPillStyle?.borderColors?.[0])).toBe(true);
    expect(hasSnappedBorderWidth(app, unselectedPillStyle)).toBe(true);
    expect(unselectedPillStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
    const unselectedPoolLabel = app.spanStyle(
      "id:wish-filter-pool-weapon >> text:武器池 (1)",
    );
    expect(unselectedPoolLabel.fontSize).toBe(13);
    expect(unselectedPoolLabel.fontWeight).toBe(400);
    expect(unselectedPoolLabel.color.toLowerCase()).toBe(
      resolvedColor(LIGHT.mutedInk),
    );

    // Hover follows `.gg-pill-btn:hover:not(.is-selected)`; selected stays put.
    await app.hover("id:wish-filter-pool-weapon");
    await app.wait(60);
    expect(
      app.viewStyle("id:wish-filter-pool-weapon")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.navHoverBg));
    expect(
      app.spanStyle("id:wish-filter-pool-weapon >> text:武器池 (1)").color.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.ink));
    await app.hover("id:wish-filter-pool-all");
    await app.wait(60);
    expect(
      app.viewStyle("id:wish-filter-pool-all")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.navActiveBg));
    expect(
      app.spanStyle("id:wish-filter-pool-all >> text:全部 (2)").color.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.navActiveInk));

    // Inline search: 32px sm TextInput with the 14px leading search icon, no
    // stacked visible label, design placeholder and accessible name.
    expect(searchShell.height).toBe(32);
    expect(Math.abs(searchShell.width - 248)).toBeLessThanOrEqual(1.5);
    expect(
      app.viewStyle("id:wish-search-shell")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.card));
    expect(
      app.viewStyle("id:wish-search-shell")?.borderColors?.every(
        (color) => color.toLowerCase() === resolvedColor(LIGHT.border),
      ),
    ).toBe(true);
    expect(app.shows("id:wish-search-icon")).toBe(true);
    const searchIcon = required(app, "id:wish-search-icon");
    expect(Math.abs(searchIcon.width - 14)).toBeLessThanOrEqual(0.8);
    expect(app.shows("id:wish-search-label")).toBe(false);
    expect(app.shows("id:wish-search-field >> label:搜索角色或武器名")).toBe(true);
    expect(app.shows("text:搜索角色或武器名…")).toBe(true);
    expect(app.shows("id:wish-search")).toBe(true);

    // Filter stacking: pool + rarity + search all narrow the table, then the
    // ghost xs clear button appears at the trailing edge and resets everything.
    await app.press("id:wish-filter-pool-weapon");
    expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
    expect(app.shows("id:wish-detail-row-9002 >> text:匣里灭辰")).toBe(true);
    expect(app.shows("id:wish-detail-row-9001")).toBe(false);
    await app.press("id:wish-filter-rarity-4");
    expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
    expect(app.shows("id:wish-detail-row-9002 >> text:匣里灭辰")).toBe(true);
    await app.type("wish-search", "匣里");
    expect(app.texts()).toContain("共 1 条 · 第 1/1 页 · 时间 UTC+8");
    expect(app.shows("id:wish-detail-row-9002 >> text:匣里灭辰")).toBe(true);
    expect(app.shows("id:wish-detail-row-9001")).toBe(false);

    expect(app.shows("id:wish-filter-clear")).toBe(true);
    const clear = required(app, "id:wish-filter-clear");
    expect(clear.height).toBe(28);
    const clearStyle = app.viewStyle("id:wish-filter-clear");
    expect(isTransparentColor(clearStyle?.backgroundColor)).toBe(true);
    expect(isTransparentColor(clearStyle?.borderColors?.[0])).toBe(true);
    const clearLabel = app.spanStyle("id:wish-filter-clear >> text:清空筛选");
    expect(clearLabel.fontSize).toBe(12);
    expect(clearLabel.fontWeight).toBe(500);
    expect(clearLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.ink));
    const activeSearch = required(app, "id:wish-search-field");
    expect(Math.abs(activeSearch.width - 248)).toBeLessThanOrEqual(1.5);
    expect(clear.x).toBeGreaterThanOrEqual(activeSearch.x + activeSearch.width - 0.5);
    expect(Math.abs(centerY(clear) - centerY(searchShell))).toBeLessThanOrEqual(2);
    expect(Math.abs(clear.width - (20 + 4 * 12))).toBeLessThanOrEqual(8);
    const activeWeaponStyle = app.viewStyle("id:wish-filter-pool-weapon");
    expect(activeWeaponStyle?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.navActiveBg),
    );
    expect(
      app.spanStyle("id:wish-filter-pool-weapon >> text:武器池 (1)").fontWeight,
    ).toBe(500);

    // Empty-result combination also keeps the toolbar single-row and clearable.
    await app.press("id:wish-filter-clear");
    expect(app.shows("id:wish-filter-clear")).toBe(false);
    expect(app.texts()).toContain("共 2 条 · 第 1/1 页 · 时间 UTC+8");
    expect(app.shows("id:wish-filter-pool-all >> text:全部 (2)")).toBe(true);
    expect(app.shows("id:wish-detail-row-9001 >> text:胡桃")).toBe(true);
    expect(app.shows("id:wish-detail-row-9002 >> text:匣里灭辰")).toBe(true);
    await app.press("id:wish-filter-pool-character");
    await app.press("id:wish-filter-rarity-4");
    expect(app.shows("id:wish-detail-empty")).toBe(true);
    expect(app.shows("id:wish-filter-clear")).toBe(true);
    const stillSingleRow = [
      required(app, "id:wish-filter-pool-all"),
      required(app, "id:wish-filter-rarity-all"),
      required(app, "id:wish-search-shell"),
      required(app, "id:wish-filter-clear"),
    ];
    for (const item of stillSingleRow) {
      expect(Math.abs(centerY(item) - centerY(allPool))).toBeLessThanOrEqual(2);
    }
    await app.press("id:wish-filter-clear");
    expect(app.shows("id:wish-detail-empty")).toBe(false);
    expect(app.texts()).toContain("共 2 条 · 第 1/1 页 · 时间 UTC+8");

    // Dark theme keeps the same W-06 token contract.
    await app.setColorScheme("dark");
    await app.wait(140);
    expect(app.shows("id:wish-detail-toolbar")).toBe(true);
    expect(
      app.viewStyle("id:wish-filter-pool-all")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(DARK.navActiveBg));
    expect(
      app.spanStyle("id:wish-filter-pool-all >> text:全部 (2)").color.toLowerCase(),
    ).toBe(resolvedColor(DARK.navActiveInk));
    expect(
      app.spanStyle("id:wish-filter-pool-weapon >> text:武器池 (1)").color.toLowerCase(),
    ).toBe(resolvedColor(DARK.mutedInk));
    expect(
      app.viewStyle("id:wish-detail-toolbar-sep")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(DARK.border));
    expect(
      app.viewStyle("id:wish-search-shell")?.backgroundColor?.toLowerCase(),
    ).toBe(resolvedColor(DARK.card));
    const darkRow = [
      required(app, "id:wish-detail-title"),
      required(app, "id:wish-filter-pool-all"),
      required(app, "id:wish-detail-toolbar-sep"),
      required(app, "id:wish-filter-rarity-all"),
      required(app, "id:wish-search-shell"),
    ];
    for (const item of darkRow) {
      expect(Math.abs(centerY(item) - centerY(allPool))).toBeLessThanOrEqual(2);
    }
  },
  90000,
);
