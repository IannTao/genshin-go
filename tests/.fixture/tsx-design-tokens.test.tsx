// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT, DARK, normalizeRarity, rarityIconColors, type Palette, type RarityLevel } from "../../ui/design/tokens";
import { focusRing, noticeTone } from "../../ui/design/components/internal";
import type { TestApp } from "./workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;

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

test("shared focus ring is a 2px outline with a 1px offset in both themes", () => {
  const ring = focusRing();
  expect(ring.outlineWidth).toBe(2);
  expect(ring.outlineOffset).toBe(1);
  expect(ring.outlineStyle).toBe("solid");
  expect([LIGHT.focusRing, DARK.focusRing]).toContain(ring.outlineColor);
});

test("shared notice banner maps bridge tones onto the four alert tones", () => {
  expect(noticeTone("accent")).toBe("accent");
  expect(noticeTone("warning")).toBe("warning");
  expect(noticeTone("danger")).toBe("danger");
  expect(noticeTone("neutral")).toBe("neutral");
  expect(noticeTone("unknown")).toBe("neutral");
});

test("light palette separates surface, paper, card and border planes without weakening text contrast", () => {
  expect(contrastRatio(LIGHT.card, LIGHT.paper)).toBeGreaterThanOrEqual(1.08);
  expect(contrastRatio(LIGHT.paper, LIGHT.surface)).toBeGreaterThanOrEqual(1.06);
  expect(contrastRatio(LIGHT.card, LIGHT.surface)).toBeGreaterThanOrEqual(1.15);
  expect(contrastRatio(LIGHT.border, LIGHT.card)).toBeGreaterThanOrEqual(1.4);
  expect(contrastRatio(LIGHT.border, LIGHT.paper)).toBeGreaterThanOrEqual(1.3);
  expect(contrastRatio(LIGHT.control, LIGHT.card)).toBeGreaterThanOrEqual(1.2);
  expect(contrastRatio(LIGHT.subtleBadgeBg, LIGHT.card)).toBeGreaterThanOrEqual(1.2);
  expect(contrastRatio(LIGHT.ink, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.bodyInk, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.mutedInk, LIGHT.surface)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.mutedInk, LIGHT.control)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(LIGHT.accent, LIGHT.progressTrack)).toBeGreaterThanOrEqual(3.0);
  expect(contrastRatio(LIGHT.switchOffTrack, LIGHT.paper)).toBeGreaterThanOrEqual(3.0);
  // Dark theme stays unchanged and keeps its established hairlines and planes.
  expect(contrastRatio(DARK.border, DARK.card)).toBeGreaterThanOrEqual(1.5);
  expect(contrastRatio(DARK.card, DARK.surface)).toBeGreaterThanOrEqual(1.03);
  expect(contrastRatio(DARK.mutedInk, DARK.control)).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio(DARK.subtleBadgeBg, DARK.card)).toBeGreaterThanOrEqual(1.2);
});

windowsTest("wish meter tiers and up/off-banner tags keep dual-theme WCAG text contrast", () => {
  for (const palette of [LIGHT, DARK]) {
    for (const fill of [
      palette.meterGoodFill,
      palette.meterMidFill,
      palette.meterHighFill,
    ]) {
      expect(contrastRatio(palette.ink, fill)).toBeGreaterThanOrEqual(4.5);
    }
    expect(contrastRatio(palette.ink, palette.progressTrack)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(palette.upBadgeInk, palette.upBadgeBg)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(palette.lossBadgeInk, palette.lossBadgeBg)).toBeGreaterThanOrEqual(4.5);
  }





});

test("icon rarity tokens cover 1-5 stars with dual-theme contrast and neutral fallback", () => {
  const rarities: readonly RarityLevel[] = [1, 2, 3, 4, 5];
  for (const palette of [LIGHT, DARK]) {
    const backgrounds = new Set<string>();
    for (const rarity of rarities) {
      const colors = rarityIconColors(palette, rarity);
      expect(contrastRatio(colors.foreground, colors.background)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(colors.border, colors.background)).toBeGreaterThanOrEqual(1.3);
      expect(colors.background.toLowerCase()).not.toBe(palette.card.toLowerCase());
      expect(backgrounds.has(colors.background)).toBe(false);
      backgrounds.add(colors.background);
    }
    const neutral = rarityIconColors(palette, null);
    expect(neutral.background).toBe(palette.control);
    expect(neutral.border).toBe(palette.border);
    expect(neutral.foreground).toBe(palette.mutedInk);
    expect(rarityIconColors(palette, 0).background).toBe(palette.control);
    expect(rarityIconColors(palette, 6).background).toBe(palette.control);
  }
  for (const rarity of rarities) {
    const light = rarityIconColors(LIGHT, rarity);
    const dark = rarityIconColors(DARK, rarity);
    expect(light.background).not.toBe(dark.background);
    expect(light.foreground).not.toBe(dark.foreground);
    expect(channelLuminance(light.background)).toBeGreaterThan(0.6);
    expect(channelLuminance(dark.background)).toBeLessThan(0.15);
  }
  expect(normalizeRarity(1)).toBe(1);
  expect(normalizeRarity(5)).toBe(5);
  expect(normalizeRarity(0)).toBeNull();
  expect(normalizeRarity(6)).toBeNull();
  expect(normalizeRarity(null)).toBeNull();
  expect(normalizeRarity(undefined)).toBeNull();
});

type BadgeExpectation = {
  background: string | null;
  border: string | null;
  foreground: string;
};

function badgeExpectations(palette: Palette): Record<string, BadgeExpectation> {
  return {
    neutral: { background: palette.subtleBadgeBg, border: null, foreground: palette.bodyInk },
    accent: { background: palette.navActiveBg, border: palette.border, foreground: palette.navActiveInk },
    positive: { background: palette.card, border: palette.border, foreground: palette.ink },
    pending: { background: null, border: palette.border, foreground: palette.mutedInk },
    negative: { background: palette.negativeBadgeBg, border: palette.border, foreground: palette.negativeBadgeInk },
    info: { background: palette.infoBadgeBg, border: palette.infoBorder, foreground: palette.infoBadgeInk },
    warning: { background: palette.warningBg, border: palette.warningBorder, foreground: palette.warningInk },
    highlight: { background: palette.highlightBadgeBg, border: palette.border, foreground: palette.highlightBadgeInk },
    danger: { background: palette.dangerBg, border: palette.dangerBorder, foreground: palette.dangerInk },
    limited: { background: palette.upBadgeBg, border: palette.upBadgeBorder, foreground: palette.upBadgeInk },
    offBanner: { background: palette.lossBadgeBg, border: palette.lossBadgeBorder, foreground: palette.lossBadgeInk },
  };
}

function isTransparentColor(color: string | null | undefined): boolean {
  if (!color) return true;
  const normalized = color.toLowerCase();
  return (
    normalized === "transparent" ||
    normalized === "00000000" ||
    normalized === "0"
  );
}

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

function expectProbePillStyles(
  app: TestApp,
  palette: Palette,
  scheme: "light" | "dark",
) {
  const expectations = badgeExpectations(palette);
  for (const [tone, expected] of Object.entries(expectations)) {
    const viewStyle = app.viewStyle(`id:badge-pill-${tone}`);
    const textStyle = app.spanStyle(`id:badge-pill-${tone} >> text:${tone}`);
    const layout = app.layout(`id:badge-pill-${tone}`);
    if (!layout) {
      throw new Error(`badge layout missing: ${tone}`);
    }
    expect(Math.abs(layout.height - 24)).toBeLessThanOrEqual(0.5);
    if (expected.background === null) {
      expect(isTransparentColor(viewStyle?.backgroundColor)).toBe(true);
    } else {
      expect(viewStyle?.backgroundColor?.toLowerCase()).toBe(
        resolvedColor(expected.background),
      );
      const lum = channelLuminance(expected.background);
      expect(lum).toBeGreaterThan(scheme === "light" ? 0.6 : 0);
      expect(lum).toBeLessThan(scheme === "light" ? 1 : 0.15);
    }
    if (expected.border !== null) {
      expect(viewStyle?.borderColors?.map((color) => color.toLowerCase())).toEqual([
        resolvedColor(expected.border),
        resolvedColor(expected.border),
        resolvedColor(expected.border),
        resolvedColor(expected.border),
      ]);
    }
    expect(textStyle?.color?.toLowerCase()).toBe(resolvedColor(expected.foreground));
    if (expected.background !== null) {
      expect(contrastRatio(expected.foreground, expected.background)).toBeGreaterThanOrEqual(4.5);
    }
  }
  const rarityFive = app.viewStyle("id:badge-rarity-5");
  const rarityFour = app.viewStyle("id:badge-rarity-4");
  const rarityThree = app.viewStyle("id:badge-rarity-3");
  expect(rarityFive?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityFiveBg));
  expect(rarityFive?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-5 >> text:5 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityFiveInk),
  );
  expect(rarityFour?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityFourBg));
  expect(rarityFour?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-4 >> text:4 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityFourInk),
  );
  expect(rarityThree?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.rarityOtherBg));
  expect(rarityThree?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
    resolvedColor(palette.border),
  ]);
  expect(app.spanStyle("id:badge-rarity-3 >> text:3 星")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.rarityOtherInk),
  );
  for (const rarity of [1, 2, 3, 4, 5] as const) {
    const expected = rarityIconColors(palette, rarity);
    const icon = app.viewStyle(`id:rarity-icon-${rarity}`);
    expect(icon?.backgroundColor?.toLowerCase()).toBe(resolvedColor(expected.background));
    expect(icon?.borderColors?.map((color) => color.toLowerCase())).toEqual([
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
    ]);
    const placeholder = app.viewStyle(`id:rarity-icon-${rarity}-placeholder`);
    expect(placeholder?.backgroundColor?.toLowerCase()).toBe(
      resolvedColor(expected.background),
    );
    expect(placeholder?.borderColors?.map((color) => color.toLowerCase())).toEqual([
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
      resolvedColor(expected.border),
    ]);
  }
  const alertWarning = app.viewStyle("id:badge-alert-warning");
  const alertNeutral = app.viewStyle("id:badge-alert-neutral");
  expect(alertWarning?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.warningBg));
  expect(alertWarning?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
    resolvedColor(palette.warningBorder),
  ]);
  expect(alertNeutral?.backgroundColor?.toLowerCase()).toBe(resolvedColor(palette.infoBadgeBg));
  expect(alertNeutral?.borderColors?.map((color) => color.toLowerCase())).toEqual([
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
    resolvedColor(palette.infoBorder),
  ]);
  expect(app.shows("id:loading-note >> text:正在读取…")).toBe(true);
  expect(app.spanStyle("id:loading-note >> text:正在读取…")?.color?.toLowerCase()).toBe(
    resolvedColor(palette.mutedInk),
  );
}

windowsTest("PillBadge tone tokens resolve softly in light start and follow runtime theme switches", async () => {
  const app = await open("./BadgeThemeProbe.tsx", {
    width: 760,
    height: 600,
    colorScheme: "light",
  });
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
  await app.setColorScheme("dark");
  await app.wait(60);
  expectProbePillStyles(app, DARK, "dark");
  await app.setColorScheme("light");
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
});

windowsTest("PillBadge tone tokens resolve correctly from a dark start and switch back to light", async () => {
  const app = await open("./BadgeThemeProbe.tsx", {
    width: 760,
    height: 600,
    colorScheme: "dark",
  });
  await app.wait(60);
  expectProbePillStyles(app, DARK, "dark");
  await app.setColorScheme("light");
  await app.wait(60);
  expectProbePillStyles(app, LIGHT, "light");
});
