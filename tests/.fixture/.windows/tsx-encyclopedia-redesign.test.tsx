// Wide-desktop owned-state contract for the encyclopedia v1 redesign against
// the seeded ProfileHost UID: restrained ownership badges on cards/details,
// owned/completed filter chips, and roster/growth quick actions that land on
// the requested profile tab.
import { expect, open, test } from "nsh/test";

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
    await app.press("id:encyclopedia-only-owned");
    await app.waitFor("id:encyclopedia-card-characters-qiqi");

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
    await app.press("id:encyclopedia-only-completed");
    await app.waitFor("id:encyclopedia-empty");
    expect(app.accessibility("id:encyclopedia-only-completed")?.selected).toBe(true);
    await app.press("id:encyclopedia-only-completed");
    await app.waitFor("id:encyclopedia-list");
  },
  90000,
);
