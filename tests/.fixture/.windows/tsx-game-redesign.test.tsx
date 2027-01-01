// Real Windows window contracts for issue 301 Game Management redesign:
// 1440px workbench shell, single danger alert and primary action in the
// invalid-directory recovery flow, symmetric maintenance matrix, focus task
// progress/steps, cancel confirmation and notification-center receipts.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";
import { hasSnappedBorderWidth } from "../ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

function requiredLayout(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) throw new Error(`layout missing: ${selector}`);
  return layout;
}

function alertNodes(app: TestApp) {
  return accessibilityNodes(app.accessibility()).filter(
    (node) => node.role === "alert",
  );
}

function invalidAlerts(app: TestApp) {
  return [
    ...new Set(
      alertNodes(app)
        .map((node) => node.name)
        .filter((name) => name.includes("默认目录已失效")),
    ),
  ];
}

async function openNotificationCenter(app: TestApp) {
  await app.press("id:launcher-notifications-toggle");
  await app.waitFor("id:launcher-notification-center");
}

async function closeNotificationCenter(app: TestApp) {
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
}

async function saveCAndOpenGame(app: TestApp) {
  await app.press("选择：C:/原神");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("id:nav-game");
  await app.waitFor("id:game-maintenance");
}

test("invalid default directory keeps one danger alert, one primary button and separate manual validation", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await app.press("模拟移动安装");
  await app.press("重新打开启动器");
  await app.press("id:nav-game");
  await app.waitFor("id:game-directory-invalid-focus");

  const shell = requiredLayout(app, "id:launcher-page-shell");
  expect(shell.width).toBeLessThanOrEqual(1440.5);
  expect(shell.width).toBeGreaterThanOrEqual(1439.5);

  // Collapsed invalid state: only the banner below the overview and its single primary.
  expect(invalidAlerts(app).length).toBe(1);
  expect(invalidAlerts(app)[0]).toContain("默认目录已失效");
  expect(app.texts().filter((text) => text.includes("默认目录已失效")).length).toBe(1);
  expect(app.shows("id:game-directory-relocate >> text:重新定位目录")).toBe(true);
  expect(
    app.viewStyle("id:game-directory-relocate")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg}ff`);
  expect(app.shows("id:game-directory-confirm")).toBe(false);
  expect(app.shows("id:game-maintenance")).toBe(false);
  expect(app.shows("id:game-directory-toggle")).toBe(false);
  expect(app.shows("id:game-directory-status >> text:目录已失效")).toBe(true);
  expect(app.texts()).toContain("D:/原神");

  // Expanded recovery: the single warning sits above the panel; the confirm action is the only primary.
  await app.press("id:game-directory-relocate");
  await app.waitFor("id:game-directory-recovery");
  expect(app.shows("id:game-directory-invalid-focus")).toBe(false);
  expect(app.shows("id:game-directory-relocate")).toBe(false);
  expect(app.shows("id:game-directory-invalid-banner")).toBe(true);
  expect(invalidAlerts(app).length).toBe(1);
  expect(app.texts().filter((text) => text.includes("默认目录已失效")).length).toBe(1);
  expect(app.shows("id:game-directory-confirm >> text:确认使用选中目录")).toBe(true);
  expect(
    app.viewStyle("id:game-directory-confirm")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg}ff`);
  expect(
    app.viewStyle("id:game-directory-use")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.subtleBadgeBg}ff`);
  expect(app.texts()).toContain("客户端版本 6.1.0");
  expect(app.texts()).toContain("5.2.0");

  // Manual validation stays independent: one banner remains, inline field error appears.
  await app.type("game-directory", "Z:/not-a-game");
  await app.press("id:game-directory-use");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("无法选择目录：不是国服官服游戏目录")),
  );
  expect(app.shows("id:game-directory-invalid-banner")).toBe(true);
  expect(invalidAlerts(app).length).toBe(1);
  expect(
    app.viewStyle("id:game-directory-confirm")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg}ff`);

  // Collapsing returns to the single invalid banner and single relocate primary.
  await app.press("id:game-directory-toggle");
  await app.waitFor("id:game-directory-invalid-focus");
  expect(invalidAlerts(app).length).toBe(1);
  expect(app.shows("id:game-directory-recovery")).toBe(false);
  expect(app.shows("id:game-directory-confirm")).toBe(false);
  expect(app.shows("id:game-directory-toggle")).toBe(false);
  expect(app.shows("id:game-directory-relocate")).toBe(true);
  expect(
    app.viewStyle("id:game-directory-relocate")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg}ff`);
}, 60000);

test("overview, symmetric maintenance cards, done badge style and notification receipts", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await saveCAndOpenGame(app);

  const shell = requiredLayout(app, "id:launcher-page-shell");
  expect(shell.width).toBeLessThanOrEqual(1440.5);
  expect(shell.width).toBeGreaterThanOrEqual(1439.5);

  const update = requiredLayout(app, "id:game-update-task-card");
  const verify = requiredLayout(app, "id:game-verify-task-card");
  const preload = requiredLayout(app, "id:game-preload-task-card");
  expect(Math.abs(update.y - verify.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(verify.y - preload.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(update.width - verify.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(verify.width - preload.width)).toBeLessThanOrEqual(1);
  expect(verify.x).toBeGreaterThanOrEqual(update.x + update.width - 0.5);
  expect(preload.x).toBeGreaterThanOrEqual(verify.x + verify.width - 0.5);
  expect(update.x).toBeGreaterThanOrEqual(shell.x - 0.5);
  expect(preload.x + preload.width).toBeLessThanOrEqual(shell.x + shell.width + 0.5);

  // Overview metadata and secondary directory actions.
  expect(app.shows("id:game-directory-status >> text:已就绪")).toBe(true);
  expect(app.shows("id:game-directory-path")).toBe(true);
  expect(app.shows("id:game-directory-version-value")).toBe(true);
  expect(app.shows("id:game-directory-space-value")).toBe(true);
  expect(app.shows("id:game-directory-copy")).toBe(true);
  expect(app.shows("id:game-open-directory")).toBe(true);
  expect(app.shows("id:game-directory-toggle >> text:更换目录")).toBe(true);
  expect(app.texts()).toContain("C:/原神");
  expect(app.texts()).toContain("5.2.0");
  expect(app.texts()).toContain("128.0 GB");

  // Normal state keeps one page-wide primary action in the maintenance matrix.
  expect(
    app.viewStyle("id:game-update-primary-primary")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.primaryBg}ff`);
  expect(app.shows("id:game-verify-primary-primary")).toBe(false);
  expect(app.shows("id:game-preload-primary-primary")).toBe(false);

  // Valid directory with no history keeps the empty playtime card visible.
  expect(app.shows("id:playtime-section")).toBe(true);
  expect(app.shows("id:playtime-empty >> text:暂无游玩记录")).toBe(true);

  // Copy path and open folder receipts enter the topbar notification center.
  await app.press("id:game-directory-copy");
  await openNotificationCenter(app);
  await app.waitFor("id:game-receipt-copy");
  expect(app.texts()).toContain("复制路径");
  expect(app.texts()).toContain("已复制游戏目录路径。");
  await closeNotificationCenter(app);

  await app.press("id:game-open-directory");
  await openNotificationCenter(app);
  await app.waitFor("id:game-directory-receipt");
  await app.waitUntil(() => app.texts().includes("已打开游戏目录"));
  expect(app.texts()).toContain("游戏目录");
  await closeNotificationCenter(app);

  // A clean scan completes with neutral CARD fill + 1px BORDER and no shadow (no large green fill).
  await app.press("开始校验");
  await app.waitFor("校验通过，全部文件完整，无需修复");
  await app.waitFor("id:game-verify-badge >> text:已完成");
  const doneBadge = app.viewStyle("id:game-verify-badge");
  expect(doneBadge?.backgroundColor?.toLowerCase()).toBe(`${LIGHT.card}ff`);
  expect(hasSnappedBorderWidth(app, doneBadge)).toBe(true);
  expect(doneBadge?.borderColors?.map((color) => color.toLowerCase())).toContain(
    `${LIGHT.border}ff`,
  );
  expect(doneBadge?.boxShadow ?? []).toEqual([]);
}, 60000);

test("focus task strip tracks determinate progress, step dots, cancel dialog and task receipts", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await saveCAndOpenGame(app);
  await app.press("模拟慢速任务");

  // Verification scan: 8px determinate progress, readout, stage dots and cancel confirmation.
  await app.press("开始校验");
  await app.waitFor("id:game-focus-task");
  await app.waitFor("id:game-verify-cancel");
  await app.waitFor("id:game-focus-progress");
  expect(app.accessibility("id:game-focus-progress")?.role).toBe("progressbar");
  expect(requiredLayout(app, "id:game-focus-progress-track").height).toBe(8);
  expect(app.shows("id:game-focus-steps")).toBe(true);
  expect(app.accessibility("id:game-focus-steps-step-0")?.current).toBe("step");
  expect(app.shows("id:game-focus-readout")).toBe(true);
  expect(app.texts()).toContain("已校验 25%（1 / 4 个文件）");

  await app.press("id:game-verify-cancel");
  await app.waitFor("id:game-verify-cancel-dialog");
  expect(app.texts()).toContain("取消校验？");
  await app.keyboard.press("escape");
  await app.waitFor("id:game-verify-cancel-dialog", { state: "gone" });
  expect(app.shows("id:game-verify-cancel")).toBe(true);

  await app.press("id:game-verify-cancel");
  await app.waitFor("id:game-verify-cancel-dialog");
  await app.press("id:game-verify-cancel-dialog-confirm");
  await app.waitFor("校验已取消，未修改任何游戏文件");
  await openNotificationCenter(app);
  await app.waitFor("id:game-receipt-task-cancel");
  expect(app.texts()).toContain("校验已取消");
  await closeNotificationCenter(app);
  await app.press("模拟慢速任务");

  // Preload download: focus strip stage dot advances to the download stage and pause is shown.
  await app.press("检查预下载");
  await app.waitFor("可预下载 7.3.0，下载完成后不会立即安装");
  await app.press("开始预下载");
  await app.waitFor("id:game-focus-task");
  await app.waitFor("id:game-focus-progress");
  await app.wait(160);
  expect(app.texts()).toContain("预下载更新");
  expect(app.accessibility("id:game-focus-progress")?.role).toBe("progressbar");
  expect(requiredLayout(app, "id:game-focus-progress-track").height).toBe(8);
  expect(app.accessibility("id:game-focus-steps-step-1")?.current).toBe("step");
  await app.waitFor("id:game-focus-readout");
  await app.press("暂停预下载");
  await app.waitFor("id:game-focus-badge >> text:已暂停");
  expect(app.shows("id:game-preload-badge >> text:已暂停")).toBe(true);
}, 60000);

test("verification issue filters keep counted chips on one aligned ToolbarGroup row", async () => {
  const app = await open("../App.tsx", {
    width: 1440,
    height: 1000,
    colorScheme: "light",
  });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验三类问题");
  await app.press("开始校验");
  await app.waitFor("共检查 5 个文件：缺失 1，大小不符 1，内容不一致 1");

  const row = requiredLayout(app, "id:game-verify-issue-filters");
  const filterIds = [
    "game-verify-issue-filter-all",
    "game-verify-issue-filter-missing",
    "game-verify-issue-filter-size",
    "game-verify-issue-filter-hash",
  ];
  const labels = [
    "全部 (3)",
    "缺失 (1)",
    "大小不符 (1)",
    "内容不一致 (1)",
  ];
  const chips = filterIds.map((id, index) => {
    expect(app.shows(`id:${id} >> text:${labels[index]}`)).toBe(true);
    const box = requiredLayout(app, `id:${id}`);
    expect(box.height).toBe(28);
    expect(app.shows(`id:${id}-icon`)).toBe(false);
    return box;
  });
  expect(Math.abs(chips[0].x - row.x)).toBeLessThanOrEqual(0.5);
  for (let index = 1; index < chips.length; index++) {
    const previous = chips[index - 1];
    const current = chips[index];
    expect(Math.abs(current.y - previous.y)).toBeLessThanOrEqual(1);
    expect(
      Math.abs(current.x - (previous.x + previous.width) - 8),
    ).toBeLessThanOrEqual(1);
  }
  const allLabel = app.spanStyle(
    "id:game-verify-issue-filter-all >> text:全部 (3)",
  );
  expect(allLabel.fontSize).toBe(12);
  expect(allLabel.fontWeight).toBe(500);
  expect(allLabel.color.toLowerCase()).toBe(`${LIGHT.navActiveInk.toLowerCase()}ff`);
  expect(
    app.viewStyle("id:game-verify-issue-filter-all")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.navActiveBg.toLowerCase()}ff`);
  expect(
    app.viewStyle("id:game-verify-issue-filter-all")?.borderColors?.every(
      (color) => color.toLowerCase() === `${LIGHT.border.toLowerCase()}ff`,
    ),
  ).toBe(true);
  expect(app.shows("id:game-verify-issue-filter-counts")).toBe(false);

  await app.press("id:game-verify-issue-filter-size");
  expect(app.shows("id:game-verify-issues-table >> text:sized.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(false);
  expect(
    app.viewStyle("id:game-verify-issue-filter-size")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.navActiveBg.toLowerCase()}ff`);
  expect(
    app.spanStyle("id:game-verify-issue-filter-size >> text:大小不符 (1)").color.toLowerCase(),
  ).toBe(`${LIGHT.navActiveInk.toLowerCase()}ff`);
  expect(
    app.spanStyle("id:game-verify-issue-filter-all >> text:全部 (3)").color.toLowerCase(),
  ).toBe(`${LIGHT.bodyInk.toLowerCase()}ff`);
}, 60000);
