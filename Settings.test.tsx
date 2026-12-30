// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT, DARK } from "./ui/design/tokens";
import { resolvedColor, accessibilityNodes, waitReceipt, waitReceiptMatching } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("syncs light/dark theme and sidebar state between the topbar and Settings Appearance", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light" });
  expect(app.shows("id:launcher-topbar >> id:launcher-sidebar-toggle")).toBe(true);
  expect(app.shows("id:launcher-topbar >> text:Genshin-Go")).toBe(true);
  expect(app.shows("id:launcher-page-title >> text:首页")).toBe(true);
  expect(app.shows("id:launcher-topbar >> label:收起侧栏")).toBe(true);
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  const lightTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;

  await app.setColorScheme("dark");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  await app.setColorScheme("light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-theme-toggle");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  const darkTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;
  expect(darkTitleColor).not.toBe(lightTitleColor);

  await app.press("id:launcher-sidebar >> text:系统设置");
  expect(app.shows("id:launcher-page-title >> text:系统设置")).toBe(true);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(500);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(400);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);

  await app.press("id:theme-option-light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);
  expect(app.spanStyle("id:theme-option-light >> text:浅色").fontWeight).toBe(500);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(400);
  expect(app.spanStyle("id:launcher-page-title >> text:系统设置").color).toBe(lightTitleColor);

  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(400);

  await app.press("id:sidebar-option-expanded");
  expect(app.shows("id:launcher-topbar >> label:收起侧栏")).toBe(true);
  expect(app.spanStyle("id:sidebar-option-expanded >> text:展开").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(400);
});

windowsTest("keeps the topbar content row clear of platform inset overrides across viewports", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light" });
  const viewports = [
    [760, 600],
    [1040, 720],
    [1920, 1280],
  ] as const;
  for (const [width, height] of viewports) {
    await app.setViewport(width, height);
    await app.wait(120);
    const root = app.layout("id:launcher-root");
    const topbar = app.layout("id:launcher-topbar");
    const content = app.layout("id:launcher-topbar-content");
    const sidebar = app.layout("id:launcher-sidebar-toggle");
    const theme = app.layout("id:launcher-theme-toggle");
    if (!root || !topbar || !content || !sidebar || !theme) {
      throw new Error(`topbar layout missing at ${width}x${height}`);
    }
    expect(topbar.width).toBe(root.width);
    expect(topbar.height).toBe(48);
    expect(content.height).toBe(48);
    // The content row starts at the window's left edge on Windows, and its
    // right edge either reaches the window (headless / no caption buttons)
    // or stops exactly at NSH's 3 * 46pt caption button reserve. Anything in
    // between means app padding overrode the platform title-bar inset.
    expect(Math.abs(content.x)).toBeLessThanOrEqual(0.5);
    const contentRightGap = root.width - (content.x + content.width);
    expect(contentRightGap <= 0.5 || contentRightGap >= 3 * 46 - 0.5).toBe(true);
    // The 12px design edge spacing lives inside the content row.
    expect(content.x + content.width - (theme.x + theme.width)).toBeGreaterThanOrEqual(
      12 - 0.5,
    );
    expect(sidebar.x).toBeGreaterThanOrEqual(12 - 0.5);
    expect(theme.y).toBeGreaterThanOrEqual(0);
    expect(theme.y + theme.height).toBeLessThanOrEqual(48);
  }
});

windowsTest("rebuilds Settings with four grouped tabs, two-column cards and no fake read-only fields", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.texts()).not.toContain("备份与恢复");
  expect(app.shows("id:settings-tab-backup")).toBe(false);
  expect(app.shows("id:settings-tab-library")).toBe(false);
  expect(app.shows("id:settings-tab-general")).toBe(true);
  expect(app.shows("id:settings-tab-storage")).toBe(true);
  expect(app.shows("id:settings-tab-update")).toBe(true);
  expect(app.shows("id:settings-tab-about")).toBe(true);
  expect(app.texts()).toContain("通用与启动");
  expect(app.texts()).toContain("存储与资料");
  expect(app.texts()).toContain("应用更新");
  expect(app.texts()).toContain("关于与致谢");
  expect(app.shows("id:settings-general")).toBe(true);
  expect(app.texts()).not.toContain("简体中文");
  expect(app.texts()).not.toContain("显示首页");
  expect(app.texts()).not.toContain("管理员权限");
  expect(app.texts()).not.toContain("高级选项");
  expect(app.shows("id:settings-advanced-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-section")).toBe(false);
  expect(app.texts()).toContain("外观与窗口");
  expect(app.texts()).toContain("启动与权限");
  expect(app.shows("id:startup-close-quit")).toBe(true);
  expect(app.shows("id:startup-close-tray")).toBe(true);
  expect(app.shows("id:startup-launch-at-login")).toBe(true);
  expect(app.shows("id:startup-login-status")).toBe(true);
  const refresh = app.layout("id:startup-login-refresh");
  expect(refresh?.width).toBe(30);
  expect(refresh?.height).toBe(30);
  expect(app.shows("id:startup-launch-as-admin")).toBe(true);
  expect(app.shows("id:startup-admin-label >> text:管理员启动")).toBe(true);
  expect(app.shows("id:startup-admin-restart")).toBe(false);
  expect(app.shows("id:settings-window-size")).toBe(true);
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("本地数据大小");
  expect(app.shows("id:settings-export-diagnostics")).toBe(false);

  const generalIndicator = app.viewStyle("id:settings-tab-indicator-general")?.backgroundColor;
  const storageIndicator = app.viewStyle("id:settings-tab-indicator-storage")?.backgroundColor;
  expect(generalIndicator).toBeTruthy();
  expect(generalIndicator).not.toBe(storageIndicator);

  await app.press("id:settings-tab-update");
  expect(app.shows("id:update-version")).toBe(true);
  expect(app.texts().some(t => t.startsWith("当前版本 "))).toBe(true);
  expect(app.shows("id:update-channel-stable")).toBe(true);
  expect(app.shows("id:update-channel-beta")).toBe(true);
  expect(app.shows("id:update-auto-check")).toBe(true);
  expect(app.shows("id:update-check")).toBe(true);
  expect(app.shows("id:update-status")).toBe(true);
  expect(app.shows("id:update-message")).toBe(false);
  expect(app.shows("id:settings-reset-update-state")).toBe(true);
  expect(app.shows("id:encyclopedia-auto-check")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("资料包会自动检查更新");

  await app.press("id:settings-tab-storage");
  expect(app.viewStyle("id:settings-tab-indicator-storage")?.backgroundColor).toBeTruthy();
  expect(app.shows("id:settings-storage")).toBe(true);
  expect(app.texts()).toContain("游戏资料包");
  expect(app.texts()).toContain("图片缓存");
  expect(app.texts()).toContain("存储位置");
  expect(app.texts()).toContain("本地诊断");
  expect(app.shows("id:encyclopedia-auto-check")).toBe(true);
  expect(app.shows("id:encyclopedia-reset")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("重置会删除已下载的资料包");
  expect(app.texts()).toContain("当前资料版本");
  expect(app.texts().some(t => t.startsWith("已用 "))).toBe(true);
  expect(app.texts()).toContain("缓存空间上限");
  expect(app.texts()).toContain("已用 0.0 MB / 256 MB");
  expect(app.shows("id:settings-database-size")).toBe(true);
  expect(app.shows("id:settings-data-directory")).toBe(true);
  expect(app.shows("id:settings-log-directory")).toBe(true);
  expect(app.shows("id:settings-copy-data-directory")).toBe(true);
  expect(app.shows("id:settings-copy-log-directory")).toBe(true);
  expect(app.count("id:settings-open-log-directory")).toBe(1);
  expect(app.shows("id:settings-open-data-directory")).toBe(true);
  expect(app.shows("id:settings-export-diagnostics")).toBe(true);
  expect(app.shows("id:log-level")).toBe(true);
  expect(app.enabled("id:image-cache-clear")).toBe(false);
  await app.press("id:image-cache-limit-512");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");
  const selectedLimit = app.spanStyle("id:image-cache-limit-512 >> text:512 MB");
  const unselectedLimit = app.spanStyle("id:image-cache-limit-128 >> text:128 MB");
  expect(selectedLimit?.color).toBeTruthy();
  expect(selectedLimit?.color).not.toBe(unselectedLimit?.color);
  // With an empty cache the clear action is disabled, so no receipt is shown.
  expect(app.texts()).not.toContain("已清理图片缓存");
  expect(app.texts()).toContain("已用 0.0 MB / 512 MB");

  await app.press("id:settings-tab-about");
  expect(app.texts()).toContain("Genshin-Go");
  for (const name of ["theBowja/genshin-db", "SnapHutaoRemasteringProject/Snap.Metadata", "frzyc/genshin-optimizer", "DimbreathBot/AnimeGameData", "auto-artifactarium"]) {
    expect(app.texts()).toContain(name);
  }
  expect(app.spanStyle("id:about-license-genshin-db >> text:theBowja/genshin-db").fontWeight).toBe(600);
  expect(app.texts().filter(t => t === "MIT License")).toHaveLength(4);
  expect(app.texts().filter(t => t === "数据致谢")).toHaveLength(1);
  expect(app.shows("id:about-license-anime-game-data")).toBe(true);
  expect(app.shows("id:about-license-anime-game-data-badge")).toBe(true);
  expect(app.shows("id:about-env-language >> text:简体中文")).toBe(true);
  expect(app.shows("id:about-env-startup >> text:显示首页")).toBe(true);
  expect(app.shows("id:about-env-library")).toBe(true);
  expect(app.shows("id:about-env-permission")).toBe(true);
  expect(app.shows("id:about-export-diagnostics")).toBe(true);
  expect(app.shows("id:about-open-release")).toBe(true);
  expect(app.texts().some(t => t.startsWith("版本 "))).toBe(true);
  expect(app.texts().join("\n")).not.toContain("本地优先的原神记录与养成工作台");

  for (const colorScheme of ["light", "dark"] as const) {
    await app.setColorScheme(colorScheme);
    for (const collapsed of [false, true]) {
      const expanded = app.shows("id:launcher-topbar >> label:收起侧栏");
      if (expanded !== !collapsed) {
        await app.press("id:launcher-sidebar-toggle");
      }
      await app.press("id:settings-tab-general");
      expect(app.shows("id:settings-tab-general")).toBe(true);
      expect(app.shows("id:settings-tab-storage")).toBe(true);
      expect(app.shows("id:settings-tab-update")).toBe(true);
      expect(app.shows("id:settings-tab-about")).toBe(true);
      await app.press("id:settings-tab-update");
      expect(app.shows("id:update-auto-check")).toBe(true);
      expect(app.texts().join("\n")).not.toContain("资料包会自动检查更新");
      await app.press("id:settings-tab-storage");
      expect(app.shows("id:encyclopedia-auto-check")).toBe(true);
      await app.press("id:settings-tab-about");
      expect(app.shows("id:about-license-genshin-db")).toBe(true);
      expect(app.shows("id:about-license-snap-metadata")).toBe(true);
      expect(app.shows("id:about-license-genshin-optimizer")).toBe(true);
      expect(app.shows("id:about-license-anime-game-data")).toBe(true);
      expect(app.shows("id:about-license-auto-artifactarium")).toBe(true);
      expect(app.texts().filter(t => t === "MIT License")).toHaveLength(4);
      expect(app.texts().filter(t => t === "数据致谢")).toHaveLength(1);
      await app.press("id:settings-tab-general");
      expect(app.texts()).not.toContain("备份与恢复");
      expect(app.viewStyle("id:settings-tab-indicator-general")?.backgroundColor).toBeTruthy();
    }
  }

  const reopened = await open(".", { width: 1040, height: 900 });
  await reopened.press("id:nav-settings");
  await reopened.press("id:settings-tab-storage");
  expect(reopened.texts()).toContain("已用 0.0 MB / 512 MB");
  const reopenedSelected = reopened.spanStyle("id:image-cache-limit-512 >> text:512 MB");
  const reopenedUnselected = reopened.spanStyle("id:image-cache-limit-128 >> text:128 MB");
  expect(reopenedSelected?.color).toBeTruthy();
  expect(reopenedSelected?.color).not.toBe(reopenedUnselected?.color);

  await reopened.press("id:settings-tab-general");
  await reopened.press("id:sidebar-option-expanded");
  await reopened.press("id:theme-option-system");
});

windowsTest("drives the Updates tab through ready, skipped, failed and up-to-date states", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-update");

  const current = app.texts().find(text => text.startsWith("当前版本 "));
  expect(current).toBeTruthy();
  const match = /当前版本 (\d+)\.(\d+)\.(\d+)/.exec(current!);
  expect(match).toBeTruthy();
  const nextVersion = `${match![1]}.${match![2]}.${Number(match![3]) + 1}`;
  expect(app.texts()).toContain("尚未检查更新");
  const primaryBg = resolvedColor(LIGHT.primaryBg);
  expect(app.viewStyle("id:update-check")?.backgroundColor?.toLowerCase()).toBe(primaryBg);
  expect(app.viewStyle("id:settings-reset-update-state")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.startsWith(`版本 ${nextVersion} 已下载`)));
  expect(app.shows("id:update-install")).toBe(true);
  expect(app.shows("id:update-install-on-quit")).toBe(true);
  expect(app.shows("id:update-skip")).toBe(true);
  expect(app.viewStyle("id:update-install")?.backgroundColor?.toLowerCase()).toBe(primaryBg);
  expect(app.viewStyle("id:update-install-on-quit")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  expect(app.viewStyle("id:update-check")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  expect(app.viewStyle("id:update-skip")?.backgroundColor?.toLowerCase()).not.toBe(primaryBg);
  await app.press("id:update-notes-toggle");
  expect(app.shows("id:update-notes")).toBe(true);
  expect(app.texts()).toContain("离线夹具更新说明");
  expect(app.texts().join("\n")).not.toContain("manifest");
  expect(app.texts().join("\n")).not.toContain("SHA-256");

  await app.press("id:update-skip");
  await app.waitUntil(() => app.texts().some(text => text === `已跳过版本 ${nextVersion}`));
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-install-on-quit")).toBe(false);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.includes("更新未完成")));
  expect(app.shows("id:update-message")).toBe(true);
  const alerts = accessibilityNodes(app.accessibility("id:settings-updates")).filter(
    node => node.role === "alert",
  );
  expect(alerts.length).toBe(1);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text.includes("检查更新超时")));
  expect(app.shows("id:update-message")).toBe(true);

  await app.press("id:update-check");
  await app.waitUntil(() => app.texts().some(text => text === "已是最新版本"));
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-message")).toBe(false);
  expect(app.shows("id:update-status >> text:已是最新版本")).toBe(true);
  await waitReceipt(app, "已是最新版本");

  await app.press("id:update-channel-beta");
  expect(app.shows("id:update-beta-dialog")).toBe(true);
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("切换到体验版通道并重新检查更新");
  expect(app.texts()).toContain("体验版可能不稳定");
  expect(app.texts()).toContain("可随时回滚或切回稳定版");
  await app.press("id:update-beta-cancel");
  expect(app.shows("id:update-beta-dialog")).toBe(false);
  expect(app.spanStyle("id:update-channel-stable >> text:稳定版").fontWeight).toBe(500);

  await app.press("id:update-channel-beta");
  await app.press("id:update-beta-accept");
  await app.waitUntil(
    () => app.spanStyle("id:update-channel-beta >> text:体验版").fontWeight === 500,
  );
  await app.waitUntil(
    () => app.texts().some(text => text === "通道最新版本 0.0.1-beta.20261201.1 低于当前版本"),
  );
  expect(app.shows("id:update-install")).toBe(false);
  expect(app.shows("id:update-notes-toggle")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("离线夹具旧体验版说明");
  // Let the confirmation modal finish its fade-out before clicking the page beneath it.
  await app.wait(300);
  await app.press("id:update-channel-stable");
  await app.waitUntil(
    () => app.spanStyle("id:update-channel-stable >> text:稳定版").fontWeight === 500,
  );
  await app.waitUntil(() => app.texts().some(text => text === "已是最新版本"));
  expect(app.shows("id:update-notes-toggle")).toBe(false);
  await app.wait(300);

  const enabledColor = app.viewStyle("id:update-auto-check")?.backgroundColor;
  await app.press("id:update-auto-check");
  await app.waitUntil(
    () => app.viewStyle("id:update-auto-check")?.backgroundColor !== enabledColor,
  );
  await app.press("id:update-auto-check");
  await app.waitUntil(
    () => app.viewStyle("id:update-auto-check")?.backgroundColor === enabledColor,
  );
});

windowsTest("persists theme, sidebar and encyclopedia auto-check across restarts", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  await app.press("id:theme-option-dark");
  await app.press("id:sidebar-option-collapsed");
  await app.press("id:settings-tab-storage");
  const enabledColor = app.viewStyle("id:encyclopedia-auto-check")?.backgroundColor;
  expect(enabledColor).toBeTruthy();
  await app.press("id:encyclopedia-auto-check");
  const disabledColor = app.viewStyle("id:encyclopedia-auto-check")?.backgroundColor;
  expect(disabledColor).not.toBe(enabledColor);

  const reopened = await open(".", { width: 1040, height: 900 });
  expect(reopened.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  expect(reopened.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  await reopened.press("id:nav-settings");
  await reopened.press("id:settings-tab-storage");
  expect(reopened.viewStyle("id:encyclopedia-auto-check")?.backgroundColor).toBe(disabledColor);

  // Leave shared test data in the default appearance for later tests.
  await reopened.press("id:settings-tab-general");
  await reopened.press("id:sidebar-option-expanded");
  await reopened.press("id:theme-option-system");
  await reopened.press("id:settings-tab-storage");
  await reopened.press("id:encyclopedia-auto-check");
  expect(reopened.viewStyle("id:encyclopedia-auto-check")?.backgroundColor)
    .not.toBe(disabledColor);
});

windowsTest("checks encyclopedia updates through the local fixture and keeps offline data on failure", async () => {
  const fixtureVersion = "9.9-fixture";
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-storage");
  expect(app.texts()).toContain("内置资料包");
  const bundledVersion = app.texts().find((line) => /^\d+\.\d+$/.test(line)) ?? "";
  expect(bundledVersion).not.toBe("");
  expect(bundledVersion).not.toBe(fixtureVersion);
  expect(app.texts()).toContain(bundledVersion);
  await app.press("id:encyclopedia-refresh");
  await waitReceipt(app, `资料包已更新到版本 ${fixtureVersion}`);
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);
  expect(app.texts()).not.toContain(bundledVersion);
  expect(app.texts()).not.toContain("尚未检查");
  expect(app.shows("id:encyclopedia-warning")).toBe(false);

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("新资料包暂时不可用")));
  expect(app.shows("id:encyclopedia-warning")).toBe(true);
  expect(app.texts().join("\n")).toContain(`已继续使用在线更新（版本 ${fixtureVersion}）`);
  expect(app.texts().join("\n")).not.toContain("SHA-256");
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-refresh");
  await app.waitUntil(() => app.texts().some(t => t.includes("检查更新超时")));
  expect(app.texts().join("\n")).toContain(`已继续使用在线更新（版本 ${fixtureVersion}）`);
  expect(app.texts()).toContain("在线更新");
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-reset");
  expect(app.shows("id:encyclopedia-reset-dialog")).toBe(true);
  expect(app.texts()).toContain("确认重置资料包缓存？");
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("删除已下载的资料包缓存");
  expect(app.texts()).toContain("回退到内置资料包");
  expect(app.texts()).toContain("图片缓存");
  expect(app.texts()).toContain(fixtureVersion);
  await app.press("id:encyclopedia-reset-cancel");
  expect(app.shows("id:encyclopedia-reset-dialog")).toBe(false);
  expect(app.texts()).toContain(fixtureVersion);

  await app.press("id:encyclopedia-reset");
  await app.press("id:encyclopedia-reset-confirm");
  await waitReceipt(app, "已重置资料包缓存，当前使用内置资料");
  expect(app.texts()).toContain("内置资料包");
  expect(app.texts()).toContain(bundledVersion);
  expect(app.texts()).not.toContain(fixtureVersion);
});

windowsTest("tracks custom window size drafts, inline validation and receipts through TSX settings", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.shows("id:settings-window-size")).toBe(true);
  expect(app.shows("id:window-size-1920x1280")).toBe(true);
  expect(app.shows("id:window-size-1280x720")).toBe(true);
  expect(app.shows("id:window-size-custom")).toBe(true);
  expect(app.texts().join("\n")).toContain("默认 1920 × 1280");
  expect(app.texts().join("\n")).toContain("最小 760 × 600");
  expect(app.texts().join("\n")).toContain("下次启动生效");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.press("id:window-size-1280x720");
  await waitReceipt(app, "窗口大小已保存为 1280 × 720，下次启动生效");
  expect(app.spanStyle("id:window-size-1280x720 >> text:1280 × 720").fontWeight).toBe(500);
  expect(app.value("id:window-size-width-input")).toBe("1280");
  expect(app.value("id:window-size-height-input")).toBe("720");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "100");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "80");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.texts()).toContain("未保存更改");
  expect(app.shows("id:window-size-revert")).toBe(true);
  expect(app.enabled("id:window-size-save")).toBe(true);
  await app.press("id:window-size-save");
  await waitReceipt(app, "窗口大小已按允许范围调整为 760 × 600，下次启动生效");
  expect(app.value("id:window-size-width-input")).toBe("760");
  expect(app.value("id:window-size-height-input")).toBe("600");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "abc");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "600");
  expect(app.shows("id:window-size-width-error")).toBe(true);
  expect(app.texts()).toContain("窗口宽度需为正整数像素");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.enabled("id:window-size-save")).toBe(false);
  expect(
    app.viewStyle("id:window-size-width-input-shell")?.borderColors?.[0]?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.dangerInk));
  await app.press("id:window-size-revert");
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);
  expect(app.shows("id:window-size-width-error")).toBe(false);
  expect(app.value("id:window-size-width-input")).toBe("760");
  expect(app.value("id:window-size-height-input")).toBe("600");
  expect(app.enabled("id:window-size-save")).toBe(false);

  await app.clear("window-size-width-input");
  await app.type("window-size-width-input", "1360");
  await app.clear("window-size-height-input");
  await app.type("window-size-height-input", "768");
  expect(app.shows("id:window-size-dirty-bar")).toBe(true);
  expect(app.shows("id:window-size-height-error")).toBe(false);
  await app.press("id:window-size-save");
  await waitReceipt(app, "窗口大小已保存为 1360 × 768，下次启动生效");
  expect(app.spanStyle("id:window-size-custom >> text:自定义").fontWeight).toBe(500);
  expect(app.shows("id:window-size-dirty-bar")).toBe(false);

  const reopened = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await reopened.press("id:nav-settings");
  expect(reopened.value("id:window-size-width-input")).toBe("1360");
  expect(reopened.value("id:window-size-height-input")).toBe("768");
  expect(reopened.shows("id:window-size-message")).toBe(false);
  expect(reopened.shows("id:window-size-dirty-bar")).toBe(false);
  expect(reopened.enabled("id:window-size-save")).toBe(false);
  await reopened.press("id:window-size-1920x1280");
  await waitReceipt(reopened, "窗口大小已保存为 1920 × 1280，下次启动生效");
});

windowsTest("keeps log level and update-state reset permanently visible without advanced options", async () => {
  const app = await open(".", { width: 1040, height: 900, colorScheme: "light" });
  await app.press("id:nav-settings");
  expect(app.shows("id:startup-login-status")).toBe(true);
  await app.press("id:startup-login-refresh");
  expect(app.shows("id:settings-startup-learn-more-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-toggle")).toBe(false);
  expect(app.shows("id:settings-advanced-section")).toBe(false);
  expect(app.texts().join("\n")).not.toContain("隔离数据目录");
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  expect(app.texts().join("\n")).not.toContain("高级选项");

  await app.press("id:settings-tab-storage");
  expect(app.shows("id:settings-data-directory")).toBe(true);
  expect(app.shows("id:settings-log-directory")).toBe(true);
  expect(app.shows("id:settings-export-diagnostics")).toBe(true);
  expect(app.count("id:settings-open-log-directory")).toBe(1);
  expect(app.shows("id:log-level")).toBe(true);
  await app.scroll("id:launcher-settings-scroll", 1600);
  await app.press("id:log-level-debug");
  await app.waitUntil(() =>
    app.spanStyle("id:log-level-debug >> text:调试").fontWeight === 500,
  );
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  await app.scroll("id:launcher-settings-scroll", -2000);

  await app.press("id:settings-tab-update");
  expect(app.shows("id:settings-reset-update-state")).toBe(true);
  await app.press("id:settings-reset-update-state");
  expect(app.shows("id:update-state-reset-dialog")).toBe(true);
  expect(app.texts()).toContain("确认重置更新状态？");
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("删除更新状态文件，下次启动重新检查更新");
  expect(app.texts()).toContain("已下载的安装包");
  await app.press("id:update-state-reset-cancel");
  expect(app.shows("id:update-state-reset-dialog")).toBe(false);

  await app.press("id:settings-reset-update-state");
  await app.press("id:update-state-reset-confirm");
  await waitReceiptMatching(
    app,
    (text) =>
      (text.includes("已重置更新状态") || text.includes("没有可重置的更新状态")) &&
      text.includes("个已下载安装包"),
  );
  expect(app.shows("id:update-state-reset-dialog")).toBe(false);

  await app.press("id:settings-tab-storage");
  await app.scroll("id:launcher-settings-scroll", 1600);
  await app.press("id:log-level-info");
  await app.waitUntil(() =>
    app.spanStyle("id:log-level-info >> text:信息").fontWeight === 500,
  );
  expect(app.texts().join("\n")).not.toContain("环境变量覆盖");
  await app.scroll("id:launcher-settings-scroll", -2000);
});

windowsTest("lays out Settings as symmetric two-column panels within the 1440px ceiling", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await app.press("id:nav-settings");
  const shell = app.layout("id:launcher-page-shell");
  if (!shell) throw new Error("settings shell missing");
  expect(Math.abs(shell.width - 1440)).toBeLessThanOrEqual(1);

  const appearance = app.layout("id:settings-card-appearance");
  const startup = app.layout("id:settings-card-startup");
  if (!appearance || !startup) throw new Error("general settings cards missing");
  expect(startup.x).toBeGreaterThanOrEqual(appearance.x + appearance.width);
  expect(Math.abs(appearance.y - startup.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(appearance.width - startup.width)).toBeLessThanOrEqual(1);
  expect(app.viewStyle("id:settings-card-appearance")?.boxShadow ?? []).toEqual([]);
  expect(app.viewStyle("id:settings-card-startup")?.boxShadow ?? []).toEqual([]);
  expect(app.viewStyle("id:window-size-save")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.primaryBg),
  );

  await app.press("id:settings-tab-storage");
  const encyclopedia = app.layout("id:settings-card-encyclopedia");
  const imageCache = app.layout("id:settings-card-image-cache");
  const locations = app.layout("id:settings-card-storage-locations");
  const diagnostics = app.layout("id:settings-card-local-diagnostics");
  if (!encyclopedia || !imageCache || !locations || !diagnostics) {
    throw new Error("storage settings cards missing");
  }
  expect(Math.abs(encyclopedia.y - imageCache.y)).toBeLessThanOrEqual(1);
  expect(imageCache.x).toBeGreaterThanOrEqual(encyclopedia.x + encyclopedia.width);
  expect(Math.abs(encyclopedia.width - imageCache.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(locations.y - diagnostics.y)).toBeLessThanOrEqual(1);
  expect(diagnostics.x).toBeGreaterThanOrEqual(locations.x + locations.width);
  expect(Math.abs(locations.width - diagnostics.width)).toBeLessThanOrEqual(1);
  expect(locations.y).toBeGreaterThanOrEqual(encyclopedia.y + encyclopedia.height);

  await app.press("id:settings-tab-update");
  const updateCard = app.layout("id:settings-card-update");
  const maintenance = app.layout("id:settings-card-update-maintenance");
  if (!updateCard || !maintenance) throw new Error("update settings cards missing");
  expect(Math.abs(updateCard.y - maintenance.y)).toBeLessThanOrEqual(1);
  expect(maintenance.x).toBeGreaterThanOrEqual(updateCard.x + updateCard.width);
  expect(Math.abs(updateCard.width - maintenance.width)).toBeLessThanOrEqual(1);

  await app.press("id:settings-tab-about");
  const environment = app.layout("id:settings-card-environment");
  const aboutApp = app.layout("id:settings-card-about-app");
  const licenses = app.layout("id:settings-card-licenses");
  if (!environment || !aboutApp || !licenses) throw new Error("about settings cards missing");
  expect(aboutApp.y).toBeGreaterThanOrEqual(environment.y + environment.height);
  expect(Math.abs(aboutApp.y - licenses.y)).toBeLessThanOrEqual(1);
  expect(licenses.x).toBeGreaterThanOrEqual(aboutApp.x + aboutApp.width);
  expect(Math.abs(aboutApp.width - licenses.width)).toBeLessThanOrEqual(1);
  const language = app.layout("id:about-env-language");
  const startupPage = app.layout("id:about-env-startup");
  const libraryEnv = app.layout("id:about-env-library");
  const permission = app.layout("id:about-env-permission");
  if (!language || !startupPage || !libraryEnv || !permission) {
    throw new Error("environment summary cells missing");
  }
  expect(Math.abs(language.y - startupPage.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(language.y - libraryEnv.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(language.y - permission.y)).toBeLessThanOrEqual(1);
  expect(startupPage.x).toBeGreaterThanOrEqual(language.x + language.width);
  expect(libraryEnv.x).toBeGreaterThanOrEqual(startupPage.x + startupPage.width);
  expect(permission.x).toBeGreaterThanOrEqual(libraryEnv.x + libraryEnv.width);
  const db1 = app.layout("id:about-license-genshin-db");
  const db2 = app.layout("id:about-license-snap-metadata");
  if (!db1 || !db2) throw new Error("license grid missing");
  expect(Math.abs(db1.y - db2.y)).toBeLessThanOrEqual(1);
  expect(db2.x).toBeGreaterThanOrEqual(db1.x + db1.width);
  expect(app.viewStyle("id:about-license-genshin-db-badge")?.backgroundColor?.toLowerCase()).toBe(
    resolvedColor(LIGHT.card),
  );
  expect(
    app.viewStyle("id:about-license-genshin-db-badge")?.borderColors?.map((c) => c.toLowerCase()),
  ).toEqual([
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
    resolvedColor(LIGHT.border),
  ]);
  expect(app.viewStyle("id:about-license-genshin-db-badge")?.boxShadow ?? []).toEqual([]);
});

windowsTest("preserves collapsed sidebar tooltips, active highlight, bottom Settings, and theme across pages", async () => {
  const app = await open(".", { width: 1040, height: 720, colorScheme: "light", clock: {}, platform: "web" });
  const lightTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;

  await app.setColorScheme("dark");
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  await app.setColorScheme("light");
  expect(app.shows("id:launcher-topbar >> label:切换深色模式")).toBe(true);

  await app.press("id:launcher-theme-toggle");
  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.shows("id:launcher-sidebar >> text:游戏管理")).toBe(false);
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-settings")).toBe(true);

  await app.hover("id:nav-game");
  await app.wait(200);
  expect(app.texts()).toContain("游戏管理");

  await app.hover("id:nav-encyclopedia");
  await app.wait(200);
  expect(app.texts()).toContain("游戏资料库");

  await app.hover("id:nav-plugins");
  await app.wait(200);
  expect(app.texts()).toContain("插件管理");

  await app.hover("id:nav-settings");
  await app.wait(200);
  expect(app.texts()).toContain("系统设置");

  const darkTitleColor = app.spanStyle("id:launcher-page-title >> text:首页").color;
  expect(darkTitleColor).not.toBe(lightTitleColor);

  for (const [id, title] of [
    ["nav-wishes", "祈愿分析"],
    ["nav-inventory", "背包仓库"],
    ["nav-achievements", "成就管理"],
    ["nav-encyclopedia", "游戏资料库"],
    ["nav-plugins", "插件管理"],
    ["nav-settings", "系统设置"],
  ] as const) {
    await app.press(`id:${id}`);
    expect(app.shows(`id:launcher-page-title >> text:${title}`)).toBe(true);
    expect(app.spanStyle(`id:launcher-page-title >> text:${title}`).color).toBe(darkTitleColor);
    expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
    expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);
  }

  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(500);

  // Leave shared test data expanded and light for later tests.
  await app.press("id:launcher-theme-toggle");
  await app.press("id:launcher-sidebar-toggle");
});
