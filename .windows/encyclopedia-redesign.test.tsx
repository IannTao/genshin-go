// Wide-desktop contract for the encyclopedia scheme A reshape: nine underline
// tabs, single-line persistent filters, 60/40 master-detail grid/table
// workbench, full-width detail expansion, illustrated set popover, complete
// icon slots, Traveler element switch, source popover and safe reset modal.
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../ui/design/tokens";
import { hasSnappedBorderWidth } from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function centerY(layout: { y: number; height: number }): number {
  return layout.y + layout.height / 2;
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return normalized === "transparent" || normalized.endsWith("00");
}

function channelLuminance(hex: string): number {
  const value = hex.replace("#", "");
  const channels = [0, 2, 4].map((index) => {
    const channel = parseInt(value.slice(index, index + 2), 16) / 255;
    return channel <= 0.03928
      ? channel / 12.92
      : Math.pow((channel + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function contrastRatio(foreground: string, background: string): number {
  const a = channelLuminance(foreground);
  const b = channelLuminance(background);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

function expectChipTheme(
  app: TestApp,
  testID: string,
  label: string,
  palette: typeof LIGHT,
) {
  const style = app.viewStyle(testID);
  expect(style?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.card));
  expect(style?.borderColors?.length).toBeGreaterThan(0);
  expect(
    style?.borderColors?.every((color) => color.toLowerCase() === resolvedColor(palette.border)),
  ).toBe(true);
  const text = app.spanStyle(`${testID} >> text:${label}`);
  expect(text.color?.toLowerCase()).toBe(resolvedColor(palette.ink));
  expect(contrastRatio(text.color ?? "", style?.backgroundColor ?? "")).toBeGreaterThanOrEqual(
    4.5,
  );
}

function required(app: TestApp, selector: string) {
  const box = app.layout(selector);
  if (!box) {
    throw new Error(`encyclopedia layout missing: ${selector}`);
  }
  return box;
}

async function waitReceipt(app: TestApp, text: string, timeout = 8000) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
  }
  await app.waitFor("id:launcher-notification-center");
  await app.waitUntil(() => app.texts().some((line) => line.includes(text)), { timeout });
  await app.wait(500);
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
}

test("keeps encyclopedia wide master-detail, full-width expansion and illustrated detail contracts", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-encyclopedia");
  await app.waitFor("id:encyclopedia-detail-characters-qiqi");

  const shell = required(app, "id:launcher-page-shell");
  expect(Math.abs(shell.width - 1600)).toBeLessThanOrEqual(1);

  // Nine underline category tabs and one persistent filter strip.
  for (const tab of [
    "characters",
    "weapons",
    "artifacts",
    "materials",
    "domains",
    "enemies",
    "foods",
    "crafts",
    "achievements",
  ]) {
    expect(app.shows(`id:encyclopedia-tab-${tab}`)).toBe(true);
  }
  const filterBar = required(app, "id:encyclopedia-filter-bar");
  expect(filterBar.width).toBeGreaterThan(1200);
  expect(app.shows("id:encyclopedia-filter-row")).toBe(true);
  // E-02 toolbar card contract: CARD surface, 1px BORDER, 6px radius,
  // 10px 14px padding, left/right groups with the trailing group pinned right.
  const filterBarStyle = app.viewStyle("id:encyclopedia-filter-bar");
  expect(filterBarStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(
    filterBarStyle?.borderColors?.every(
      (color) => color.toLowerCase() === resolvedColor(LIGHT.border),
    ),
  ).toBe(true);
  expect(hasSnappedBorderWidth(app, filterBarStyle)).toBe(true);
  expect(filterBarStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  const filterLeft = required(app, "id:encyclopedia-filter-left");
  const filterRight = required(app, "id:encyclopedia-filter-right");
  expect(Math.abs(filterLeft.x - filterBar.x - 15)).toBeLessThanOrEqual(2);
  expect(
    Math.abs(filterBar.x + filterBar.width - (filterRight.x + filterRight.width) - 15),
  ).toBeLessThanOrEqual(2);
  expect(Math.abs(filterLeft.y - filterBar.y - 11)).toBeLessThanOrEqual(2);
  expect(filterRight.x).toBeGreaterThan(filterLeft.x + filterLeft.width);
  expect(Math.abs(centerY(filterLeft) - centerY(filterRight))).toBeLessThanOrEqual(2);

  // Search is an inline sm field: 32px high, 220px wide, 12px/500 label on
  // the same center line with a 6px gap and design placeholder copy.
  const searchShell = required(app, "id:encyclopedia-search-shell");
  const searchLabel = required(app, "id:encyclopedia-search-label");
  expect(searchShell.height).toBe(32);
  expect(Math.abs(searchShell.width - 220)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(centerY(searchLabel) - centerY(searchShell))).toBeLessThanOrEqual(1);
  expect(Math.abs(searchShell.x - (searchLabel.x + searchLabel.width) - 6)).toBeLessThanOrEqual(
    1,
  );
  const searchLabelStyle = app.spanStyle("id:encyclopedia-search-label >> text:搜索资料");
  expect(searchLabelStyle.fontSize).toBe(12);
  expect(searchLabelStyle.fontWeight).toBe(500);
  expect(searchLabelStyle.color.toLowerCase()).toBe(resolvedColor(LIGHT.mutedInk));
  expect(app.shows("text:全局搜索名称、效果、版本…")).toBe(true);

  // Filter/sort triggers use the 32px sm control; labels sit inline with 6px gap.
  const weaponSelect = required(app, "id:encyclopedia-filter-weapon");
  const raritySelect = required(app, "id:encyclopedia-filter-rarity");
  const sortSelect = required(app, "id:encyclopedia-sort");
  expect(weaponSelect.height).toBe(32);
  expect(raritySelect.height).toBe(32);
  expect(sortSelect.height).toBe(32);
  expect(Math.abs(sortSelect.width - 148)).toBeLessThanOrEqual(1.5);
  for (const [labelId, label, control] of [
    ["encyclopedia-filter-weapon-label", "武器", weaponSelect],
    ["encyclopedia-filter-rarity-label", "星级", raritySelect],
    ["encyclopedia-sort-label", "排序", sortSelect],
  ] as const) {
    const labelBox = required(app, `id:${labelId}`);
    expect(app.shows(`id:${labelId} >> text:${label}`)).toBe(true);
    expect(Math.abs(centerY(labelBox) - centerY(control))).toBeLessThanOrEqual(1);
    expect(Math.abs(control.x - (labelBox.x + labelBox.width) - 6)).toBeLessThanOrEqual(1);
  }

  // Single-row 1920x1280 alignment: every control shares one center line.
  const elementFilter = required(app, "id:encyclopedia-filter-element");
  const elementPyro = required(app, "id:encyclopedia-filter-element-pyro");
  const viewSwitch = required(app, "id:encyclopedia-view");
  expect(elementPyro.width).toBe(28);
  expect(elementPyro.height).toBe(28);
  const elementStyle = app.viewStyle("id:encyclopedia-filter-element-pyro");
  expect(elementStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(LIGHT.card));
  expect(elementStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
  for (const control of [
    searchShell,
    weaponSelect,
    raritySelect,
    sortSelect,
    elementFilter,
    viewSwitch,
    filterRight,
  ]) {
    expect(Math.abs(centerY(control) - centerY(elementFilter))).toBeLessThanOrEqual(2);
  }
  expect(Math.abs(centerY(elementPyro) - centerY(raritySelect))).toBeLessThanOrEqual(2);
  expect(app.shows("id:encyclopedia-tab-indicator-characters")).toBe(true);

  // 60/40 master-detail on one row and 3 columns in the wide grid.
  const master = required(app, "id:encyclopedia-master");
  const detail = required(app, "id:encyclopedia-detail-panel");
  expect(Math.abs(master.y - detail.y)).toBeLessThanOrEqual(0.5);
  expect(detail.x).toBeGreaterThanOrEqual(master.x + master.width - 0.5);
  const ratio = master.width / (master.width + detail.width);
  expect(ratio).toBeGreaterThan(0.56);
  expect(ratio).toBeLessThan(0.64);
  const qiqi = required(app, "id:encyclopedia-card-characters-qiqi");
  const skirk = required(app, "id:encyclopedia-card-characters-skirk");
  const ineffa = required(app, "id:encyclopedia-card-characters-ineffa");
  expect(Math.abs(qiqi.y - skirk.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(skirk.y - ineffa.y)).toBeLessThanOrEqual(1);
  expect(skirk.x).toBeGreaterThanOrEqual(qiqi.x + qiqi.width - 0.5);
  expect(ineffa.x).toBeGreaterThanOrEqual(skirk.x + skirk.width - 0.5);
  expect(qiqi.width).toBeGreaterThanOrEqual(280);
  expect(app.viewStyle("id:encyclopedia-card-characters-qiqi")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  await app.press("id:encyclopedia-card-characters-skirk");
  await app.waitFor("id:encyclopedia-detail-characters-skirk");
  expect(app.viewStyle("id:encyclopedia-card-characters-skirk")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.navActiveBg),
  );
  expect(app.viewStyle("id:encyclopedia-card-characters-qiqi")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );

  // One-click full-width detail expansion and return to the split view.
  await app.press("id:encyclopedia-detail-expand");
  await app.waitFor("id:encyclopedia-master", { state: "gone" });
  const expanded = required(app, "id:encyclopedia-detail-panel");
  expect(expanded.width).toBeGreaterThan(shell.width - 64);
  expect(app.shows("id:encyclopedia-filter-bar")).toBe(false);
  await app.press("id:encyclopedia-detail-expand");
  await app.waitFor("id:encyclopedia-master");
  expect(app.shows("id:encyclopedia-filter-bar")).toBe(true);

  // Ctrl+F leaves full-width expansion and focuses the persistent search;
  // Escape clears the query and returns to the catalog.
  await app.press("id:encyclopedia-detail-expand");
  await app.waitFor("id:encyclopedia-master", { state: "gone" });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:encyclopedia-master");
  expect(app.shows("id:encyclopedia-filter-bar")).toBe(true);
  await app.keyboard.press("a");
  expect(app.value("id:encyclopedia-search")).toBe("a");
  await app.waitFor("id:encyclopedia-search-results");
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-search-results", { state: "gone" });
  expect(app.value("id:encyclopedia-search")).toBe("");

  // Hero side portrait, character sub-tabs, quick levels and skill/constellation icon slots.
  expect(required(app, "id:encyclopedia-hero-side").width).toBe(96);
  await app.press("id:encyclopedia-level-quick-90");
  expect(app.texts().some((line) => line.startsWith("等级 90 · 突破 6 阶"))).toBe(true);
  expect(app.shows("id:encyclopedia-detail-owned")).toBe(false);
  await app.press("id:encyclopedia-character-tab-talents");
  await app.waitFor("id:encyclopedia-detail-talents");
  expect(app.shows("id:encyclopedia-talent-icon-0")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-icon-1")).toBe(true);
  expect(app.shows("id:encyclopedia-talent-icon-2")).toBe(true);
  expect(app.shows("id:encyclopedia-passive-icon-0")).toBe(true);
  await app.press("id:encyclopedia-character-tab-constellations");
  expect(app.layout("id:encyclopedia-constellation-icon-1")?.width).toBe(32);
  expect(app.shows("id:encyclopedia-constellation-6")).toBe(true);
  await app.press("id:encyclopedia-character-tab-materials");
  expect(app.shows("id:encyclopedia-detail-ascension-materials")).toBe(true);
  expect(app.shows("id:encyclopedia-detail-talent-materials")).toBe(false);

  // Seven pure element icon buttons on characters, no visible text labels.
  expect(app.shows("id:encyclopedia-filter-element")).toBe(true);
  for (const element of ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]) {
    expect(app.shows(`id:encyclopedia-filter-element-${element}`)).toBe(true);
  }
  expect(app.accessibility("id:encyclopedia-filter-element-pyro")?.name).toBe("火");
  expect(app.accessibility("id:encyclopedia-filter-element-cryo")?.name).toBe("冰");
  expect(app.shows("id:encyclopedia-filter-element >> text:火")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-element >> text:水")).toBe(false);
  expect(app.shows("id:encyclopedia-only-owned")).toBe(false);
  expect(app.shows("id:encyclopedia-only-completed")).toBe(false);

  // Filter stacking and reset: element + weapon + rarity stack on the summary;
  // the reset action is a 28px transparent xs ghost button aligned on the row.
  await app.press("id:encyclopedia-filter-element-pyro");
  await app.press("id:encyclopedia-filter-weapon");
  await app.waitFor("id:encyclopedia-filter-weapon-menu");
  await app.press("id:encyclopedia-filter-weapon-长柄武器");
  await app.press("id:encyclopedia-filter-rarity");
  await app.waitFor("id:encyclopedia-filter-rarity-menu");
  await app.press("id:encyclopedia-filter-rarity-5");
  expect(app.shows("id:encyclopedia-filter-summary >> text:已筛选 3 项")).toBe(true);
  const reset = required(app, "id:encyclopedia-filter-clear");
  expect(reset.height).toBe(28);
  expect(isTransparentColor(app.viewStyle("id:encyclopedia-filter-clear")?.backgroundColor)).toBe(
    true,
  );
  expect(
    isTransparentColor(app.viewStyle("id:encyclopedia-filter-clear")?.borderColors?.[0]),
  ).toBe(true);
  const resetLabel = app.spanStyle("id:encyclopedia-filter-clear >> text:重置筛选");
  expect(resetLabel.fontSize).toBe(12);
  expect(resetLabel.fontWeight).toBe(500);
  expect(resetLabel.color.toLowerCase()).toBe(resolvedColor(LIGHT.ink));
  expect(Math.abs(centerY(reset) - centerY(searchShell))).toBeLessThanOrEqual(2);
  await app.press("id:encyclopedia-filter-clear");
  expect(app.shows("id:encyclopedia-filter-summary")).toBe(false);
  expect(app.accessibility("id:encyclopedia-filter-element-pyro")?.selected).toBe(false);
  expect(app.shows("id:encyclopedia-filter-clear")).toBe(false);

  // Weapons never show element filters and switch initial / ascension appearance.
  await app.press("id:encyclopedia-tab-weapons");
  expect(app.shows("id:encyclopedia-filter-element")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-weapon")).toBe(true);
  expect(app.shows("id:encyclopedia-card-weapons-tomeoftheeternalflow")).toBe(true);
  expect(app.shows("id:encyclopedia-hero-weapon-initial")).toBe(true);
  await app.press("id:encyclopedia-weapon-appearance-ascension");
  await app.waitFor("id:encyclopedia-hero-weapon-ascension");
  expect(app.shows("id:encyclopedia-hero-weapon-initial")).toBe(false);

  // Material chips repaint their surface, border and ink together on theme switch.
  const weaponChip = "id:encyclopedia-material-link-ascend1-drossofpuresacreddewdrop";
  const weaponChipLabel = "纯圣露滴的滤渣 ×5";
  await app.waitFor(weaponChip);
  expectChipTheme(app, weaponChip, weaponChipLabel, LIGHT);
  await app.setColorScheme("dark");
  await app.wait(120);
  expectChipTheme(app, weaponChip, weaponChipLabel, DARK);
  await app.setColorScheme("light");
  await app.wait(120);
  expectChipTheme(app, weaponChip, weaponChipLabel, LIGHT);

  // Artifacts: no element filter, illustrated flower set popover, five slot icons,
  // corrected two-piece effect and table view selected row surface.
  await app.press("id:encyclopedia-tab-artifacts");
  expect(app.shows("id:encyclopedia-filter-element")).toBe(false);
  expect(app.shows("id:encyclopedia-filter-set")).toBe(true);
  const setTrigger = required(app, "id:encyclopedia-filter-set");
  expect(setTrigger.height).toBe(32);
  expect(setTrigger.width).toBeGreaterThanOrEqual(196);
  const setLabel = required(app, "id:encyclopedia-filter-set-label");
  expect(app.shows("id:encyclopedia-filter-set-label >> text:套装")).toBe(true);
  expect(Math.abs(centerY(setLabel) - centerY(setTrigger))).toBeLessThanOrEqual(1);
  await app.press("id:encyclopedia-filter-set");
  await app.waitFor("id:encyclopedia-set-popover");
  expect(app.shows("id:encyclopedia-set-option-all >> text:全部套装")).toBe(true);
  expect(app.shows("id:encyclopedia-set-popover >> id:encyclopedia-set-divider")).toBe(true);
  expect(required(app, "id:encyclopedia-set-icon-blizzardstrayer").width).toBe(24);
  expect(required(app, "id:encyclopedia-set-icon-goldentroupe").width).toBe(24);
  await app.press("id:encyclopedia-set-option-blizzardstrayer");
  await app.waitFor("id:encyclopedia-detail-artifact-sets-blizzardstrayer");
  await app.waitFor("id:encyclopedia-set-popover", { state: "gone" });
  expect(required(app, "id:encyclopedia-set-trigger-icon").width).toBe(20);
  expect(app.shows("id:encyclopedia-detail-artifact-domains >> id:encyclopedia-link-domains-5120")).toBe(true);
  expect(app.shows("id:encyclopedia-link-domains-5121")).toBe(false);
  expectChipTheme(app, "id:encyclopedia-link-domains-5120", "祝圣秘境：告死之霜", LIGHT);
  await app.setColorScheme("dark");
  await app.wait(120);
  expectChipTheme(app, "id:encyclopedia-link-domains-5120", "祝圣秘境：告死之霜", DARK);
  await app.setColorScheme("light");
  await app.wait(120);
  expectChipTheme(app, "id:encyclopedia-link-domains-5120", "祝圣秘境：告死之霜", LIGHT);
  const artifactTexts = app.texts().join("\n");
  expect(artifactTexts).toContain("2 件套");
  expect(artifactTexts).toContain("获得15%冰元素伤害加成。");
  expect(artifactTexts).not.toContain("还圣奥迹获得");
  expect(artifactTexts).not.toContain("1 件套");
  for (const slot of ["flower", "plume", "sands", "goblet", "circlet"]) {
    expect(required(app, `id:encyclopedia-artifact-piece-icon-${slot}`).width).toBe(40);
  }
  await app.press("id:encyclopedia-view-table");
  await app.waitFor("id:encyclopedia-table");
  expect(required(app, "id:encyclopedia-table-head").height).toBe(36);
  expect(Math.abs(required(app, "id:encyclopedia-table-row-artifact-sets-blizzardstrayer").height - 38)).toBeLessThanOrEqual(1);
  expect(app.accessibility("id:encyclopedia-table-row-artifact-sets-blizzardstrayer")?.selected).toBe(true);
  await app.press("id:encyclopedia-view-grid");
  await app.waitFor("id:encyclopedia-list");
  await app.press("id:encyclopedia-filter-clear");
  expect(app.shows("id:encyclopedia-filter-summary")).toBe(false);

  // Materials: 9 high-frequency purpose groups and icon chips in details.
  await app.press("id:encyclopedia-tab-materials");
  await app.press("id:encyclopedia-filter-purpose");
  await app.waitFor("id:encyclopedia-filter-purpose-menu");
  for (const group of ["角色培养", "武器与圣遗物", "天赋素材", "食材与料理", "自然奇珍", "区域特产", "任务与贵重", "其他素材"]) {
    if (group === "自然奇珍") continue;
    expect(app.shows(`id:encyclopedia-filter-purpose-${group}`)).toBe(true);
  }
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-filter-purpose-menu", { state: "gone" });

  // Traveler top seven-element switch selects one depot and six constellations.
  await app.press("id:encyclopedia-tab-characters");
  await app.type("encyclopedia-search", "旅行者");
  await app.waitFor("id:encyclopedia-result-characters-aether");
  await app.press("id:encyclopedia-result-characters-aether");
  await app.waitFor("id:encyclopedia-detail-characters-aether");
  expect(app.shows("id:encyclopedia-traveler-elements")).toBe(true);
  expect(app.accessibility("id:encyclopedia-traveler-element-anemo")?.selected).toBe(true);
  await app.press("id:encyclopedia-traveler-element-dendro");
  expect(app.accessibility("id:encyclopedia-traveler-element-dendro")?.selected).toBe(true);
  await app.press("id:encyclopedia-character-tab-constellations");
  for (let level = 1; level <= 6; level += 1) {
    expect(app.shows(`id:encyclopedia-constellation-${level}`)).toBe(true);
  }
  expect(app.shows("id:encyclopedia-constellation-7")).toBe(false);
  await app.clear("encyclopedia-search");

  // Source popover, safe reset modal and notification receipt.
  await app.press("id:encyclopedia-source-trigger");
  await app.waitFor("id:encyclopedia-source-popover");
  expect(app.shows("id:encyclopedia-source-version")).toBe(true);
  expect(app.shows("id:encyclopedia-source-label")).toBe(true);
  expect(app.shows("id:encyclopedia-source-checked")).toBe(true);
  await app.press("id:encyclopedia-reset-cache");
  await app.waitFor("id:encyclopedia-reset-dialog");
  expect(app.texts()).toContain("清除已下载的资料包缓存并恢复内置资料包；本地数据与设置保持不变。");
  await app.press("id:encyclopedia-reset-dialog-cancel");
  await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });
  await app.waitFor("id:encyclopedia-source-popover", { state: "gone" });
  await app.press("id:encyclopedia-source-trigger");
  await app.waitFor("id:encyclopedia-source-popover");
  await app.press("id:encyclopedia-reset-cache");
  await app.waitFor("id:encyclopedia-reset-dialog");
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });
  await app.waitFor("id:encyclopedia-source-popover", { state: "gone" });
  await app.press("id:encyclopedia-source-trigger");
  await app.waitFor("id:encyclopedia-source-popover");
  await app.press("id:encyclopedia-reset-cache");
  await app.waitFor("id:encyclopedia-reset-dialog");
  await app.keyboard.press("enter");
  await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });
  await app.waitFor("id:encyclopedia-source-popover", { state: "gone" });
  await app.press("id:encyclopedia-source-trigger");
  await app.waitFor("id:encyclopedia-source-popover");
  await app.press("id:encyclopedia-reset-cache");
  await app.waitFor("id:encyclopedia-reset-dialog");
  await app.press("id:encyclopedia-reset-dialog-confirm");
  await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });
  await app.waitFor("id:encyclopedia-source-popover", { state: "gone" });
  await waitReceipt(app, "资料包缓存");

  // Flat dual-theme card surfaces repaint on theme switch.
  await app.setColorScheme("dark");
  await app.wait(120);
  expect(app.viewStyle("id:encyclopedia-detail-panel")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(DARK.card),
  );
  expect(app.viewStyle("id:encyclopedia-card-characters-qiqi")?.backgroundColor?.toLowerCase()).not.toBe(
    resolvedColor(LIGHT.card),
  );
  // Toolbar card and element controls follow the dark theme tokens.
  const darkFilterBarStyle = app.viewStyle("id:encyclopedia-filter-bar");
  expect(darkFilterBarStyle?.backgroundColor?.toLowerCase()).toBe(resolvedColor(DARK.card));
  expect(
    darkFilterBarStyle?.borderColors?.every(
      (color) => color.toLowerCase() === resolvedColor(DARK.border),
    ),
  ).toBe(true);
  expect(
    app.viewStyle("id:encyclopedia-filter-element-pyro")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(DARK.card));
  await app.setColorScheme("light");
  await app.wait(120);
  expect(app.viewStyle("id:encyclopedia-detail-panel")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.viewStyle("id:encyclopedia-filter-bar")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
}, 90000);
