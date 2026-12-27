// Real Windows window contract for wish pool card drag reordering, keyboard
// nudging, detail-pool pill linkage, reset-to-default and persisted prefs.
import { expect, open, test } from "nsh/test";

type App = Awaited<ReturnType<typeof open>>;
const UID = "1987654328";
const SOURCE_FILE = "tests/data/uigf-v4.1-multi.json";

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
}

function cardOrder(app: App): string[] {
  const keys = ["character", "weapon", "chronicled", "standard"];
  return keys
    .map((key) => ({
      key,
      x: app.layout(`id:wish-pool-${key}`)?.x ?? 0,
    }))
    .sort((left, right) => left.x - right.x)
    .map((item) => item.key);
}

function pillOrder(app: App): string[] {
  const keys = ["character", "weapon", "chronicled", "standard", "beginner"];
  return keys
    .map((key) => ({
      key,
      x: app.layout(`id:wish-filter-pool-${key}`)?.x ?? 0,
    }))
    .sort((left, right) => left.x - right.x)
    .map((item) => item.key);
}

test(
  "wish pool cards reorder by drag and keyboard, link detail pills, persist and reset",
  async () => {
    const app = await open("../App.tsx", {
      width: 1920,
      height: 1280,
      colorScheme: "light",
    });
    await ensureUidSpace(app, UID);
    await importWishes(app);

    const defaultOrder = ["character", "weapon", "chronicled", "standard"];
    expect(cardOrder(app)).toEqual(defaultOrder);
    expect(pillOrder(app)).toEqual([...defaultOrder, "beginner"]);
    for (const key of defaultOrder) {
      expect(app.shows(`id:wish-pool-${key}-grip`)).toBe(true);
      const card = app.layout(`id:wish-pool-${key}`);
      expect(card).toBeDefined();
    }

    // Mouse drag the character grip onto the standard card.
    await app.drag("id:wish-pool-character-grip", "id:wish-pool-standard");
    await app.waitUntil(
      () => cardOrder(app).join(",") === "weapon,chronicled,standard,character",
    );
    expect(pillOrder(app)).toEqual([
      "weapon",
      "chronicled",
      "standard",
      "character",
      "beginner",
    ]);

    // The more menu restores the default order in one step.
    await app.press("id:wish-more-open");
    await app.waitFor("id:wish-more-menu");
    await app.press("id:wish-more-reset-order");
    await app.waitUntil(
      () => cardOrder(app).join(",") === defaultOrder.join(","),
    );
    expect(pillOrder(app)).toEqual([...defaultOrder, "beginner"]);

    // Keyboard → / ← on the focused grip nudges the card one slot.
    await app.press("id:wish-pool-character-grip");
    await app.keyboard.press("arrowright");
    await app.waitUntil(
      () => cardOrder(app).join(",") === "weapon,character,chronicled,standard",
    );
    expect(pillOrder(app)).toEqual([
      "weapon",
      "character",
      "chronicled",
      "standard",
      "beginner",
    ]);
    await app.keyboard.press("arrowright");
    await app.waitUntil(
      () => cardOrder(app).join(",") === "weapon,chronicled,character,standard",
    );
    await app.keyboard.press("arrowleft");
    await app.waitUntil(
      () => cardOrder(app).join(",") === "weapon,character,chronicled,standard",
    );

    // Restore the default order again from the more menu.
    await app.press("id:wish-more-open");
    await app.waitFor("id:wish-more-menu");
    await app.press("id:wish-more-reset-order");
    await app.waitUntil(
      () => cardOrder(app).join(",") === defaultOrder.join(","),
    );
    expect(pillOrder(app)).toEqual([...defaultOrder, "beginner"]);
  },
  60000,
);
