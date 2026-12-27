import { expect, open, test } from "nsh/test";

async function pressAndRefresh(app: Awaited<ReturnType<typeof open>>, button: string) {
  await app.press(button);
  await app.press("id:probe-refresh");
}

function metric(app: Awaited<ReturnType<typeof open>>, name: string): number {
  const prefix = `${name}=`;
  const match = app.texts().find((text) => text.startsWith(prefix));
  return Number(match?.slice(prefix.length) ?? "0");
}

test("dedupes shared profile icon requests and lazily renders the visible roster rows", async () => {
  const app = await open("./ProfileIconCacheProbe.tsx", {
    width: 1280,
    height: 1000,
  });
  await app.waitFor("id:probe-ready", { timeout: 12000 });
  await app.press("id:probe-reset");
  await app.press("id:probe-duplicates-toggle");
  await app.waitFor("id:dup-icon-0", { timeout: 8000 });
  await app.press("id:probe-refresh");
  await app.waitFor("id:probe-counter-icon >> text:icon=1", { timeout: 8000 });
  expect(app.shows("id:dup-icon-0")).toBe(true);
  expect(app.shows("id:dup-icon-89")).toBe(true);

  await pressAndRefresh(app, "id:probe-duplicates-toggle");
  await pressAndRefresh(app, "id:probe-duplicates-toggle");
  await app.waitFor("id:probe-counter-icon >> text:icon=1", { timeout: 8000 });

  await pressAndRefresh(app, "id:probe-switch-icon");
  await app.waitFor("id:probe-counter-icon >> text:icon=2", { timeout: 8000 });
  await pressAndRefresh(app, "id:probe-switch-icon");
  await app.waitFor("id:probe-counter-icon >> text:icon=2", { timeout: 8000 });
  await pressAndRefresh(app, "id:probe-duplicates-toggle");

  // A hidden preset tab never mounts its 90-character avatar strip or icons.
  await app.press("id:probe-reset");
  await pressAndRefresh(app, "id:probe-hidden-presets-toggle");
  await app.waitFor("id:probe-counter-icon >> text:icon=0", { timeout: 8000 });
  expect(app.shows("id:preset-character-strip")).toBe(false);
  expect(app.shows("id:preset-character-avatar-Hidden0-Pyro")).toBe(false);
  await pressAndRefresh(app, "id:probe-hidden-presets-toggle");

  // The 90-card roster virtualizes to the visible window instead of requesting 270 icons.
  await app.press("id:probe-reset");
  await pressAndRefresh(app, "id:probe-synthetic-roster-toggle");
  await app.waitFor("id:synthetic-open-0", { timeout: 8000 });
  expect(app.shows("id:synthetic-open-89")).toBe(false);
  await app.press("id:probe-refresh");
  await app.waitUntil(
    () => {
      const calls = metric(app, "icon");
      return calls > 0 && calls < 180;
    },
    { timeout: 8000 },
  );
  expect(metric(app, "icon")).toBeLessThan(180);

  await app.scroll("id:probe-synthetic-scroll", 6000);
  await app.waitFor("id:synthetic-open-89", { timeout: 8000 });
}, 90000);

test("skips hidden growth aggregate queries and reuses cached icons across list and detail", async () => {
  const app = await open("./ProfilePerfProbe.tsx", {
    width: 1280,
    height: 1000,
  });
  await app.waitFor("id:roster-character-open-Traveler-Anemo", { timeout: 12000 });
  await pressAndRefresh(app, "id:probe-reset");

  expect(metric(app, "plans")).toBe(0);
  expect(metric(app, "dashboard")).toBe(0);
  expect(app.shows("id:preset-character-strip")).toBe(false);
  expect(app.shows("id:preset-character-avatar-Traveler-Anemo")).toBe(false);

  await app.press("id:roster-character-open-Traveler-Anemo");
  await app.waitFor("id:profile-character-detail-name >> text:空", { timeout: 8000 });
  await app.press("id:probe-refresh");
  expect(metric(app, "plans")).toBe(0);
  expect(metric(app, "dashboard")).toBe(0);
  await app.waitUntil(
    () => metric(app, "icon") > 0 && metric(app, "icon") < 40,
    { timeout: 8000 },
  );
  const detailIcons = metric(app, "icon");
  expect(detailIcons).toBeLessThan(40);

  await app.press("id:profile-character-detail-back");
  await app.waitFor("id:roster-character-open-Traveler-Anemo", { timeout: 8000 });
  await app.press("id:probe-refresh");
  expect(metric(app, "icon")).toBe(detailIcons);

  await app.press("id:profile-tab-growth");
  await app.waitFor("id:growth-left-column", { timeout: 8000 });
  await app.press("id:probe-refresh");
  await app.waitFor("id:probe-counter-plans >> text:plans=2", { timeout: 8000 });
  expect(metric(app, "dashboard")).toBe(1);

  await app.press("id:profile-tab-roster");
  await app.waitFor("id:roster-character-open-Amber-Pyro", { timeout: 8000 });
  await app.press("id:probe-reset");
  await app.press("id:roster-character-open-Amber-Pyro");
  await app.waitFor("id:profile-character-detail-name >> text:安柏", { timeout: 8000 });
  await app.press("id:probe-refresh");
  expect(metric(app, "plans")).toBe(0);
  expect(metric(app, "dashboard")).toBe(0);

  await app.press("id:profile-tab-planner");
  await app.waitFor("id:preset-character-strip", { timeout: 8000 });
  expect(app.shows("id:preset-character-avatar-Traveler-Anemo")).toBe(true);
  expect(app.shows("id:preset-wear-section")).toBe(true);

  // Non-wear planner sub-tabs unmount the wear views, character strip and
  // preset cards without requesting any extra icons.
  await app.press("id:probe-refresh");
  const wearIcons = metric(app, "icon");
  await app.press("id:planner-section-optimize");
  await app.waitFor("id:planner-targets-section", { timeout: 8000 });
  expect(app.shows("id:preset-wear-section")).toBe(false);
  expect(app.shows("id:preset-characters-card")).toBe(false);
  expect(app.shows("id:preset-character-strip")).toBe(false);
  expect(app.shows("id:preset-character-avatar-Traveler-Anemo")).toBe(false);
  expect(app.texts()).not.toContain("选择角色");
  await app.press("id:probe-refresh");
  expect(metric(app, "icon")).toBe(wearIcons);

  await app.press("id:planner-section-resource");
  await app.waitFor("id:planner-resource-empty-targets", { timeout: 8000 });
  expect(app.shows("id:preset-wear-section")).toBe(false);
  expect(app.shows("id:preset-characters-card")).toBe(false);
  expect(app.shows("id:preset-character-strip")).toBe(false);
  expect(app.texts()).not.toContain("选择角色");
  await app.press("id:probe-refresh");
  expect(metric(app, "icon")).toBe(wearIcons);

  await app.press("id:planner-section-wear");
  await app.waitFor("id:preset-character-strip", { timeout: 8000 });
  expect(app.shows("id:preset-wear-section")).toBe(true);
}, 90000);

test("optimistically opens character detail and rolls back on failure or interruption", async () => {
  const app = await open("./ProfileOptimisticProbe.tsx", {
    width: 1280,
    height: 1000,
  });
  await app.waitFor("id:roster-character-open-Traveler-Anemo", { timeout: 12000 });

  await app.press("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-character-detail-loading")).toBe(true);
  await app.waitFor("id:profile-character-detail-name >> text:空", { timeout: 8000 });
  expect(app.shows("id:profile-character-detail-loading")).toBe(false);

  await app.press("id:profile-character-detail-back");
  await app.waitFor("id:roster-character-open-Amber-Pyro", { timeout: 8000 });
  await app.press("id:probe-fail-next");
  await app.press("id:roster-character-open-Amber-Pyro");
  expect(app.shows("id:profile-character-detail-loading")).toBe(true);
  await app.waitFor("id:roster-character-open-Amber-Pyro", { timeout: 8000 });
  await app.waitFor("id:profile-character-detail-loading", { state: "gone", timeout: 8000 });
  expect(app.shows("id:profile-character-detail")).toBe(false);

  await app.press("id:roster-character-open-Traveler-Anemo");
  expect(app.shows("id:profile-character-detail-loading")).toBe(true);
  await app.press("id:profile-character-detail-back");
  await app.waitFor("id:roster-character-open-Traveler-Anemo", { timeout: 8000 });
  await app.wait(700);
  expect(app.shows("id:profile-character-detail-loading")).toBe(false);
  expect(app.shows("id:profile-character-detail")).toBe(false);
}, 90000);
