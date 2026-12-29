import { expect, test } from "nsh/test";
import { LIGHT } from "../../ui/design/tokens";
import {
  openInventoryPage,
  openProfileApp,
  pressWhenReady,
} from "./ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof openProfileApp>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

const CARD_BG = resolvedColor(LIGHT.card);
const SELECTED_BG = resolvedColor(LIGHT.navActiveBg);

function visibleTestIds(app: TestApp, prefix: string, limit: number): string[] {
  const ids: string[] = [];
  for (let index = 0; index < limit; index += 1) {
    const selector = `id:${prefix}${index}`;
    if (app.shows(selector)) ids.push(selector);
  }
  return ids;
}

function selectedTestIds(app: TestApp, prefix: string, limit: number): string[] {
  return visibleTestIds(app, prefix, limit).filter(
    (selector) => app.accessibility(selector)?.selected === true,
  );
}

async function waitForNoSelection(
  app: TestApp,
  prefix: string,
  limit: number,
): Promise<void> {
  await app.waitUntil(
    () =>
      selectedTestIds(app, prefix, limit).length === 0 &&
      app.shows("id:inventory-inspector-empty") &&
      !app.shows("id:inventory-inspector-name"),
    { timeout: 12000 },
  );
  expect(app.texts()).toContain("选择任意物品查看详情");
  for (const selector of visibleTestIds(app, prefix, limit)) {
    expect(app.accessibility(selector)?.selected ?? false).toBe(false);
    expect(app.viewStyle(selector)?.backgroundColor?.toLowerCase()).not.toBe(
      SELECTED_BG,
    );
  }
}

async function expectSingleSelection(
  app: TestApp,
  prefix: string,
  limit: number,
  index: number,
): Promise<void> {
  const selector = `id:${prefix}${index}`;
  await app.waitUntil(
    () =>
      app.accessibility(selector)?.selected === true &&
      app.shows("id:inventory-inspector-name"),
    { timeout: 12000 },
  );
  expect(selectedTestIds(app, prefix, limit)).toEqual([selector]);
  expect(app.viewStyle(selector)?.backgroundColor?.toLowerCase()).toBe(
    SELECTED_BG,
  );
  expect(app.shows("id:inventory-inspector-empty")).toBe(false);
}

async function expectCardsIdle(
  app: TestApp,
  prefix: string,
  limit: number,
): Promise<void> {
  for (const selector of visibleTestIds(app, prefix, limit)) {
    expect(app.viewStyle(selector)?.backgroundColor?.toLowerCase()).toBe(
      CARD_BG,
    );
  }
}

async function selectOrder(app: TestApp, key: string, label: string): Promise<void> {
  await pressWhenReady(app, "id:inventory-order");
  await app.waitFor(`id:inventory-sort-${key}`, { timeout: 12000 });
  await app.press(`id:inventory-sort-${key}`);
  await app.waitFor(`id:inventory-order >> text:${label}`, { timeout: 12000 });
}

test("drives isolated fixture inventory triage settings and merged filter rules", async () => {
  const app = await openProfileApp({
    width: 1280,
    height: 1000,
    colorScheme: "light",
  });
  await openInventoryPage(app);
  await pressWhenReady(app, "id:inventory-category-artifacts");
  await app.waitUntil(() => app.shows("id:inventory-list"), { timeout: 12000 });
  expect(app.texts().some((text) => text.includes("未识别的物品"))).toBe(true);
  await pressWhenReady(app, "id:inventory-artifact-view-triage");

  await app.waitUntil(
    () => app.texts().some((text) => text.includes("整理清单 · 共 6 件")),
    { timeout: 12000 },
  );
  expect(app.shows("id:inventory-triage-settings")).toBe(true);
  expect(app.texts().some((text) => text.includes("保护区 (6)"))).toBe(
    true,
  );
  expect(
    app.texts().some((text) => text.includes("已装备保护（装备于 旅行者）")),
  ).toBe(true);

  await pressWhenReady(app, "id:inventory-triage-protect-four-star");
  await app.waitFor("id:inventory-triage-filter-protected >> text:保护区 (5)", {
    timeout: 12000,
  });

  await pressWhenReady(app, "id:inventory-artifact-view-filters");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("已合并 13 个配装目标")),
    { timeout: 12000 },
  );
  expect(app.texts()).toContain("炽烈的炎之魔女");
  expect(app.texts().some((text) => text.includes("主词条："))).toBe(true);
  expect(app.texts().some((text) => text.includes("关键副词条："))).toBe(true);

  await pressWhenReady(app, "id:inventory-artifact-view-enhance");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("强化推荐 · 共")),
    { timeout: 12000 },
  );
  expect(app.shows("id:inventory-enhance-toolbar")).toBe(true);
  expect(app.shows("id:inventory-enhance-target")).toBe(true);
  expect(app.shows("id:inventory-enhance-sort")).toBe(true);
  expect(app.shows("id:inventory-enhance-card-0")).toBe(true);
  expect(app.enabled("id:inventory-enhance-restore-all")).toBe(false);
  expect(app.texts()).toContain("下一检查点");
  expect(app.texts()).toContain("移出本轮");
  expect(app.texts()).toContain("恢复全部移出");
  const initialSummary = app.texts().find((text) => text.includes("强化推荐 · 共")) ?? "";
  const initialTotal = Number(initialSummary.match(/共 (\d+) 件/)?.[1] ?? "0");
  expect(initialTotal).toBeGreaterThan(0);

  await pressWhenReady(app, "id:inventory-enhance-sort-probability");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("强化推荐 · 共")),
    { timeout: 12000 },
  );
  expect(app.shows("id:inventory-enhance-card-0")).toBe(true);

  await pressWhenReady(app, "id:inventory-enhance-target");
  await app.waitFor("id:inventory-enhance-target-option-default:HuTao:main-dps", {
    timeout: 12000,
  });
  await pressWhenReady(app, "id:inventory-enhance-target-option-default:HuTao:main-dps");
  await app.waitFor("id:inventory-enhance-target >> text:胡桃·主C (3)", {
    timeout: 12000,
  });
  await app.waitUntil(
    () =>
      app.texts().some(
        (text) =>
          text.includes("强化推荐 · 共") || text.includes("当前角色没有可强化的圣遗物"),
      ),
    { timeout: 12000 },
  );
  if (app.shows("id:inventory-enhance-list")) {
    expect(app.shows("id:inventory-enhance-list >> text:胡桃·主C")).toBe(true);
    expect(
      app
        .texts()
        .some((text) => text.includes("整套期望增分") || text.includes("起手达标")),
    ).toBe(true);
  }

  await pressWhenReady(app, "id:inventory-enhance-remove-0");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("已移出 1 件")),
    { timeout: 12000 },
  );
  expect(app.enabled("id:inventory-enhance-restore-all")).toBe(true);
  await pressWhenReady(app, "id:inventory-enhance-restore-all");
  await app.waitUntil(
    () => app.texts().some((text) => text.includes("已移出 0 件")),
    { timeout: 12000 },
  );
  expect(app.enabled("id:inventory-enhance-restore-all")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("GOOD");
  expect(app.texts().join("\n")).not.toContain("GUID");
  expect(app.texts().join("\n")).not.toContain("SQLite");
}, 90000);

test("keeps inventory cards unselected until clicked across tabs, views and filters", async () => {
  const app = await openProfileApp({
    width: 1280,
    height: 1000,
    colorScheme: "light",
  });
  await openInventoryPage(app);
  await app.waitFor("id:inventory-weapon-card-0", { timeout: 12000 });

  // Weapons grid: no phantom selection and an empty inspector on entry.
  expect(app.shows("id:inventory-inspector-empty")).toBe(true);
  expect(app.shows("id:inventory-inspector-name")).toBe(false);
  await waitForNoSelection(app, "inventory-weapon-card-", 4);
  await expectCardsIdle(app, "inventory-weapon-card-", 4);

  // Explicit click selects exactly one card and fills the inspector.
  await pressWhenReady(app, "id:inventory-weapon-card-0");
  await expectSingleSelection(app, "inventory-weapon-card-", 4, 0);

  // Sorting clears the explicit selection back to the empty state.
  await selectOrder(app, "name", "按名称");
  await waitForNoSelection(app, "inventory-weapon-card-", 4);
  await expectCardsIdle(app, "inventory-weapon-card-", 4);

  // Table view starts unselected, selects only the clicked row.
  await pressWhenReady(app, "id:inventory-view-table");
  await app.waitFor("id:inventory-weapon-row-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-weapon-row-", 4);
  await pressWhenReady(app, "id:inventory-weapon-row-0");
  await expectSingleSelection(app, "inventory-weapon-row-", 4, 0);
  await pressWhenReady(app, "id:inventory-view-grid");
  await app.waitFor("id:inventory-weapon-card-0", { timeout: 12000 });

  // Artifacts grid: initial state and filter reset are unselected.
  await pressWhenReady(app, "id:inventory-category-artifacts");
  await app.waitFor("id:inventory-artifact-card-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-artifact-card-", 12);
  await expectCardsIdle(app, "inventory-artifact-card-", 12);
  await pressWhenReady(app, "id:inventory-artifact-card-0");
  await expectSingleSelection(app, "inventory-artifact-card-", 12, 0);
  await pressWhenReady(app, "id:inventory-filter-rarity-5");
  await app.waitUntil(
    () =>
      app.accessibility("id:inventory-filter-rarity-5")?.selected === true &&
      app.shows("id:inventory-artifact-card-0"),
    { timeout: 12000 },
  );
  await waitForNoSelection(app, "inventory-artifact-card-", 12);
  await expectCardsIdle(app, "inventory-artifact-card-", 12);

  // Artifacts table: clicking a row selects it, changing a filter clears it.
  await pressWhenReady(app, "id:inventory-view-table");
  await app.waitFor("id:inventory-artifact-row-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-artifact-row-", 12);
  await pressWhenReady(app, "id:inventory-artifact-row-0");
  await expectSingleSelection(app, "inventory-artifact-row-", 12, 0);
  await pressWhenReady(app, "id:inventory-filter-rarity-4");
  await app.waitUntil(
    () =>
      app.accessibility("id:inventory-filter-rarity-4")?.selected === true &&
      app.shows("id:inventory-artifact-row-0"),
    { timeout: 12000 },
  );
  await waitForNoSelection(app, "inventory-artifact-row-", 12);
  await pressWhenReady(app, "id:inventory-view-grid");
  await app.waitFor("id:inventory-artifact-card-0", { timeout: 12000 });

  // Triage cards and triage filter reset share the same contract.
  await pressWhenReady(app, "id:inventory-artifact-view-triage");
  await app.waitFor("id:inventory-triage-card-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-triage-card-", 12);
  await expectCardsIdle(app, "inventory-triage-card-", 12);
  await pressWhenReady(app, "id:inventory-triage-card-0");
  await expectSingleSelection(app, "inventory-triage-card-", 12, 0);
  await pressWhenReady(app, "id:inventory-triage-filter-protected");
  await app.waitUntil(
    () => app.accessibility("id:inventory-triage-filter-protected")?.selected === true,
    { timeout: 12000 },
  );
  await waitForNoSelection(app, "inventory-triage-card-", 12);
  await expectCardsIdle(app, "inventory-triage-card-", 12);

  // Enhance cards and sort reset share the same contract.
  await pressWhenReady(app, "id:inventory-artifact-view-enhance");
  await app.waitFor("id:inventory-enhance-card-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-enhance-card-", 12);
  await expectCardsIdle(app, "inventory-enhance-card-", 12);
  await pressWhenReady(app, "id:inventory-enhance-card-0");
  await expectSingleSelection(app, "inventory-enhance-card-", 12, 0);
  await pressWhenReady(app, "id:inventory-enhance-sort-probability");
  await app.waitUntil(
    () => app.accessibility("id:inventory-enhance-sort-probability")?.selected === true,
    { timeout: 12000 },
  );
  await waitForNoSelection(app, "inventory-enhance-card-", 12);
  await expectCardsIdle(app, "inventory-enhance-card-", 12);

  // Materials tab: entry, selection and sort reset all follow the contract.
  await pressWhenReady(app, "id:inventory-category-materials");
  await app.waitFor("id:inventory-material-card-0", { timeout: 12000 });
  await waitForNoSelection(app, "inventory-material-card-", 12);
  await expectCardsIdle(app, "inventory-material-card-", 12);
  await pressWhenReady(app, "id:inventory-material-card-0");
  await expectSingleSelection(app, "inventory-material-card-", 12, 0);
  await selectOrder(app, "quantity", "按数量");
  await waitForNoSelection(app, "inventory-material-card-", 12);
  await expectCardsIdle(app, "inventory-material-card-", 12);
}, 120000);
