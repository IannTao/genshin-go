// Real Windows 90-character layout/performance regression for issue 318.
// Saves repeatable 1920x1280 light/dark screenshots when
// GENSHIN_GO_PROFILE_SCREENSHOT_DIR is set.
import { expect, open, test } from "nsh/test";

function metric(app: Awaited<ReturnType<typeof open>>, name: string): number {
  const prefix = `${name}=`;
  const match = app.texts().find((text) => text.startsWith(prefix));
  return Number(match?.slice(prefix.length) ?? "0");
}

function fixtureFields(app: Awaited<ReturnType<typeof open>>) {
  const line = app.texts().find((text) => text.startsWith("fixtureInfo=")) ?? "";
  const fields: Record<string, string> = {};
  for (const pair of line.slice("fixtureInfo=".length).split(";")) {
    const index = pair.indexOf("=");
    if (index > 0) fields[pair.slice(0, index)] = pair.slice(index + 1);
  }
  return {
    count: Number(fields.count ?? "0"),
    firstFour: (fields.firstFour ?? "").split(",").filter(Boolean),
    last: fields.last ?? "",
  };
}

function screenshotDir(app: Awaited<ReturnType<typeof open>>): string {
  const line = app.texts().find((text) => text.startsWith("screenshotDir=")) ?? "";
  return line.slice("screenshotDir=".length).trim();
}

test("real window keeps 90-card four-column layout and caches detail icons", async () => {
  const app = await open("../ProfileLargeProbe.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.waitFor("id:roster-grid", { timeout: 30000 });
  const info = fixtureFields(app);
  expect(info.count).toBe(90);
  expect(info.firstFour.length).toBe(4);
  const firstCard = info.firstFour[0];
  await app.waitFor(`id:${firstCard}`, { timeout: 30000 });
  await app.waitFor(
    `id:${firstCard.replace("roster-character-open-", "roster-character-icon-")}-image`,
    { timeout: 20000 },
  );
  await app.waitFor(
    `id:${firstCard.replace("roster-character-open-", "roster-weapon-icon-")}-image`,
    { timeout: 20000 },
  );
  const shell = app.layout("id:launcher-page-shell");
  expect(shell).toBeTruthy();
  const cards = info.firstFour.map((id) => app.layout(`id:${id}`));
  for (const card of cards) expect(card).toBeTruthy();
  expect(Math.abs((cards[0] as { y: number }).y - (cards[1] as { y: number }).y)).toBeLessThanOrEqual(1.5);
  for (let index = 1; index < cards.length; index += 1) {
    const previous = cards[index - 1] as { x: number; width: number };
    const current = cards[index] as { x: number };
    expect(current.x).toBeGreaterThanOrEqual(previous.x + previous.width - 0.5);
  }
  for (const card of cards) {
    const box = card as { x: number; width: number; height: number };
    expect(box.width).toBeGreaterThan(280);
    expect(box.height).toBeGreaterThan(120);
    expect(box.x).toBeGreaterThanOrEqual((shell as { x: number }).x - 0.5);
    expect(box.x + box.width).toBeLessThanOrEqual(
      (shell as { x: number }).x + (shell as { width: number }).width + 0.5,
    );
  }
  await app.press("id:probe-refresh");
  expect(metric(app, "imgNotFound")).toBe(0);
  expect(metric(app, "served")).toBeGreaterThan(0);
  expect(metric(app, "plans")).toBe(0);
  expect(metric(app, "dashboard")).toBe(0);
  expect(app.shows("id:preset-character-strip")).toBe(false);

  const outDir = screenshotDir(app);
  if (outDir.length > 0) {
    await app.screenshot(`${outDir}/profile-large-90-light.png`);
    await app.setColorScheme("dark");
    await app.wait(200);
    await app.screenshot(`${outDir}/profile-large-90-dark.png`);
    await app.setColorScheme("light");
    await app.wait(160);
  }

  await app.press("id:probe-reset");
  await app.press("id:probe-refresh");
  await app.press(`id:${firstCard}`);
  await app.waitFor("id:profile-character-detail", { timeout: 12000 });
  await app.waitFor("id:profile-character-detail-back", { timeout: 12000 });
  await app.press("id:probe-refresh");
  expect(metric(app, "decodes")).toBe(0);
  expect(metric(app, "connections")).toBeLessThanOrEqual(2);
  expect(metric(app, "planner")).toBe(0);
  expect(metric(app, "rosterCards")).toBe(0);
  expect(metric(app, "details")).toBe(1);
  expect(metric(app, "selectMs")).toBeLessThan(500);
  const detailIcons = metric(app, "icon");
  await app.press("id:profile-character-detail-back");
  await app.waitFor(`id:${firstCard}`, { timeout: 12000 });
  await app.press("id:probe-refresh");
  expect(metric(app, "icon")).toBe(detailIcons);

  await app.scroll("id:launcher-profile-scroll", 6000);
  await app.waitFor(`id:${info.last}`, { timeout: 12000 });
  const lastCard = app.layout(`id:${info.last}`);
  expect(lastCard).toBeTruthy();
  expect((lastCard as { width: number }).width).toBeGreaterThan(280);
}, 180000);
