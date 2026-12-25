// Real Windows window keyboard and 760px wrapping contracts for the shared Pagination pager.
import { expect, open, test } from "nsh/test";

test("TSX pagination keeps keyboard activation and 760px wrapping in a real Windows window", async () => {
  const app = await open("../PaginationProbe.tsx", {
    width: 760,
    height: 600,
    colorScheme: "light",
  });
  expect(app.shows("id:fixture-pager-page-1")).toBe(true);
  expect(app.accessibility("id:fixture-pager-page-10")?.current).toBe("page");

  const pager = app.layout("id:fixture-pager");
  if (!pager) {
    throw new Error("pagination layout missing");
  }
  for (const page of [1, 8, 9, 10, 11, 12, 20]) {
    const button = app.layout(`id:fixture-pager-page-${page}`);
    if (!button) {
      throw new Error(`page ${page} layout missing`);
    }
    expect(button.width).toBeGreaterThanOrEqual(35.5);
    expect(button.height).toBeGreaterThanOrEqual(35.5);
    expect(button.x).toBeGreaterThanOrEqual(pager.x - 0.5);
    expect(button.x + button.width).toBeLessThanOrEqual(pager.x + pager.width + 0.5);
  }
  const prev = app.layout("id:fixture-pager-prev");
  const next = app.layout("id:fixture-pager-next");
  if (!prev || !next) {
    throw new Error("pagination prev/next layout missing");
  }
  expect(prev.x).toBeGreaterThanOrEqual(pager.x - 0.5);
  expect(prev.x + prev.width).toBeLessThanOrEqual(pager.x + pager.width + 0.5);
  expect(next.x).toBeGreaterThanOrEqual(pager.x - 0.5);
  expect(next.x + next.width).toBeLessThanOrEqual(pager.x + pager.width + 0.5);
  expect(next.y).toBeGreaterThanOrEqual(prev.y);

  // From the anchor input, Tab reaches 上一页 and Enter moves one page back.
  await app.type("pager-focus-anchor", "x");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("第 9/20 页");

  // Tab moves to the first page button; Enter jumps directly to page 1.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("第 1/20 页");
  expect(app.accessibility("id:fixture-pager-page-1")?.current).toBe("page");
});
