// Headless TSX contract for the wave-1 shared primitives (StepIndicator,
// Button/IconButton, ToggleSwitch/Checkbox/SegmentedControl, PillBadge/
// StatusChip, ProgressBar and dialog chrome).
import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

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

function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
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

function requiredLayout(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`probe layout missing: ${selector}`);
  }
  return layout;
}

test("wave-1 shared primitives keep their visual and accessibility contracts", async () => {
  const app = await open("./PrimitivesWave1Probe.tsx", {
    width: 1200,
    height: 1600,
    colorScheme: "light",
  });
  await app.wait(80);

  // StepIndicator exposes a list with the active step marked current="step".
  expect(app.accessibility("id:step-stops")?.role).toBe("list");
  const stepGroup = app.accessibility("id:step-stops-step-1");
  expect(stepGroup?.role).toBe("group");
  expect(stepGroup?.name).toBe("2 / 3 手机确认授权");
  expect(stepGroup?.current).toBe("step");
  expect(app.accessibility("id:step-stops-step-0")?.current ?? null).toBe(null);
  expect(app.shows("id:step-stops-step-0 >> text:生成二维码")).toBe(true);
  expect(app.shows("id:step-numbered-step-0 >> text:1")).toBe(true);
  expect(app.shows("id:step-numbered >> text:生成二维码")).toBe(false);

  // Button six semantic variants, flat colors and loading state.
  expect(app.viewStyle("id:btn-primary")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );
  expect(app.viewStyle("id:btn-secondary")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleBadgeBg),
  );
  expect(app.viewStyle("id:btn-secondary")?.borderColors?.[0]?.toLowerCase()).toBe(
    resolvedColor(LIGHT.subtleCellBorder),
  );
  expect(contrastRatio(LIGHT.subtleBadgeBg, LIGHT.card)).toBeGreaterThanOrEqual(1.2);
  expect(contrastRatio(DARK.subtleBadgeBg, DARK.card)).toBeGreaterThanOrEqual(1.2);
  expect(app.viewStyle("id:btn-outline")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(isTransparentColor(app.viewStyle("id:btn-ghost")?.backgroundColor)).toBe(true);
  expect(app.viewStyle("id:btn-danger")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dangerSolidBg),
  );
  expect(isTransparentColor(app.viewStyle("id:btn-danger-quiet")?.backgroundColor)).toBe(true);
  const loadingWidth = requiredLayout(app, "id:btn-loading").width;
  await app.press("id:btn-loading");
  await app.wait(80);
  expect(app.shows("id:btn-loading-spinner")).toBe(true);
  expect(String(app.accessibility("id:btn-loading")?.busy).toLowerCase()).toBe("true");
  expect(requiredLayout(app, "id:btn-loading").width).toBeGreaterThanOrEqual(
    loadingWidth - 0.5,
  );

  // IconButton outline and 32x32 compact close modes.
  const compactIcon = requiredLayout(app, "id:icon-compact");
  expect(compactIcon.width).toBe(32);
  expect(compactIcon.height).toBe(32);
  expect(app.viewStyle("id:icon-outline")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );

  // ToggleSwitch calibrated 40x22 and 34x18 compact tracks.
  const regularSwitch = requiredLayout(app, "id:switch-regular");
  expect(regularSwitch.width).toBe(40);
  expect(regularSwitch.height).toBe(22);
  const compactSwitch = requiredLayout(app, "id:switch-compact");
  expect(compactSwitch.width).toBe(34);
  expect(compactSwitch.height).toBe(18);

  // Shared Checkbox: 16x16 box, mixed/error/disabled states and click toggle.
  const box = requiredLayout(app, "id:checkbox-checked-box");
  expect(box.width).toBe(16);
  expect(box.height).toBe(16);
  expect(app.accessibility("id:checkbox-checked")?.role).toBe("checkbox");
  expect(app.accessibility("id:checkbox-checked")?.name).toBe("已完成");
  expect(String(app.accessibility("id:checkbox-checked")?.checked).toLowerCase()).toBe("true");
  await app.press("id:checkbox-checked");
  expect(app.shows("id:checkbox-value >> text:false")).toBe(true);
  expect(String(app.accessibility("id:checkbox-checked")?.checked).toLowerCase()).toBe("false");
  expect(String(app.accessibility("id:checkbox-mixed")?.checked).toLowerCase()).toBe("mixed");
  expect(app.viewStyle("id:checkbox-error-box")?.borderColors?.[0]?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dangerInk),
  );
  expect(app.accessibility("id:checkbox-disabled")?.disabled).toBe(true);

  // SegmentedControl raises a thumb and switches selection with roving states.
  const thumb = requiredLayout(app, "id:segment-thumb");
  expect(thumb.width).toBeGreaterThan(40);
  expect(app.accessibility("id:segment")?.role).toBe("radiogroup");
  expect(String(app.accessibility("id:segment-a")?.checked).toLowerCase()).toBe("true");
  const selectedColor = app.spanStyle("id:segment-a >> text:跟随系统")?.color;
  const idleColor = app.spanStyle("id:segment-b >> text:浅色")?.color;
  expect(selectedColor).toBeTruthy();
  expect(selectedColor).not.toBe(idleColor);
  await app.press("id:segment-b");
  expect(app.shows("id:segment-value >> text:b")).toBe(true);
  await app.wait(220);
  const nextSelectedColor = app.spanStyle("id:segment-b >> text:浅色")?.color;
  const nextIdleColor = app.spanStyle("id:segment-a >> text:跟随系统")?.color;
  expect(nextSelectedColor).toBe(selectedColor);
  expect(nextIdleColor).toBe(idleColor);
  expect(nextSelectedColor).not.toBe(nextIdleColor);

  // PillBadge / StatusChip: 24px height, restrained positive surface, dashed
  // pending border and semantic warning/danger surfaces.
  for (const id of [
    "badge-positive",
    "badge-pending",
    "chip-done",
    "chip-pending",
    "chip-warning",
    "chip-danger",
  ]) {
    expect(Math.abs(requiredLayout(app, `id:${id}`).height - 24)).toBeLessThanOrEqual(0.5);
  }
  expect(app.viewStyle("id:badge-positive")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.viewStyle("id:chip-done")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(isTransparentColor(app.viewStyle("id:badge-pending")?.backgroundColor)).toBe(true);
  expect(isTransparentColor(app.viewStyle("id:chip-pending")?.backgroundColor)).toBe(true);
  expect(app.viewStyle("id:chip-warning")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.warningBg),
  );
  expect(app.viewStyle("id:chip-danger")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dangerBg),
  );

  // ProgressBar: top label with tabular readout, thin 4px track, segments and
  // custom count labels.
  expect(app.shows("id:progress-regular >> text:游戏资源校验")).toBe(true);
  expect(app.shows("id:progress-regular >> text:68%")).toBe(true);
  expect(requiredLayout(app, "id:progress-regular-track").height).toBe(8);
  expect(requiredLayout(app, "id:progress-thin-track").height).toBe(4);
  expect(app.shows("id:progress-custom >> text:76 / 90 抽")).toBe(true);
  expect(app.shows("id:progress-bare >> text:50%")).toBe(false);
  expect(app.accessibility("id:progress-bare")?.role).toBe("progressbar");
  expect(app.shows("id:progress-segments-segment-0")).toBe(true);
  expect(app.shows("id:progress-segments-segment-11")).toBe(true);
  expect(
    app.viewStyle("id:progress-segments-segment-0")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.accent));
  expect(
    app.viewStyle("id:progress-segments-segment-7")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.accent));
  expect(
    app.viewStyle("id:progress-segments-segment-8")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.progressTrack));

  // ContentDialog close is a 32x32 ghost icon button; ConfirmDialog destructive
  // adds the restrained danger emblem and a footer hairline with outline cancel.
  await app.press("id:open-content");
  await app.waitFor("id:content-dialog");
  const closeButton = requiredLayout(app, "id:content-close");
  expect(closeButton.width).toBe(32);
  expect(closeButton.height).toBe(32);
  await app.press("id:content-close");
  expect(app.shows("id:content-dialog")).toBe(false);

  await app.press("id:open-confirm");
  await app.waitFor("id:confirm-wave");
  expect(app.shows("id:confirm-wave-danger-icon")).toBe(true);
  const hairline = requiredLayout(app, "id:confirm-wave-footer-hairline");
  expect(hairline.height).toBe(1);
  expect(app.viewStyle("id:confirm-wave-cancel")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(app.viewStyle("id:confirm-wave-confirm")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.dangerSolidBg),
  );
  await app.press("id:confirm-wave-cancel");
  expect(app.shows("id:confirm-wave")).toBe(false);
});
