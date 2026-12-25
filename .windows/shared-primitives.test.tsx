// Real Windows window contract for shared PropertyRow rows on the Settings
// page: regular and compact variants keep the 96px label spine and stay
// readable across light/dark switches.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`property row layout missing: ${selector}`);
  }
  return layout;
}

test("shared PropertyRow rows keep the 96px label spine on Settings in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 720,
    colorScheme: "light",
  });
  await app.press("id:nav-settings");
  expect(app.texts()).toContain("本地数据大小");
  expect(app.texts()).toContain("数据目录");

  for (const prefix of ["settings-database", "settings-data-directory"]) {
    const label = required(app, `id:${prefix}-label`);
    const value = required(app, `id:${prefix === "settings-database" ? "settings-database-size" : "settings-data-directory"}`);
    expect(label.width).toBe(96);
    expect(value.x).toBeGreaterThanOrEqual(label.x + label.width + 11.5);
  }

  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.shows("id:settings-database-size")).toBe(true);
  expect(app.shows("id:settings-data-directory")).toBe(true);
});
