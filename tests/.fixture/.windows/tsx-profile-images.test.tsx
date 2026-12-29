// Real Windows real-image contract for issue 318: the contract fixture's
// loopback PNGs actually replace profile placeholders in a real window.
import { expect, open, test } from "nsh/test";

test("real window displays loopback images for Nahida detail instead of placeholders", async () => {
  const app = await open("../ProfileImageContractProbe.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.waitFor("id:roster-character-open-Nahida-Dendro", { timeout: 15000 });
  await app.waitFor("id:roster-character-icon-Nahida-Dendro-image", {
    timeout: 15000,
  });
  expect(app.shows("id:roster-character-icon-Nahida-Dendro-placeholder")).toBe(false);
  await app.press("id:roster-character-open-Nahida-Dendro");
  await app.waitFor("id:profile-character-detail-name >> text:纳西妲", {
    timeout: 15000,
  });
  for (const id of [
    "profile-character-detail-gacha",
    "profile-character-detail-weapon-icon",
    "profile-character-detail-artifact-icon-flower",
    "profile-character-detail-artifact-icon-plume",
    "profile-character-detail-artifact-icon-sands",
    "profile-character-detail-artifact-icon-goblet",
    "profile-character-detail-artifact-icon-circlet",
    "profile-character-detail-talent-normalAttack-icon",
    "profile-character-detail-talent-elementalSkill-icon",
    "profile-character-detail-talent-elementalBurst-icon",
    "profile-character-detail-passive-0-icon",
    "profile-character-detail-constellation-icon-1",
    "profile-character-detail-constellation-icon-6",
  ]) {
    await app.waitFor(`id:${id}-image`, { timeout: 15000 });
    expect(app.shows(`id:${id}-placeholder`)).toBe(false);
  }
  const portrait = app.layout("id:profile-character-detail-gacha-image");
  expect(portrait).toBeTruthy();
  expect((portrait as { width: number }).width).toBeGreaterThan(100);
  expect((portrait as { height: number }).height).toBeGreaterThan(100);
  await app.press("id:probe-refresh");
  const log = app.texts().join("\n");
  expect(log.includes("/character_icon/UI_AvatarIcon_Nahida.png")).toBe(true);
  expect(log.includes("hoyolab-wiki/2023/08/14/")).toBe(true);
  expect(
    log.includes("hoyolab-wiki/2022/11/01/47826599/6e1e5196da96bd65e549abe7fa861915_3411839031089085040.png"),
  ).toBe(true);
}, 120000);
