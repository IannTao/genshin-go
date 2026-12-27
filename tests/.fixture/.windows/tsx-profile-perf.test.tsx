// Real Windows contract for issue 317: optimistic detail loading/rollback and
// hidden growth queries stay idle while cached roster icons are reused.
import { expect, open, test } from "nsh/test";

function metric(app: Awaited<ReturnType<typeof open>>, name: string): number {
  const prefix = `${name}=`;
  const match = app.texts().find((text) => text.startsWith(prefix));
  return Number(match?.slice(prefix.length) ?? "0");
}

test("real window shows optimistic detail loading and keeps hidden growth idle", async () => {
  const optimistic = await open("../ProfileOptimisticProbe.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await optimistic.waitFor("id:roster-character-open-Traveler-Anemo", {
    timeout: 12000,
  });
  await optimistic.press("id:roster-character-open-Traveler-Anemo");
  expect(optimistic.shows("id:profile-character-detail-loading")).toBe(true);
  await optimistic.waitFor("id:profile-character-detail-name >> text:空", {
    timeout: 8000,
  });
  expect(optimistic.shows("id:profile-character-detail")).toBe(true);
  await optimistic.press("id:profile-character-detail-back");
  await optimistic.waitFor("id:roster-character-open-Amber-Pyro", {
    timeout: 8000,
  });
  await optimistic.press("id:probe-fail-next");
  await optimistic.press("id:roster-character-open-Amber-Pyro");
  expect(optimistic.shows("id:profile-character-detail-loading")).toBe(true);
  await optimistic.waitFor("id:roster-character-open-Amber-Pyro", {
    timeout: 8000,
  });
  await optimistic.waitFor("id:profile-character-detail-loading", {
    state: "gone",
    timeout: 8000,
  });
  expect(optimistic.shows("id:profile-character-detail")).toBe(false);

  const perf = await open("../ProfilePerfProbe.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await perf.waitFor("id:roster-character-open-Traveler-Anemo", {
    timeout: 12000,
  });
  await perf.press("id:probe-reset");
  await perf.press("id:probe-refresh");
  expect(metric(perf, "plans")).toBe(0);
  expect(metric(perf, "dashboard")).toBe(0);
  expect(perf.shows("id:preset-character-strip")).toBe(false);
  await perf.press("id:roster-character-open-Traveler-Anemo");
  await perf.waitFor("id:profile-character-detail-name >> text:空", {
    timeout: 8000,
  });
  await perf.press("id:probe-refresh");
  expect(metric(perf, "plans")).toBe(0);
  expect(metric(perf, "dashboard")).toBe(0);
  const detailIcons = metric(perf, "icon");
  expect(detailIcons).toBeLessThan(40);
  await perf.press("id:profile-character-detail-back");
  await perf.waitFor("id:roster-character-open-Traveler-Anemo", {
    timeout: 8000,
  });
  await perf.press("id:probe-refresh");
  expect(metric(perf, "icon")).toBe(detailIcons);
}, 120000);
