// Wide-desktop owned-state contract for the encyclopedia v1 redesign against
// the seeded ProfileHost UID: restrained ownership badges on cards/details,
// owned/completed filter chips, and roster/growth quick actions that land on
// the requested profile tab.
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`encyclopedia layout missing: ${selector}`);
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

test(
  "projects fixture UID ownership badges, owned filters and profile quick actions",
  async () => {
    const app = await open("../ProfileApp.tsx", {
      width: 1920,
      height: 1280,
      colorScheme: "light",
    });
    await app.press("id:nav-encyclopedia");
    await app.waitFor("id:encyclopedia-card-characters-qiqi");

    // With an active UID the restricted filters appear only on relevant tabs.
    expect(app.shows("id:encyclopedia-only-owned")).toBe(true);
    expect(app.shows("id:encyclopedia-only-completed")).toBe(false);
    expect(app.shows("id:encyclopedia-owned-characters-qiqi")).toBe(false);

    // The owned/completed chip follows the shared `.chip` spec (28px, 12px/500,
    // check icon) inside the toolbar card and stays on the single row.
    expect(app.viewStyle("id:encyclopedia-filter-bar")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    const ownedChip = required(app, "id:encyclopedia-only-owned");
    expect(ownedChip.height).toBe(28);
    expect(app.viewStyle("id:encyclopedia-only-owned")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
    expect(app.viewStyle("id:encyclopedia-only-owned")?.cornerRadii?.every((radius) => radius === 6)).toBe(
      true,
    );
    const ownedLabel = app.spanStyle("id:encyclopedia-only-owned >> text:仅看已拥有");
    expect(ownedLabel.fontSize).toBe(12);
    expect(ownedLabel.fontWeight).toBe(500);
    expect(ownedLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.bodyInk));
    const ownedIcon = required(app, "id:encyclopedia-only-owned-icon");
    expect(Math.abs(ownedIcon.width - 14)).toBeLessThanOrEqual(1);
    expect(Math.abs(ownedIcon.height - 14)).toBeLessThanOrEqual(1);
    const fixtureSearchShell = required(app, "id:encyclopedia-search-shell");
    expect(Math.abs(centerY(ownedChip) - centerY(fixtureSearchShell))).toBeLessThanOrEqual(2);

    // Character detail: level/constellation banner and quick actions.
    await app.type("encyclopedia-search", "旅行者");
    await app.waitFor("id:encyclopedia-result-characters-aether");
    await app.press("id:encyclopedia-result-characters-aether");
    await app.waitFor("id:encyclopedia-detail-characters-aether");
    expect(app.shows("id:encyclopedia-detail-owned >> text:Lv.80 · 4命")).toBe(true);
    expect(app.shows("id:encyclopedia-action-panel")).toBe(true);
    expect(app.shows("id:encyclopedia-action-growth")).toBe(true);

    await app.press("id:encyclopedia-action-panel");
    await app.waitFor("id:profile-roster-panel");
    expect(app.accessibility("id:profile-tab-roster")?.selected).toBe(true);
    expect(app.accessibility("id:profile-tab-growth")?.selected).toBe(false);

    await app.press("id:nav-encyclopedia");
    await app.waitFor("id:encyclopedia-detail-characters-aether");
    await app.press("id:encyclopedia-action-growth");
    await app.waitFor("id:profile-growth-panel");
    expect(app.accessibility("id:profile-tab-growth")?.selected).toBe(true);

    // Only-owned filter narrows characters to the seeded roster.
    await app.press("id:nav-encyclopedia");
    await app.waitFor("id:encyclopedia-detail-characters-aether");
    await app.clear("encyclopedia-search");
    await app.waitFor("id:encyclopedia-card-characters-qiqi");
    await app.press("id:encyclopedia-only-owned");
    await app.waitFor("id:encyclopedia-card-characters-aether");
    expect(app.accessibility("id:encyclopedia-only-owned")?.selected).toBe(true);
    expect(app.shows("id:encyclopedia-card-characters-amber")).toBe(true);
    expect(app.shows("id:encyclopedia-card-characters-qiqi")).toBe(false);
    expect(app.shows("id:encyclopedia-owned-characters-aether >> text:Lv.80 · 4命")).toBe(
      true,
    );
    expect(app.shows("id:encyclopedia-owned-characters-amber >> text:Lv.60 · 2命")).toBe(
      true,
    );
    expect(app.viewStyle("id:encyclopedia-only-owned")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.navActiveBg),
    );
    expect(
      app.spanStyle("id:encyclopedia-only-owned >> text:仅看已拥有").color.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.navActiveInk));
    const ownedReset = required(app, "id:encyclopedia-filter-clear");
    expect(ownedReset.height).toBe(28);
    expect(
      isTransparentColor(app.viewStyle("id:encyclopedia-filter-clear")?.backgroundColor),
    ).toBe(true);
    expect(
      app.spanStyle("id:encyclopedia-filter-clear >> text:重置筛选").fontSize,
    ).toBe(12);
    expect(
      Math.abs(centerY(ownedReset) - centerY(ownedChip)),
    ).toBeLessThanOrEqual(2);
    await app.press("id:encyclopedia-only-owned");
    await app.waitFor("id:encyclopedia-card-characters-qiqi");
    expect(app.shows("id:encyclopedia-filter-clear")).toBe(false);

    // Weapon detail: stack count ownership label and the same panel shortcuts.
    await app.press("id:encyclopedia-tab-weapons");
    await app.type("encyclopedia-search", "无锋剑");
    await app.waitFor("id:encyclopedia-result-weapons-dullblade");
    await app.press("id:encyclopedia-result-weapons-dullblade");
    await app.waitFor("id:encyclopedia-detail-weapons-dullblade");
    expect(app.shows("id:encyclopedia-detail-owned >> text:持有 ×1")).toBe(true);
    expect(app.shows("id:encyclopedia-action-panel")).toBe(true);
    expect(app.shows("id:encyclopedia-action-growth")).toBe(true);

    // Material detail: exact owned quantity.
    await app.clear("encyclopedia-search");
    await app.press("id:encyclopedia-tab-materials");
    await app.waitFor("id:encyclopedia-only-owned");
    await app.type("encyclopedia-search", "摩拉");
    await app.waitFor("id:encyclopedia-result-materials-mora");
    await app.press("id:encyclopedia-result-materials-mora");
    await app.waitFor("id:encyclopedia-detail-materials-mora");
    expect(app.shows("id:encyclopedia-detail-owned >> text:持有 ×7000000")).toBe(true);

    // Achievements: completed-only filter exists; the seeded fixture has none.
    await app.clear("encyclopedia-search");
    await app.press("id:encyclopedia-tab-achievements");
    await app.waitFor("id:encyclopedia-only-completed");
    expect(app.shows("id:encyclopedia-only-owned")).toBe(false);
    const completedChip = required(app, "id:encyclopedia-only-completed");
    expect(completedChip.height).toBe(28);
    expect(app.shows("id:encyclopedia-only-completed-icon")).toBe(true);
    const completedLabel = app.spanStyle(
      "id:encyclopedia-only-completed >> text:仅看已完成",
    );
    expect(completedLabel.fontSize).toBe(12);
    expect(completedLabel.fontWeight).toBe(500);
    expect(completedLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.bodyInk));
    await app.press("id:encyclopedia-only-completed");
    await app.waitFor("id:encyclopedia-empty");
    expect(app.accessibility("id:encyclopedia-only-completed")?.selected).toBe(true);
    expect(app.viewStyle("id:encyclopedia-only-completed")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.navActiveBg),
    );
    expect(
      app.spanStyle("id:encyclopedia-only-completed >> text:仅看已完成").color.toLowerCase(),
    ).toBe(resolvedColor(LIGHT.navActiveInk));
    await app.press("id:encyclopedia-only-completed");
    await app.waitFor("id:encyclopedia-list");
    // Move hover off the chip so the theme assertions read its resting card
    // surface instead of the controlHoverBg hover layer.
    await app.hover("id:encyclopedia-search-shell");
    await app.wait(40);

    // Both the toolbar card and the completed chip repaint on theme switch.
    await app.setColorScheme("dark");
    await app.wait(120);
    expect(app.viewStyle("id:encyclopedia-filter-bar")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(DARK.card),
    );
    expect(app.viewStyle("id:encyclopedia-only-completed")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(DARK.card),
    );
    expect(
      app.spanStyle("id:encyclopedia-only-completed >> text:仅看已完成").color.toLowerCase(),
    ).toBe(resolvedColor(DARK.bodyInk));
    await app.setColorScheme("light");
    await app.wait(120);
    expect(app.viewStyle("id:encyclopedia-only-completed")?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(LIGHT.card),
    );
  },
  90000,
);
