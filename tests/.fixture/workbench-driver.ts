// Intent-level driver for launcher workbench tests.
//
// Root and isolated fixture tests share these business-intent steps so tests
// assert observable user outcomes instead of duplicating fragile testID and
// pixel-coordinate choreography (ADR-0005 / docs/agents/testing-seams.md).
import { expect, open, type App, type OpenOptions } from "nsh/test";

export function resolvedColor(hex: string): string {
  return `${hex.toLowerCase()}ff`;
}

export type TestApp = App;
export type AccessibilityNode = NonNullable<ReturnType<App["accessibility"]>>;
export const ALERT_DIALOG_ROLE = "alert" + "dialog";

export function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

export function findAccessibilityNode(
  app: App,
  role: string,
  name: string,
): AccessibilityNode | undefined {
  return accessibilityNodes(app.accessibility()).find(
    (node) => node.role === role && node.name === name,
  );
}

export async function openAccountSpaces(app: App) {
  if (!app.shows("id:launcher-page-title >> text:账号管理")) {
    await app.press("id:nav-account");
  }
  await app.waitFor("id:launcher-page-title >> text:账号管理", { timeout: 12000 });
  await app.waitFor("id:account-loading", { state: "gone", timeout: 12000 });
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
      await app.waitFor("id:game-uid", { timeout: 8000 });
    }
    return;
  }
  if (!app.shows("id:account-spaces-panel")) {
    await app.waitFor("id:account-uid-switcher-toggle", { timeout: 12000 });
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel", { timeout: 12000 });
  }
}

export async function openReceipts(app: App) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
}

export async function closeReceipts(app: App) {
  if (app.shows("id:launcher-notification-center")) {
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

export async function waitReceipt(app: App, text: string, timeout = 8000) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().some((line) => line.includes(text)), { timeout });
  await closeReceipts(app);
}

export async function waitReceiptMatching(
  app: App,
  predicate: (line: string) => boolean,
  timeout = 8000,
) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().some(predicate), { timeout });
  await closeReceipts(app);
}

export async function openPluginInjection(app: App) {
  const checked = String(app.accessibility("id:plugins-injection-switch")?.checked);
  if (checked === "true") return;
  const offColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  await app.press("id:plugins-injection-switch");
  await app.waitFor("id:plugins-confirm-dialog");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offColor,
  );
}

export async function readReceiptLine(app: App, prefix: string, timeout = 8000): Promise<string> {
  await openReceipts(app);
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(prefix)),
    { timeout },
  );
  const line = app.texts().find((item) => item.includes(prefix)) ?? "";
  await closeReceipts(app);
  return line;
}

export async function clearReceipts(app: App) {
  await openReceipts(app);
  if (app.shows("id:notification-center-clear")) {
    await app.press("id:notification-center-clear");
  }
  await closeReceipts(app);
}

export async function expectReceiptContains(app: App, text: string, timeout = 8000) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().join("\n").includes(text), { timeout });
  expect(app.texts().join("\n")).toContain(text);
  await closeReceipts(app);
}

export async function openWishImport(app: App) {
  if (!app.shows("id:wish-import-panel")) {
    if (app.shows("id:wish-import-open")) {
      await app.press("id:wish-import-open");
    } else {
      await app.press("id:wish-import-empty-open");
    }
    await app.waitFor("id:wish-import-panel");
  }
}

export function countsText(app: App): string[] {
  const texts = app.texts();
  const start = texts.indexOf("新增");
  return start < 0 ? [] : texts.slice(start, start + 6);
}

export async function startUigfImport(app: App, path: string) {
  await openWishImport(app);
  await app.clear("uigf-file");
  await app.type("uigf-file", path);
  await app.press("id:wish-import-start");
}

export async function confirmUigfImport(app: App) {
  expect(app.shows("id:wish-import-dialog")).toBe(true);
  await app.press("id:wish-import-dialog-confirm");
  await app.waitFor("id:wish-import-dialog", { state: "gone" });
}

export async function createUidSpace(app: App, uid: string) {
  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

export async function switchUidSpace(app: App, uid: string) {
  await openAccountSpaces(app);
  await app.press(`id:account-switch-uid-${uid}`);
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

export async function deleteUidHistoryOnAccount(app: App, uid: string) {
  await openAccountSpaces(app);
  await app.press(`id:account-clear-history-uid-${uid}`);
  await app.press("profile-history-delete-confirm");
  await waitReceipt(app, `已清除 UID ${uid} 的本机历史记录`);
}

export function achievementChecked(app: App, id: number): boolean {
  return app.accessibility(`id:achievement-row-toggle-${id}`)?.checked === "true";
}

export async function openAchievementImportDialog(app: App) {
  if (app.shows("id:achievement-import-file-dialog")) return;
  if (app.shows("id:achievement-uiaf-import")) {
    await app.press("id:achievement-uiaf-import");
  } else {
    await app.press("id:achievements-no-records-cta");
  }
  await app.waitFor("id:achievement-import-file-dialog");
}

export async function startAchievementImport(app: App, path: string) {
  await openAchievementImportDialog(app);
  await app.clear("uiaf-file");
  await app.type("uiaf-file", path);
  await app.press("id:achievement-uiaf-read");
  await app.waitFor("id:uiaf-import-dialog");
}

export async function selectAchievementCollection(app: App, id: number, name: string) {
  if (!app.shows("id:achievement-collection-search")) {
    await app.press("id:achievement-collection-switch-toggle");
  }
  await app.clear("achievement-collection-search");
  await app.type("achievement-collection-search", name);
  await app.waitFor(`id:achievement-collection-${id}`);
  await app.press(`id:achievement-collection-${id}`);
  await app.clear("achievement-collection-search");
}

export async function importAchievementFixture(
  app: App,
  uid: string,
  path = "tests/data/uiaf-v1.1.json",
) {
  await startAchievementImport(app, path);
  if (app.shows(`id:achievement-import-target-${uid}`)) {
    await app.press(`id:achievement-import-target-${uid}`);
  }
  await app.press("id:uiaf-import-confirm");
  await app.waitFor("id:uiaf-import-dialog", { state: "gone" });
}

/** Semantic button press by accessible name when the control exposes one. */
export async function pressAccessible(
  app: App,
  role: string,
  name: string,
  timeout = 8000,
) {
  await app.waitUntil(() => findAccessibilityNode(app, role, name) !== undefined, { timeout });
  await app.press(`label:${name}`);
}

/** Intent-level launcher workbench driver shared by root and fixture tests. */
export class WorkbenchDriver {
  private constructor(readonly app: App) {}

  static async open(
    entry = ".",
    options: OpenOptions = { width: 1040, height: 900 },
  ): Promise<WorkbenchDriver> {
    return new WorkbenchDriver(await open(entry, options));
  }

  async openAccountSpaces() {
    await openAccountSpaces(this.app);
  }

  async createUidSpace(uid: string) {
    await createUidSpace(this.app, uid);
  }

  async switchUidSpace(uid: string) {
    await switchUidSpace(this.app, uid);
  }

  async deleteUidHistory(uid: string) {
    await deleteUidHistoryOnAccount(this.app, uid);
  }

  async waitReceipt(text: string, timeout = 8000) {
    await waitReceipt(this.app, text, timeout);
  }

  async readReceiptLine(prefix: string, timeout = 8000) {
    return readReceiptLine(this.app, prefix, timeout);
  }

  async openWishImport() {
    await openWishImport(this.app);
  }

  async startUigfImport(path: string) {
    await startUigfImport(this.app, path);
  }

  async confirmUigfImport() {
    await confirmUigfImport(this.app);
  }

  async openAchievementImportDialog() {
    await openAchievementImportDialog(this.app);
  }

  async startAchievementImport(path: string) {
    await startAchievementImport(this.app, path);
  }

  async selectAchievementCollection(id: number, name: string) {
    await selectAchievementCollection(this.app, id, name);
  }

  async importAchievementFixture(uid: string, path = "tests/data/uiaf-v1.1.json") {
    await importAchievementFixture(this.app, uid, path);
  }

  async pressAccessible(role: string, name: string) {
    await pressAccessible(this.app, role, name);
  }

  /** Reopens the launcher through the visible workbench control. */
  async reopenLauncher() {
    await this.app.press("重新打开启动器");
    await this.app.waitFor("id:launcher-page-title", { timeout: 12000 });
  }
}
