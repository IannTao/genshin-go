// Real Windows layout contracts for the wishes pool progress list and the
// Game Management playtime breakpoint.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";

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

test("wishes pool overview keeps four equal cards with fixed 468px record viewports", async () => {
  const star = "\u2605";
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

  // The 1920-wide default viewport keeps four pool columns in the persisted
  // default order and truncates long names inside their own slot.
  await app.setViewport(1920, 1280);
  await app.wait(180);
  const character = mustLayout(app, "wish-pool-character");
  const weapon = mustLayout(app, "wish-pool-weapon");
  const chronicled = mustLayout(app, "wish-pool-chronicled");
  const standard = mustLayout(app, "wish-pool-standard");
  expect(Math.abs(character.y - weapon.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(weapon.y - chronicled.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(chronicled.y - standard.y)).toBeLessThanOrEqual(0.5);
  expect(weapon.x).toBeGreaterThanOrEqual(character.x + character.width - 0.5);
  expect(chronicled.x).toBeGreaterThanOrEqual(weapon.x + weapon.width - 0.5);
  expect(standard.x).toBeGreaterThanOrEqual(chronicled.x + chronicled.width - 0.5);
  const bottoms = [character, weapon, chronicled, standard].map(
    (card) => card.y + card.height,
  );
  expect(Math.max(...bottoms) - Math.min(...bottoms)).toBeLessThanOrEqual(1);
  // Statistics baselines stay aligned across all four cards.
  const statYs = [
    "wish-pool-character-stats",
    "wish-pool-weapon-stats",
    "wish-pool-chronicled-stats",
    "wish-pool-standard-stats",
  ].map((id) => mustLayout(app, id).y);
  expect(Math.max(...statYs) - Math.min(...statYs)).toBeLessThanOrEqual(1);
  expectLongNameWithinRow(app, "character", 0);

  // Fixed 468px record viewport, 42px rows, 6px row gap and 32px icon slots.
  for (const id of [
    "wish-pool-character-progress",
    "wish-pool-weapon-progress",
    "wish-pool-chronicled-progress",
    "wish-pool-standard-progress",
  ]) {
    expect(Math.abs(mustLayout(app, id).height - 468)).toBeLessThanOrEqual(1);
  }
  expect(app.shows("id:wish-pool-character-progress-toggle")).toBe(false);
  expect(app.shows("id:wish-pool-character-stats-toggle")).toBe(false);
  expect(app.shows("id:wish-pool-character-stats")).toBe(true);
  const row0 = mustLayout(app, "wish-progress-row-character-0");
  const row1 = mustLayout(app, "wish-progress-row-character-1");
  expect(Math.abs(row0.height - 42)).toBeLessThanOrEqual(1);
  expect(Math.abs(row1.height - 42)).toBeLessThanOrEqual(1);
  expect(
    Math.abs(row1.y - (row0.y + row0.height) - 6),
  ).toBeLessThanOrEqual(1);
  const icon0 = mustLayout(app, "wish-progress-icon-character-0");
  expect(Math.abs(icon0.width - 32)).toBeLessThanOrEqual(1);
  expect(Math.abs(icon0.height - 32)).toBeLessThanOrEqual(1);
  expect(app.shows("id:wish-progress-arrow-character-1")).toBe(false);
  await app.hover("id:wish-progress-row-character-1");
  expect(app.shows("id:wish-progress-arrow-character-1")).toBe(true);
  expect(app.shows("id:wish-progress-up-character-1 >> text:歪")).toBe(true);
  const badgeStyle = app.viewStyle("id:wish-progress-up-character-1");
  expect(badgeStyle?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.lossBadgeBg.toLowerCase()}ff`,
  );

  // Zero-record pool shows the centered empty note in the same 468px viewport.
  expect(app.shows("id:wish-pool-standard-progress >> text:暂无 5" + star + " 记录")).toBe(true);
  const emptyStandard = app.layout("id:wish-pool-standard-progress");
  expect(emptyStandard?.height).toBe(468);

  // Character four-star list has 20 rows inside the same internal scroll area.
  await app.press("wish-pool-character-four-star");
  expect(app.shows("id:wish-pool-character-progress-toggle")).toBe(false);
  expect(Math.abs(mustLayout(app, "wish-pool-character-progress").height - 468)).toBeLessThanOrEqual(1);
  const fourList = app.layout("id:wish-pool-character-progress-list");
  expect(fourList?.height ?? 0).toBeGreaterThan(468);
  expect(
    Math.abs(mustLayout(app, "wish-progress-row-character-19").height - 42),
  ).toBeLessThanOrEqual(1);
  expect(app.shows("id:wish-pool-character-four-note")).toBe(false);
  await app.scroll("id:wish-pool-character-progress", 300);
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
