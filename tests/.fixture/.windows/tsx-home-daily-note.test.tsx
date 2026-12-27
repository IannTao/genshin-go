// Real Windows window keyboard contract for the Home real-time daily note
// detail dialog: default dialog role, Escape close and trigger focus return.
import { expect, open, test } from "nsh/test";

test("Home daily note detail dialog keeps Escape and focus restoration in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.waitFor("id:home-daily-note-card");
  await app.press("id:home-note-bind");
  await app.waitFor("id:account-empty-scan", { timeout: 8000 });
  await app.press("模拟扫码确认");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await app.press("id:nav-home");
  await app.waitFor("id:home-note-more", { timeout: 12000 });
  await app.waitUntil(() => app.texts().some((line) => line.startsWith("同步于 ")), {
    timeout: 12000,
  });
  await app.waitFor("id:home-note-icon-resin-image");
  expect(app.shows("id:home-note-lixing-period >> text:8/8")).toBe(true);
  expect(app.shows("id:home-note-lixing-week >> text:5/5")).toBe(true);

  await app.press("id:home-note-more");
  await app.waitFor("id:home-note-detail-dialog");
  expect(app.accessibility("id:home-note-detail-dialog")?.role).toBe("dialog");
  expect(app.shows("id:home-note-detail-dialog >> text:实时便签详情")).toBe(true);
  expect(app.shows("id:home-note-detail-boss >> text:3/3")).toBe(true);
  expect(app.shows("id:home-note-detail-expedition-summary >> text:5/5")).toBe(true);
  expect(app.shows("id:home-note-detail-expedition-4 >> text:久岐忍")).toBe(true);
  expect(app.viewStyle("id:home-note-detail-card")?.boxShadow).toBeFalsy();

  await app.keyboard.press("escape");
  await app.waitFor("id:home-note-detail-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:home-note-detail-dialog");
  await app.press("id:home-note-detail-close");
  await app.waitFor("id:home-note-detail-dialog", { state: "gone" });
  await app.waitFor("id:home-daily-note-card");
});
