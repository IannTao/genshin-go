import { expect, open, test } from "nsh/test";

test("drives isolated fixture inventory triage settings and merged filter rules", async () => {
  const app = await open("./ProfileApp.tsx", {
    width: 1280,
    height: 1000,
    colorScheme: "light",
  });
  await app.press("id:nav-inventory");
  await app.press("id:inventory-category-artifacts");
  await app.waitUntil(() => app.shows("id:inventory-list"));
  expect(app.texts().some((text) => text.includes("未识别的物品"))).toBe(true);

  await app.press("id:inventory-artifact-view-triage");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("整理清单 · 共 6 件")),
  );
  expect(app.shows("id:inventory-triage-settings")).toBe(true);
  expect(app.texts().some((text) => text.includes("保护区 (6)"))).toBe(
    true,
  );
  expect(
    app.texts().some((text) => text.includes("已装备保护（装备于 旅行者）")),
  ).toBe(true);

  await app.press("id:inventory-triage-protect-four-star");
  await app.waitFor("id:inventory-triage-filter-protected >> text:保护区 (5)");

  await app.press("id:inventory-artifact-view-filters");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已合并 13 个配装目标")),
  );
  expect(app.texts()).toContain("炽烈的炎之魔女");
  expect(app.texts().some((text) => text.includes("主词条："))).toBe(true);
  expect(app.texts().some((text) => text.includes("关键副词条："))).toBe(true);
}, 90000);
