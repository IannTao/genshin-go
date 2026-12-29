// Real Windows contract for B-05 weapon-type filtering across the full weapon
// collection: all six chips exist, claymores paginate globally and combine with
// search without leaking other weapon types.
import { expect, open, test } from "nsh/test";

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
  await app.waitFor(`id:inventory-import-preview-${uid}`);
  await app.press(`id:inventory-import-preview-${uid}`);
  await app.press("id:inventory-import-confirm");
  await app.waitFor("id:inventory-import-panel", { state: "gone" });
}

test("filters all weapon types across the full collection, pagination and search", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450904");
  await app.press("id:nav-inventory");
  await importSnapshot(app, "tests/data/good-v3-inventory-weapon-types.json", "123450904");
  await app.waitUntil(() =>
    app.shows("id:inventory-status-strip >> text:导入的背包快照文件"),
  );
  await app.waitFor("id:inventory-weapon-card-0");
  expect(app.texts().some((text) => text.includes("武器 · 共 36 项 · 第 1/2 页 · 品质"))).toBe(true);

  for (const [key, label] of [
    ["all", "全类型"],
    ["sword", "单手剑"],
    ["claymore", "双手剑"],
    ["polearm", "长柄武器"],
    ["bow", "弓"],
    ["catalyst", "法器"],
  ] as const) {
    expect(app.shows(`id:inventory-filter-weapon-type-${key} >> text:${label}`)).toBe(true);
    expect(app.layout(`id:inventory-filter-weapon-type-${key}`)?.height).toBe(28);
  }

  // Selecting 双手剑 covers all 32 claymores, not just the first page.
  await app.press("id:inventory-filter-weapon-type-claymore");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 32 项 · 第 1/2 页 · 品质")),
  );
  expect(app.accessibility("id:inventory-filter-weapon-type-claymore")?.selected).toBe(true);
  expect(app.shows("id:inventory-weapon-card-0 >> text:狼的末路")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-1 >> text:训练大剑")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-30")).toBe(false);
  expect(app.shows("text:无锋剑")).toBe(false);
  expect(app.shows("text:阿莫斯之弓")).toBe(false);
  expect(app.shows("text:护摩之杖")).toBe(false);
  expect(app.shows("text:天空之卷")).toBe(false);

  // Paging the filtered set keeps only claymores and global positions.
  await app.press("id:inventory-page-next");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 32 项 · 第 2/2 页 · 品质")),
  );
  expect(app.shows("id:inventory-weapon-card-0")).toBe(false);
  expect(app.shows("id:inventory-weapon-card-29")).toBe(false);
  expect(app.shows("id:inventory-weapon-card-30 >> text:训练大剑")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-30 >> text:武器 · 双手剑")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-31 >> text:训练大剑")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-32")).toBe(false);
  await app.press("id:inventory-page-prev");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 32 项 · 第 1/2 页 · 品质")),
  );

  // Search composes with the type filter and repaginates its own matches.
  await app.type("inventory-search", "狼的末路");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 1 项 · 第 1/1 页 · 品质")),
  );
  expect(app.shows("id:inventory-weapon-card-0 >> text:狼的末路")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-1")).toBe(false);

  await app.clear("inventory-search");
  await app.type("inventory-search", "训练大剑");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 31 项 · 第 1/2 页 · 品质")),
  );
  expect(app.shows("id:inventory-weapon-card-0 >> text:训练大剑")).toBe(true);
  await app.press("id:inventory-page-next");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 31 项 · 第 2/2 页 · 品质")),
  );
  expect(app.shows("id:inventory-weapon-card-30 >> text:训练大剑")).toBe(true);
  expect(app.shows("id:inventory-weapon-card-31")).toBe(false);

  await app.clear("inventory-search");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 32 项 · 第 1/2 页 · 品质")),
  );

  // Another category still filters the complete weapon set.
  await app.press("id:inventory-filter-weapon-type-bow");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("武器 · 共 1 项 · 第 1/1 页 · 品质")),
  );
  expect(app.shows("id:inventory-weapon-card-0 >> text:阿莫斯之弓")).toBe(true);
  expect(app.shows("text:狼的末路")).toBe(false);

  await app.press("id:inventory-filter-reset");
  await app.waitUntil(
    () =>
      app.shows("id:inventory-filter-reset") === false &&
      app.texts().some((text) => text.includes("武器 · 共 36 项 · 第 1/2 页 · 品质")),
  );
  expect(app.accessibility("id:inventory-filter-weapon-type-all")?.selected).toBe(true);

  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:inventory-toolbar")).toBe(true);
  expect(app.shows("id:inventory-filter-weapon-type-claymore >> text:双手剑")).toBe(true);
}, 90000);
