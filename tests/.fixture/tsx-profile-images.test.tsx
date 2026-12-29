// Loopback real-image contract for issue 318: every representative profile
// icon kind must request the local fixture server and render a real image,
// while unresolved, 404 and offline states stay distinguishable.
import { expect, open, test } from "nsh/test";

function metric(app: Awaited<ReturnType<typeof open>>, name: string): number {
  const prefix = `${name}=`;
  const match = app.texts().find((text) => text.startsWith(prefix));
  return Number(match?.slice(prefix.length) ?? "0");
}

async function waitForReadyImages(app: Awaited<ReturnType<typeof open>>, ids: string[]) {
  for (const id of ids) {
    await app.waitFor(`id:${id}-image`, { timeout: 12000 });
    expect(app.shows(`id:${id}-placeholder`)).toBe(false);
  }
}

test("renders real loopback images for Nahida detail, overrides, fallbacks and errors", async () => {
  const app = await open("./ProfileImageContractProbe.tsx", {
    width: 1600,
    height: 1280,
    colorScheme: "light",
  });
  await app.waitFor("id:roster-character-open-Nahida-Dendro", { timeout: 12000 });
  await waitForReadyImages(app, [
    "roster-character-icon-Nahida-Dendro",
    "roster-weapon-icon-Nahida-Dendro",
    "roster-artifact-icon-Nahida-Dendro",
    "roster-character-icon-Amber-Pyro",
  ]);
  await app.press("id:probe-refresh");
  let log = app.texts().join("\n");
  expect(log.includes("/character_icon/UI_AvatarIcon_Nahida.png")).toBe(true);
  expect(metric(app, "served")).toBeGreaterThan(0);
  expect(metric(app, "notFound")).toBe(0);

  await app.press("id:roster-character-open-Nahida-Dendro");
  await app.waitFor("id:profile-character-detail-name >> text:纳西妲", {
    timeout: 12000,
  });
  const detailIcons = [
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
    "profile-character-detail-passive-1-icon",
    "profile-character-detail-passive-2-icon",
    ...Array.from(
      { length: 6 },
      (_, index) => `profile-character-detail-constellation-icon-${index + 1}`,
    ),
  ];
  await waitForReadyImages(app, detailIcons);
  await app.press("id:probe-refresh");
  log = app.texts().join("\n");
  expect(log.includes("/character_icon/UI_AvatarIcon_Nahida.png")).toBe(true);
  expect(log.includes("hoyolab-wiki/2023/11/08/")).toBe(true);
  expect(log.includes("hoyolab-wiki/2023/08/14/")).toBe(true);
  expect(
    log.includes("hoyolab-wiki/2022/11/01/47826599/6e1e5196da96bd65e549abe7fa861915_3411839031089085040.png"),
  ).toBe(true);

  // Direct item requests cover both override and official equip paths.
  await app.press("id:probe-request-item-override");
  await app.waitFor("id:probe-item-override >> text:ready", { timeout: 12000 });
  await app.press("id:probe-request-item-equip");
  await app.waitFor("id:probe-item-equip >> text:ready", { timeout: 12000 });
  await app.press("id:probe-refresh");
  log = app.texts().join("\n");
  expect(log.includes("/equip/UI_ItemIcon_202.png")).toBe(true);
  expect(log.includes("/hoyowiki/picture/object/Unagi%20Meat_icon.png")).toBe(true);

  // Unresolved keys report missing; 404 responses report not_found.
  await app.press("id:probe-request-missing");
  await app.waitFor("id:probe-missing-key >> text:missing:unresolved", {
    timeout: 12000,
  });
  await app.press("id:probe-fail-images-toggle");
  await app.press("id:probe-request-404");
  await app.waitFor("id:probe-request-404-result >> text:failed:not_found", {
    timeout: 12000,
  });
  await app.press("id:probe-refresh");
  await app.waitUntil(() => metric(app, "notFound") === 1, { timeout: 12000 });

  // Restore 200 responses for the equip-path detail contract on Amber.
  await app.press("id:probe-restore-images");
  await app.press("id:profile-character-detail-back");
  await app.waitFor("id:roster-character-open-Amber-Pyro", { timeout: 12000 });
  await app.press("id:roster-character-open-Amber-Pyro");
  await app.waitFor("id:profile-character-detail-name >> text:安柏", {
    timeout: 12000,
  });
  await waitForReadyImages(app, [
    "profile-character-detail-gacha",
    "profile-character-detail-weapon-icon",
    "profile-character-detail-artifact-icon-flower",
    "profile-character-detail-artifact-icon-plume",
    "profile-character-detail-artifact-icon-sands",
    "profile-character-detail-artifact-icon-goblet",
    "profile-character-detail-artifact-icon-circlet",
  ]);
  await app.press("id:probe-refresh");
  log = app.texts().join("\n");
  expect(log.includes("/equip/UI_EquipIcon_Sword_Blunt.png")).toBe(true);
  expect(log.includes("/equip/UI_RelicIcon_14001_4.png")).toBe(true);
  expect(log.includes("/equip/UI_RelicIcon_14001_3.png")).toBe(true);
  expect(
    log.includes("/hoyowiki/picture/character/%E5%AE%89%E6%9F%8F/avatar.png"),
  ).toBe(true);
}, 90000);

test("keeps offline profile icons on placeholders with a structured offline reason", async () => {
  const app = await open("./ProfileOfflineProbe.tsx", {
    width: 1200,
    height: 1000,
    colorScheme: "light",
  });
  await app.waitFor("id:roster-character-open-Traveler-Anemo", { timeout: 12000 });
  await app.waitFor("id:probe-offline-result >> text:failed:offline", {
    timeout: 12000,
  });
  await app.waitFor("id:roster-character-icon-Traveler-Anemo-placeholder", {
    timeout: 12000,
  });
  expect(app.shows("id:roster-character-icon-Traveler-Anemo-image")).toBe(false);
}, 90000);
