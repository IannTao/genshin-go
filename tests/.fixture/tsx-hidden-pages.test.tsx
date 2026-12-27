import { expect, open, test } from "nsh/test";

test("hidden inventory and achievement pages skip browse reads until active", async () => {
  const app = await open("./HiddenPagesProbe.tsx", {
    width: 1080,
    height: 1000,
  });
  await app.waitFor("id:probe-reset", { timeout: 12000 });
  await app.press("id:probe-reset");
  await app.waitFor("id:probe-inventory-count >> text:0");
  expect(app.shows("id:probe-achievements-count >> text:0")).toBe(true);

  // Changing the active UID re-evaluates both hidden pages without reading either store.
  await app.press("id:probe-change-uid");
  await app.press("id:probe-refresh");
  expect(app.shows("id:probe-inventory-count >> text:0")).toBe(true);
  expect(app.shows("id:probe-achievements-count >> text:0")).toBe(true);

  // Showing the achievements page activates only its browse query.
  await app.press("id:probe-show-achievements");
  await app.press("id:probe-refresh");
  await app.waitFor("id:probe-achievements-count >> text:1", { timeout: 8000 });
  expect(app.shows("id:probe-inventory-count >> text:0")).toBe(true);

  await app.press("id:probe-hide");
  await app.press("id:probe-change-uid");
  await app.press("id:probe-refresh");
  expect(app.shows("id:probe-inventory-count >> text:0")).toBe(true);

  await app.press("id:probe-show-inventory");
  await app.press("id:probe-refresh");
  await app.waitUntil(
    () => !app.shows("id:probe-inventory-count >> text:0"),
    { timeout: 8000 },
  );
}, 60000);
