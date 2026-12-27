// Wide-desktop contract for the inventory scheme A redesign: master-detail
// inspector, illustrated artifact set popover, dual grid/table views, secure
// export confirm dialog and the snapshot compare tab.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";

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

  await app.press("id:inventory-category-artifacts");
  await app.waitFor("id:inventory-list");
  expect(app.shows("id:inventory-inspector")).toBe(true);
  expect(app.layout("id:inventory-inspector-icon")?.width).toBe(64);
  expect(app.texts()).not.toContain("元素类型");
  expect(app.shows("id:inventory-filter-rarity")).toBe(true);
  expect(app.shows("id:inventory-filter-slot")).toBe(true);
  expect(app.shows("id:inventory-filter-locked")).toBe(true);
  expect(app.shows("id:inventory-filter-equipped")).toBe(true);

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
  await app.press("id:inventory-filter-reset");
  await app.waitFor("id:inventory-list");
  expect(app.shows("id:inventory-set-filter-icon")).toBe(false);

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
  expect(app.shows("id:inventory-compare-mora >> text:+400")).toBe(true);
  expect(
    app.shows("id:inventory-compare-weapons >> text:所选快照未同时包含武器记录"),
  ).toBe(true);

  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:inventory-compare-mora")).toBe(true);
}, 90000);
