// Real Windows wide-desktop layout contract for the default 1920x1280 window:
// every workbench page stays centered inside its content ceiling and inside the
// main content region without horizontal overflow or shell padding drift.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`wide layout missing: ${selector}`);
  }
  return layout;
}

test("default 1920x1280 desktop keeps all workbench pages centered at their content ceilings", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  const pages = [
    { key: "home", nav: "id:nav-home", maxWidth: 1440 },
    { key: "game", nav: "id:nav-game", maxWidth: 1440 },
    { key: "profile", nav: "id:nav-profile", maxWidth: 1600 },
    { key: "wishes", nav: "id:nav-wishes", maxWidth: 1600 },
    { key: "inventory", nav: "id:nav-inventory", maxWidth: 1600 },
    { key: "achievements", nav: "id:nav-achievements", maxWidth: 1600 },
    { key: "encyclopedia", nav: "id:nav-encyclopedia", maxWidth: 1600 },
    { key: "plugins", nav: "id:nav-plugins", maxWidth: 1440 },
    { key: "settings", nav: "id:nav-settings", maxWidth: 1120 },
    { key: "account", nav: "id:nav-account", maxWidth: 1600 },
  ] as const;

  for (const page of pages) {
    await app.press(page.nav);
    await app.wait(180);
    const shell = required(app, "id:launcher-page-shell");
    const title = required(app, "id:launcher-page-title");
    const content = required(app, "id:launcher-content-area");

    expect(Math.abs(shell.width - page.maxWidth)).toBeLessThanOrEqual(1);
    const padding = title.x - shell.x;
    expect(Math.abs(padding - 28)).toBeLessThanOrEqual(1.5);
    expect(shell.x).toBeGreaterThanOrEqual(content.x - 0.5);
    expect(shell.x + shell.width).toBeLessThanOrEqual(
      content.x + content.width + 0.5,
    );
    const leftGap = shell.x - content.x;
    const rightGap = content.x + content.width - (shell.x + shell.width);
    expect(Math.abs(leftGap - rightGap)).toBeLessThanOrEqual(4);
    expect(title.x + title.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);
  }
});
