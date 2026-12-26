// Real Windows layout contracts for the wishes pool progress list and the
// Game Management playtime breakpoint.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

function mustLayout(app: TestApp, id: string) {
  const layout = app.layout(id);
  if (!layout) {
    throw new Error(`layout missing: ${id}`);
  }
  return layout;
}

async function createUidSpace(app: TestApp, uid: string) {
  await app.press("id:nav-account");
  if (!app.shows("id:game-uid")) {
    if (app.shows("id:account-overview-empty")) {
      await app.press("id:account-empty-create");
    } else if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
  }
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

function expectLongNameWithinRow(app: TestApp, poolKey: string, index: number) {
  const row = mustLayout(app, `wish-progress-row-${poolKey}-${index}`);
  const name = mustLayout(app, `wish-progress-name-${poolKey}-${index}`);
  const badge = mustLayout(app, `wish-progress-up-${poolKey}-${index}`);
  const draws = mustLayout(app, `wish-progress-draws-${poolKey}-${index}`);
  expect(name.width).toBeGreaterThan(0);
  expect(name.x).toBeGreaterThanOrEqual(row.x - 0.5);
  expect(name.x + name.width).toBeLessThanOrEqual(badge.x + 0.5);
  expect(badge.x + badge.width).toBeLessThanOrEqual(draws.x + 0.5);
  expect(draws.x + draws.width).toBeLessThanOrEqual(row.x + row.width + 0.5);
}

test("wishes pool progress lists expand without nested scrolling at 7 and 20 records", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await createUidSpace(app, "123450284");
  await app.press("模拟祈愿记录");
  await app.waitFor("已写入祈愿样本");
  await app.press("重新打开启动器");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  await app.waitFor("id:wish-pool-character-progress");

  // The 1920-wide default viewport keeps four pool columns and truncates the
  // long real-data name inside its own slot instead of covering the badge or
  // draw count.
  await app.setViewport(1920, 1280);
  await app.wait(180);
  const standard = mustLayout(app, "wish-pool-standard");
  const character = mustLayout(app, "wish-pool-character");
  const weapon = mustLayout(app, "wish-pool-weapon");
  const chronicled = mustLayout(app, "wish-pool-chronicled");
  expect(Math.abs(standard.y - character.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(character.y - weapon.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(weapon.y - chronicled.y)).toBeLessThanOrEqual(0.5);
  expect(character.x).toBeGreaterThanOrEqual(standard.x + standard.width - 0.5);
  expect(weapon.x).toBeGreaterThanOrEqual(character.x + character.width - 0.5);
  expect(chronicled.x).toBeGreaterThanOrEqual(weapon.x + weapon.width - 0.5);
  expectLongNameWithinRow(app, "character", 0);

  // Character five-star records are 7 rows: six visible by default, no nested
  // scroll, then all seven fit the adaptive height after expanding.
  expect(app.shows("id:wish-progress-row-character-6")).toBe(false);
  expect(app.shows("id:wish-pool-character-progress-toggle >> text:展开全部")).toBe(true);
  const collapsedFive = mustLayout(app, "wish-pool-character-progress");
  expect(Math.abs(collapsedFive.height - (6 * 32 + 5 * 4))).toBeLessThanOrEqual(1);
  const lastCollapsedFive = mustLayout(app, "wish-progress-row-character-5");
  expect(lastCollapsedFive.y + lastCollapsedFive.height).toBeLessThanOrEqual(
    collapsedFive.y + collapsedFive.height + 0.5,
  );

  await app.press("id:wish-pool-character-progress-toggle");
  await app.waitFor("id:wish-progress-row-character-6");
  expect(app.shows("id:wish-pool-character-progress-toggle >> text:收起")).toBe(true);
  const expandedFive = mustLayout(app, "wish-pool-character-progress");
  expect(Math.abs(expandedFive.height - (7 * 32 + 6 * 4))).toBeLessThanOrEqual(1);
  for (let index = 0; index < 7; index++) {
    const row = mustLayout(app, `wish-progress-row-character-${index}`);
    expect(row.y).toBeGreaterThanOrEqual(expandedFive.y - 0.5);
    expect(row.y + row.height).toBeLessThanOrEqual(
      expandedFive.y + expandedFive.height + 0.5,
    );
  }

  // 20 four-star records: toggle expands to the full 20-row height without an
  // internal scrollbar, then collapses back to the first six rows.
  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-progress-row-character-6")).toBe(false);
  expect(app.shows("id:wish-pool-character-progress-toggle >> text:展开全部")).toBe(true);
  const collapsedFour = mustLayout(app, "wish-pool-character-progress");
  expect(Math.abs(collapsedFour.height - (6 * 32 + 5 * 4))).toBeLessThanOrEqual(1);

  await app.press("id:wish-pool-character-progress-toggle");
  await app.waitFor("id:wish-progress-row-character-19");
  expect(app.shows("id:wish-pool-character-progress-toggle >> text:收起")).toBe(true);
  const expandedFour = mustLayout(app, "wish-pool-character-progress");
  expect(Math.abs(expandedFour.height - (20 * 32 + 19 * 4))).toBeLessThanOrEqual(1);
  const lastExpandedFour = mustLayout(app, "wish-progress-row-character-19");
  expect(lastExpandedFour.y).toBeGreaterThanOrEqual(expandedFour.y - 0.5);
  expect(lastExpandedFour.y + lastExpandedFour.height).toBeLessThanOrEqual(
    expandedFour.y + expandedFour.height + 0.5,
  );

  await app.press("id:wish-pool-character-progress-toggle");
  expect(app.shows("id:wish-progress-row-character-19")).toBe(false);
  expect(app.shows("id:wish-pool-character-progress-toggle >> text:展开全部")).toBe(true);
}, 60000);

test("Game Management switches playtime columns by content width, not window width", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 1000,
    colorScheme: "light",
  });
  await app.press("选择：C:/原神");
  await app.press("确认保存目录");
  if (app.shows("id:launcher-topbar >> label:展开侧栏")) {
    await app.press("id:launcher-sidebar-toggle");
  }
  await app.press("fixture-playtime-controls");
  await app.press("id:nav-game");
  await app.waitFor("id:playtime-section");
  await app.press("fixture-playtime-start");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");
  await app.waitFor("1 分");
  await app.waitFor("id:playtime-sessions-table");

  const expectStackedWithoutTableScroll = () => {
    const days = mustLayout(app, "playtime-days");
    const sessions = mustLayout(app, "playtime-sessions");
    const scroll = mustLayout(app, "playtime-sessions-scroll");
    const table = mustLayout(app, "playtime-sessions-table");
    expect(sessions.y).toBeGreaterThanOrEqual(days.y + days.height - 0.5);
    expect(Math.abs(sessions.x - days.x)).toBeLessThanOrEqual(0.5);
    expect(Math.abs(sessions.width - days.width)).toBeLessThanOrEqual(1);
    expect(table.width).toBeLessThanOrEqual(scroll.width + 0.5);
  };

  const expectSideBySideWithoutTableScroll = () => {
    const days = mustLayout(app, "playtime-days");
    const sessions = mustLayout(app, "playtime-sessions");
    const scroll = mustLayout(app, "playtime-sessions-scroll");
    const table = mustLayout(app, "playtime-sessions-table");
    expect(Math.abs(sessions.y - days.y)).toBeLessThanOrEqual(0.5);
    expect(sessions.x).toBeGreaterThanOrEqual(days.x + days.width - 0.5);
    expect(table.width).toBeLessThanOrEqual(scroll.width + 0.5);
  };

  // 900 window minus the expanded 212 sidebar leaves ~687 content width, so
  // the playtime details stack instead of squeezing the session table.
  await app.setViewport(900, 1000);
  await app.wait(180);
  expectStackedWithoutTableScroll();

  // 1040 expanded still leaves ~827 content width: stacked with no inner scrollbar.
  await app.setViewport(1040, 1000);
  await app.wait(180);
  expectStackedWithoutTableScroll();

  // Collapsing the sidebar raises the 1040 content width to ~967, enough for
  // two columns and a 420px session table without horizontal scrolling.
  await app.press("id:launcher-sidebar-toggle");
  await app.wait(180);
  expectSideBySideWithoutTableScroll();

  // 1920 expanded keeps the two-column layout under the 1440 content cap.
  await app.press("id:launcher-sidebar-toggle");
  await app.setViewport(1920, 1280);
  await app.wait(180);
  expectSideBySideWithoutTableScroll();
}, 60000);
