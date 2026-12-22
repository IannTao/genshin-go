// Real Windows window contract for the 48px hidden custom title bar: its
// right-hand theme button (and every other topbar control) must stay clear
// of the platform-drawn minimize / maximize / close caption buttons.
//
// NSH 0.10.1 draws three 46pt caption buttons at the window's right edge on
// Windows (`nsh-platform-windows` `BUTTON_WIDTH = 46`, 3 * 46 = 138pt),
// reports that area through `titleBar().right`, and `nsh/base`'s `TitleBar`
// pads its content by it. The app adds its own 12pt edge spacing inside that
// inset: 138 + 12 = 150pt from the window's right edge.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

const WINDOWS_CAPTION_WIDTH = 3 * 46;
const TOPBAR_EDGE_GAP = 12;
const TOPBAR_HEIGHT = 48;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`topbar layout missing: ${selector}`);
  }
  return layout;
}

async function expectSafeTopbar(
  app: TestApp,
  viewport: { width: number; height: number; label: string },
  colorScheme: "light" | "dark",
) {
  await app.setViewport(viewport.width, viewport.height);
  await app.setColorScheme(colorScheme);
  await app.wait(120);

  const root = required(app, "id:launcher-root");
  const topbar = required(app, "id:launcher-topbar");
  const content = required(app, "id:launcher-topbar-content");
  const sidebar = required(app, "id:launcher-sidebar-toggle");
  const theme = required(app, "id:launcher-theme-toggle");

  // The topbar and its content row span the real window width; the content
  // row ends before the platform caption buttons, not under them.
  expect(topbar.y).toBe(0);
  expect(topbar.height).toBe(TOPBAR_HEIGHT);
  expect(topbar.width).toBe(root.width);
  expect(content.height).toBe(TOPBAR_HEIGHT);
  expect(content.width).toBeLessThanOrEqual(
    root.width - WINDOWS_CAPTION_WIDTH + 0.5,
  );
  expect(content.x + content.width).toBeLessThanOrEqual(
    root.width - WINDOWS_CAPTION_WIDTH + 0.5,
  );

  // The app's 12pt edge spacing sits inside the platform-safe content row.
  expect(sidebar.x).toBeGreaterThanOrEqual(TOPBAR_EDGE_GAP - 0.5);
  expect(sidebar.x + sidebar.width).toBeLessThanOrEqual(
    content.x + content.width,
  );
  expect(theme.height).toBeGreaterThan(0);
  expect(theme.y).toBeGreaterThanOrEqual(0);
  expect(theme.y + theme.height).toBeLessThanOrEqual(TOPBAR_HEIGHT);
  expect(content.x + content.width - (theme.x + theme.width)).toBeGreaterThanOrEqual(
    TOPBAR_EDGE_GAP - 0.5,
  );

  // No topbar control — the theme toggle included — enters the caption area.
  const reserved = WINDOWS_CAPTION_WIDTH + TOPBAR_EDGE_GAP;
  expect(root.width - (theme.x + theme.width)).toBeGreaterThanOrEqual(
    reserved - 0.5,
  );
}

test("topbar theme toggle stays clear of Windows caption buttons at narrow, wide and maximized viewports", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 720,
    colorScheme: "light",
  });

  const viewports = [
    { width: 760, height: 600, label: "narrow" },
    { width: 1040, height: 720, label: "wide" },
    { width: 1920, height: 1080, label: "maximized" },
  ];
  for (const viewport of viewports) {
    for (const colorScheme of ["light", "dark"] as const) {
      await expectSafeTopbar(app, viewport, colorScheme);
    }
  }
});

test("topbar controls remain independently clickable at the smallest Windows viewport", async () => {
  const app = await open("../App.tsx", {
    width: 760,
    height: 600,
    colorScheme: "light",
  });
  await app.wait(120);
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-theme-toggle");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  await app.press("id:launcher-theme-toggle");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
});
