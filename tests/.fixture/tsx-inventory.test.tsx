import { expect, test } from "nsh/test";
import {
  openInventoryPage,
  openProfileApp,
  pressWhenReady,
} from "./ui-test-helpers";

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
