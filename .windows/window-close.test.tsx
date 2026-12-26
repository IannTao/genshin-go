// Real Windows caption-button contract for the launcher's close lifecycle:
// clicking the platform-drawn × must run the persisted close behavior
// (`quit` exits the process, `tray` hides the window and keeps it running).
//
// Run with an isolated GENSHIN_GO_DATA_DIR and APPDATA plus
// NSH_APP_DIR=<repo root> (or a packaged nsh/app.json) so the app installs its
// standalone window lifecycle, as `nsh run` and packaged builds do.
import { expect, open, test } from "nsh/test";

test("clicking the close button hides to tray when close-to-tray is selected", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 720,
    colorScheme: "light",
  });
  await app.waitFor("id:launcher-root");
  await app.press("id:nav-settings");
  await app.press("id:startup-close-tray");
  await app.waitUntil(
    () => app.accessibility("id:startup-close-tray")?.checked === "true",
    { timeout: 5000 },
  );

  await app.window("main").pressClose();

  expect(app.window("main").state()?.visible).toBe(false);
  // The process stays alive for the tray after hiding its main window.
  expect(app.windowIds()).toEqual(["main"]);
});

test("clicking the close button quits the app with the default close behavior", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 720,
    colorScheme: "light",
  });
  await app.waitFor("id:launcher-root");
  expect(app.window("main").state()?.visible).toBe(true);
  await app.press("id:nav-settings");
  await app.press("id:startup-close-quit");
  await app.waitUntil(
    () => app.accessibility("id:startup-close-quit")?.checked === "true",
    { timeout: 5000 },
  );
  await app.wait(120);

  let hostLeft = false;
  try {
    await app.window("main").pressClose();
  } catch (error) {
    const message = String(error);
    if (message.includes("the host left")) {
      hostLeft = true;
    } else {
      throw error;
    }
  }
  expect(hostLeft).toBe(true);
});
