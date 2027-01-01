// Real Windows window contract for inventory pagination and snapshot-history
// selection: paging and switching snapshots clear explicit item selection and
// never fall back to highlighting the first card.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

const CARD_BG = resolvedColor(LIGHT.card);
const CARD_HOVER_BG = resolvedColor(LIGHT.cardHoverBg);
const SELECTED_BG = resolvedColor(LIGHT.navActiveBg);

function visibleCards(app: TestApp, limit: number): string[] {
  const ids: string[] = [];
  for (let index = 0; index < limit; index += 1) {
    const selector = `id:inventory-weapon-card-${index}`;
    if (app.shows(selector)) ids.push(selector);
  }
  return ids;
}

function selectedCards(app: TestApp, limit: number): string[] {
  return visibleCards(app, limit).filter(
    (selector) => app.accessibility(selector)?.selected === true,
  );
}

async function expectUnselectedPage(app: TestApp, limit: number) {
  await app.waitUntil(
    () =>
      selectedCards(app, limit).length === 0 &&
      app.shows("id:inventory-inspector-empty") &&
      !app.shows("id:inventory-inspector-name"),
    { timeout: 30000 },
  );
  expect(app.texts()).toContain("选择任意物品查看详情");
  const cards = visibleCards(app, limit);
  expect(cards.length).toBeGreaterThan(0);
  for (const selector of cards) {
    expect(app.accessibility(selector)?.selected ?? false).toBe(false);
    // NSH 0.12 re-evaluates hover under the stationary pointer after paging or
    // closing the history menu, so an unselected card may show its hover fill.
    expect([CARD_BG, CARD_HOVER_BG]).toContain(
      app.viewStyle(selector)?.backgroundColor?.toLowerCase(),
    );
  }
}

async function selectOne(app: TestApp, limit: number, index: number) {
  const selector = `id:inventory-weapon-card-${index}`;
  await app.waitFor(selector, { timeout: 30000 });
  await app.press(selector);
  await app.waitUntil(
    () =>
      app.accessibility(selector)?.selected === true &&
      app.shows("id:inventory-inspector-name"),
    { timeout: 30000 },
  );
  expect(selectedCards(app, limit)).toEqual([selector]);
  expect(app.viewStyle(selector)?.backgroundColor?.toLowerCase()).toBe(
    SELECTED_BG,
  );
  expect(app.shows("id:inventory-inspector-empty")).toBe(false);
}

test("inventory paging and snapshot switches clear item selection", async () => {
  const app = await open("../InventoryLargeProbe.tsx", {
    width: 1280,
    height: 1000,
    colorScheme: "light",
  });
  await app.press("id:nav-inventory");
  await app.waitFor("id:launcher-page-title >> text:背包仓库", {
    timeout: 30000,
  });
  await app.waitFor("id:inventory-weapon-card-0", { timeout: 30000 });
  expect(
    app.texts().some((text) => text.includes("共 90 项 · 第 1/3 页")),
  ).toBe(true);

  await expectUnselectedPage(app, 90);
  await selectOne(app, 90, 0);

  // Paging clears the selected card and returns to the empty inspector.
  await app.press("id:inventory-page-next");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("共 90 项 · 第 2/3 页")),
    { timeout: 30000 },
  );
  await expectUnselectedPage(app, 90);

  // Selecting on page two still yields one selected card; switching to an older
  // snapshot (refresh path) clears it and resets to page one.
  await selectOne(app, 90, 30);
  await app.press("id:inventory-history-toggle");
  await app.waitFor("id:inventory-history-3", { timeout: 30000 });
  await app.press("id:inventory-history-3");
  await app.waitUntil(
    () =>
      app.texts().some((text) => text.includes("共 90 项 · 第 1/3 页")) &&
      app.shows("id:inventory-weapon-card-0"),
    { timeout: 30000 },
  );
  await expectUnselectedPage(app, 90);
}, 120000);
