// Wide-desktop layout contract for the inventory artifact triage and filter views.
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

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`layout missing: ${selector}`);
  }
  return box;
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
  expect(required(app, "id:inventory-inspector-icon").width).toBe(64);

  await app.press("id:inventory-artifact-view-triage");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 8 件")),
  );
  const settings = required(app, "id:inventory-triage-settings");
  expect(settings.x + settings.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const triageList = required(app, "id:inventory-triage-list");
  expect(triageList.x + triageList.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  const triageCard = required(app, "id:inventory-triage-card-0");
  const triageRules = required(app, "id:inventory-triage-rules-0");
  expect(triageCard.x + triageCard.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  expect(triageRules.x + triageRules.width).toBeLessThanOrEqual(triageCard.x + triageCard.width + 0.5);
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
