// Shared condition-driven waits for the isolated TSX/TSX fixture tests.
// Every helper waits for an observable state instead of sleeping a fixed time.
import { expect, open, type App, type OpenOptions } from "nsh/test";

export const DEFAULT_WAIT_TIMEOUT = 8000;

/**
 * A border's width in app points after NSH snaps it to whole device pixels.
 * At 125% Windows scaling a 1px border is 0.8 points, at 100% it is 1 point.
 */
export function snappedBorderWidth(app: App, width = 1): number {
  const scale = app.window("main").state()?.scaleFactor ?? 1;
  if (width <= 0) return width;
  return Math.max(1, Math.floor(width * scale + 1e-3)) / scale;
}

/** Whether every side of `style` is `width` points snapped to device pixels. */
export function hasSnappedBorderWidth(
  app: App,
  style: { borderWidths?: readonly number[] | null } | null | undefined,
  width = 1,
): boolean {
  const expected = snappedBorderWidth(app, width);
  return style?.borderWidths?.every((actual) => Math.abs(actual - expected) < 1e-4) ?? false;
}

/**
 * Shared wide-desktop PageHeader geometry for pages with a multi-button action
 * area: the actions stay on one title row even when their computed width lands
 * exactly on the container edge (the NSH 0.12 wrap bug), the row height stays
 * single-line, and the controls sit left-to-right without overlapping.
 */
export function expectPageHeaderActionRow(
  app: App,
  actionTestIDs: readonly string[],
): void {
  if (actionTestIDs.length === 0) {
    throw new Error("expectPageHeaderActionRow needs at least one action");
  }
  const header = app.layout("id:launcher-page-title");
  const actions = app.layout("id:launcher-page-actions");
  if (!header || !actions) {
    throw new Error("missing PageHeader title or action row layout");
  }
  const controls = actionTestIDs.map((id) => {
    const box = app.layout(`id:${id}`);
    if (!box) {
      throw new Error(`missing PageHeader action layout: id:${id}`);
    }
    return box;
  });
  // The 0.12 title line is ~38.4pt; a wrapped 36px button row doubles to ~84pt.
  expect(header.height).toBeLessThanOrEqual(44);
  expect(actions.height).toBeLessThanOrEqual(44);
  expect(actions.x).toBeGreaterThanOrEqual(header.x - 0.5);
  expect(actions.y).toBeGreaterThanOrEqual(header.y - 0.5);
  expect(actions.x + actions.width).toBeLessThanOrEqual(header.x + header.width + 0.5);
  expect(actions.y + actions.height).toBeLessThanOrEqual(header.y + header.height + 0.5);
  const centerY = (box: { y: number; height: number }) => box.y + box.height / 2;
  const first = controls[0];
  for (const box of controls) {
    expect(Math.abs(centerY(box) - centerY(first))).toBeLessThanOrEqual(1);
    expect(box.x).toBeGreaterThanOrEqual(actions.x - 0.5);
    expect(box.x + box.width).toBeLessThanOrEqual(actions.x + actions.width + 0.5);
    expect(box.y).toBeGreaterThanOrEqual(actions.y - 0.5);
    expect(box.y + box.height).toBeLessThanOrEqual(actions.y + actions.height + 0.5);
  }
  for (let index = 1; index < controls.length; index += 1) {
    const previous = controls[index - 1];
    const current = controls[index];
    expect(current.x).toBeGreaterThanOrEqual(previous.x + previous.width - 0.5);
  }
}

export async function openProfileApp(options?: OpenOptions | null): Promise<App> {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await open("./ProfileApp.tsx", options);
    } catch (error) {
      const code = (error as { code?: string } | null)?.code;
      const message = String((error as { message?: string } | null)?.message ?? "");
      if (attempt === 0 && code === "ETIMEDOUT" && message.includes("rendered nothing")) {
        continue;
      }
      throw error;
    }
  }
}

export async function waitForText(
  app: App,
  text: string,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(text)),
    { timeout },
  );
}

export async function waitForExactText(
  app: App,
  text: string,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  await app.waitUntil(() => app.texts().includes(text), { timeout });
}

export async function waitForGone(
  app: App,
  selector: string,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  await app.waitFor(selector, { state: "gone", timeout });
}

export async function waitForBackground(
  app: App,
  selector: string,
  color: string,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  const expected = color.toLowerCase();
  await app.waitUntil(
    () => app.viewStyle(selector)?.backgroundColor?.toLowerCase() === expected,
    { timeout },
  );
}

export async function waitForChecked(
  app: App,
  selector: string,
  checked: boolean,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  const expected = String(checked);
  await app.waitUntil(
    () => String(app.accessibility(selector)?.checked ?? "").toLowerCase() === expected,
    { timeout },
  );
}

export async function pressWhenReady(
  app: App,
  selector: string,
  timeout = DEFAULT_WAIT_TIMEOUT,
): Promise<void> {
  await app.waitFor(selector, { timeout });
  await app.press(selector);
}

export async function openNotificationCenter(app: App): Promise<void> {
  if (!app.shows("id:launcher-notification-center")) {
    await pressWhenReady(app, "id:launcher-notifications-toggle");
  }
  await app.waitFor("id:launcher-notification-center");
}

export async function closeNotificationCenter(app: App): Promise<void> {
  if (app.shows("id:launcher-notification-center")) {
    await app.keyboard.press("escape");
    await waitForGone(app, "id:launcher-notification-center");
  }
}

export async function dismissLaunchToast(app: App): Promise<void> {
  await pressWhenReady(app, "id:home-launch-toast-dismiss");
  await waitForGone(app, "id:home-launch-toast");
}

export async function confirmDirectory(app: App, path = "D:/原神"): Promise<void> {
  await pressWhenReady(app, `选择：${path}`);
  await app.waitUntil(() => app.enabled("确认保存目录"), {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
  await app.press("确认保存目录");
  await app.waitFor("id:launcher-ordinary-launch", { timeout: DEFAULT_WAIT_TIMEOUT });
}

export async function openHomePage(app: App): Promise<void> {
  await app.press("id:nav-home");
  await app.waitFor("id:launcher-home", { timeout: DEFAULT_WAIT_TIMEOUT });
}

export async function openAccountPage(app: App): Promise<void> {
  await app.press("id:nav-account");
  await app.waitFor("id:launcher-page-title >> text:账号管理", {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
  await waitForGone(app, "id:account-loading");
}

export async function openPluginsPage(app: App): Promise<void> {
  await app.press("id:nav-plugins");
  await app.waitFor("id:launcher-page-title >> text:插件管理", {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
  await app.waitFor("id:plugins-injection-switch", {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
}

export async function openInventoryPage(app: App): Promise<void> {
  await app.press("id:nav-inventory");
  await app.waitFor("id:launcher-page-title >> text:背包仓库", {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
}

export async function openProfilePage(app: App): Promise<void> {
  await app.press("id:nav-profile");
  await app.waitFor("id:launcher-page-title >> text:已拥有角色", {
    timeout: DEFAULT_WAIT_TIMEOUT,
  });
}
