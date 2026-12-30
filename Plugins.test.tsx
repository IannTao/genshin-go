// Launcher workbench integration tests split by user intent (ADR-0005).
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { LIGHT } from "./ui/design/tokens";
import { resolvedColor, openPluginInjection } from "./tests/.fixture/workbench-driver";
const windowsTest = platform === "windows" ? test : test.skip;
windowsTest("confirms plugin injection toggle and persists master switch across restarts", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  expect(app.shows("id:launcher-page-title >> text:插件管理")).toBe(true);
  expect(app.shows("id:plugins-master-bar")).toBe(true);
  expect(app.shows("id:plugins-list-panel")).toBe(true);
  expect(app.shows("id:plugins-inspector")).toBe(true);
  expect(app.shows("id:plugins-risk-card")).toBe(false);
  expect(app.shows("id:plugins-builtin-agent")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-get")).toBe(true);
  expect(app.shows("id:plugins-empty-state")).toBe(true);
  expect(app.shows("id:plugins-filter")).toBe(true);
  expect(app.shows("id:plugins-search")).toBe(false);

  const offSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(offSwitchColor).toBeTruthy();
  // The built-in agent switch stays visibly neutral while the master switch is off.
  expect(app.viewStyle("id:plugin-toggle-GenshinGoAgent")?.backgroundColor).toBe(offSwitchColor);
  const copy = app.texts().join("\n");
  // 内部实现细节与规格明确禁止的旧文案；产品词由各自功能用例正向覆盖。
  for (const forbidden of ["[General]", "plugins-state.json", "跨重启保持", "扩展", "插件设置"]) {
    expect(copy).not.toContain(forbidden);
  }

  await app.press("id:plugins-risk-link");
  await app.waitFor("id:plugins-risk-popover");
  expect(app.texts().some((line) => line.includes("注入第三方插件需要管理员权限"))).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-risk-popover", { state: "gone" });

  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("开启插件注入？");

  await app.press("id:plugins-confirm-cancel");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);
  await app.wait(300);

  // Keyboard focus, Enter/Escape and Tab trapping are verified in the real
  // Windows window test; here the mouse path confirms the same destructive
  // action only runs after explicit confirmation.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offSwitchColor,
  );
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-open-folder")).toBe(true);
  expect(app.texts()).toContain("尚未安装游戏插件");
  const onSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(app.viewStyle("id:plugin-toggle-GenshinGoAgent")?.backgroundColor).toBe(onSwitchColor);

  const reopenedOn = await open(".", { width: 1040, height: 800 });
  await reopenedOn.press("id:nav-plugins");
  await reopenedOn.waitUntil(() => reopenedOn.shows("id:plugins-management-area"));
  expect(reopenedOn.shows("id:plugin-row-GenshinGoAgent")).toBe(true);

  await reopenedOn.press("id:plugins-injection-switch");
  await reopenedOn.waitUntil(
    () => reopenedOn.viewStyle("id:plugins-injection-switch")?.backgroundColor === offSwitchColor,
  );
  expect(reopenedOn.shows("id:plugins-management-area")).toBe(true);
  expect(reopenedOn.shows("id:plugins-confirm-dialog")).toBe(false);

  const reopenedOff = await open(".", { width: 1040, height: 800 });
  await reopenedOff.press("id:nav-plugins");
  await reopenedOff.waitUntil(
    () => reopenedOff.viewStyle("id:plugins-injection-switch")?.backgroundColor === offSwitchColor,
  );
  expect(reopenedOff.shows("id:plugins-management-area")).toBe(true);
});

windowsTest("installs plugins from the preset catalog, direct link, and local zips with safe rejection", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  await openPluginInjection(app);
  await app.wait(300);

  // 预置仓库：夹具目录列出 .zip 资产、版本、体积、摘要与更新比对状态。
  await app.press("id:plugins-get");
  expect(app.shows("id:plugins-get-dialog")).toBe(true);
  expect(app.shows("id:plugins-get-tab-catalog")).toBe(true);
  expect(app.shows("id:plugins-url-input")).toBe(false);
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));
  expect(app.texts()).toContain("FufuUnlockerIsland.zip");
  expect(app.texts()).toContain("FufuWrappedPlugin.zip");
  expect(app.texts()).toContain("ConfigProbe.zip");
  expect(app.shows("id:plugins-asset-meta-0")).toBe(true);
  expect(app.texts().some((line) => line.includes("版本 1.0.0"))).toBe(true);
  expect(app.shows("id:plugins-asset-summary-0")).toBe(true);
  expect(app.texts().some((line) => line.includes("解锁帧率与画质限制"))).toBe(true);

  // Three tabs switch cleanly inside the 680px dialog.
  await app.press("id:plugins-get-tab-url");
  expect(app.shows("id:plugins-url-label >> text:直链地址")).toBe(true);
  expect(app.shows("id:plugins-url-field >> label:直链地址")).toBe(true);
  expect(app.shows("id:plugins-local-input")).toBe(false);
  await app.press("id:plugins-get-tab-local");
  expect(app.shows("id:plugins-local-label >> text:本地路径")).toBe(true);
  expect(app.shows("id:plugins-local-field >> label:本地路径")).toBe(true);
  expect(app.shows("id:plugins-url-input")).toBe(false);
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"));

  await app.press("id:plugins-asset-install-0");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:已安装"), {
    timeout: 15000,
  });
  expect(app.shows("id:plugins-asset-install-0 >> text:重新安装")).toBe(true);
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);
  expect(app.texts().some((line) => line.includes("预置仓库"))).toBe(true);
  expect(app.texts().some((line) => line.includes("v1.0.0"))).toBe(true);
  expect(app.viewStyle("id:plugin-toggle-FufuUnlockerIsland")?.backgroundColor)
    .toBe(app.viewStyle("id:plugins-injection-switch")?.backgroundColor);

  // 直链导入先做本地格式校验，合法外部直链必须经过二次确认。
  await app.press("id:plugins-get");
  await app.press("id:plugins-get-tab-url");
  await app.type("plugins-url-input", "tests/data/plugin-fufu-v2.zip");
  await app.press("id:plugins-url-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("http(s) 直链")));
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(false);
  await app.clear("plugins-url-input");
  await app.type("plugins-url-input", "https://example.com/plugin.zip");
  await app.press("id:plugins-url-install");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("下载并安装外部插件？");
  expect(app.texts().some(t => t.includes("https://example.com/plugin.zip"))).toBe(true);
  await app.press("id:plugins-url-confirm-cancel");
  expect(app.shows("id:plugins-url-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-get-dialog")).toBe(true);

  // 本地导入：v2 压缩包以同名外置目录更新插件，程序文件替换为 2.0.0。
  await app.press("id:plugins-get-tab-local");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-v2.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-0 >> text:覆盖更新"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-FufuUnlockerIsland")).toBe(true);
  expect(app.texts().some((line) => line.includes("v2.0.0"))).toBe(true);
  expect(app.texts().some((line) => line.includes("本地"))).toBe(true);
  expect(app.texts().some((line) => line.includes("v1.0.0"))).toBe(false);

  // 本地导入：单层外置目录压缩包安装为独立插件。
  await app.press("id:plugins-get");
  await app.press("id:plugins-get-tab-local");
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-wrapped.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-1 >> text:已安装"), {
    timeout: 15000,
  });

  // 非法包：缺少入口 dll、路径穿越与损坏压缩包均给出明确提示，不污染插件列表。
  await app.press("id:plugins-get-tab-local");
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-broken.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("缺少入口 .dll 或 config.ini")));
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-traversal.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("不安全路径")));
  await app.clear("plugins-local-input");
  await app.type("plugins-local-input", "tests/data/plugin-fufu-corrupt.zip");
  await app.press("id:plugins-local-install");
  await app.waitUntil(() => app.texts().some(t => t.includes("已损坏")));
  await app.press("id:plugins-get-close");
  expect(app.shows("id:plugin-row-FufuWrappedPlugin")).toBe(true);
  expect(app.texts()).not.toContain("plugin-fufu-broken");
  expect(app.texts()).not.toContain("CorruptPlugin");

  // 重启后插件列表与默认开启的独立开关保持不变。
  const reopened = await open(".", { width: 1040, height: 800 });
  await reopened.press("id:nav-plugins");
  await reopened.waitUntil(() => reopened.shows("id:plugin-row-FufuUnlockerIsland"));
  expect(reopened.shows("id:plugin-row-FufuWrappedPlugin")).toBe(true);
  expect(reopened.viewStyle("id:plugin-toggle-FufuWrappedPlugin")?.backgroundColor)
    .toBe(reopened.viewStyle("id:plugins-injection-switch")?.backgroundColor);
}, 60000);

windowsTest("edits and persists dynamic plugin configuration values", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-plugins");
  await openPluginInjection(app);
  await app.wait(300);
  await app.press("id:plugins-get");
  await app.waitUntil(() => app.shows("id:plugins-asset-0"), { timeout: 15000 });
  await app.press("id:plugins-get-tab-local");
  await app.type("plugins-local-input", "tests/data/plugin-config-probe.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-2 >> text:已安装"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");
  await app.wait(300);
  expect(app.shows("id:plugin-row-ConfigProbe")).toBe(true);

  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-ConfigProbe"));
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-0"));
  expect(app.shows("id:plugin-settings-grid-ConfigProbe")).toBe(true);
  expect(app.shows("id:plugin-setting-description-ConfigProbe-0")).toBe(true);
  expect(app.shows("id:plugin-setting-switch-ConfigProbe-1")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-2")).toBe(true);
  expect(app.shows("id:plugin-setting-select-ConfigProbe-3")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-4")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-5")).toBe(true);
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("1.5");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("60");
  expect(app.value("plugin-setting-input-ConfigProbe-4")).toBe("F1");
  expect(app.value("plugin-setting-input-ConfigProbe-5")).toBe("默认文本");
  const boolOnColor = app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor;

  // Numeric inputs sanitize characters and persist valid values in place.
  await app.clear("plugin-setting-input-ConfigProbe-0");
  await app.type("plugin-setting-input-ConfigProbe-0", "2.5x");
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("2.5");
  await app.press("id:plugin-setting-switch-ConfigProbe-1");
  const boolOffColor = app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor;
  expect(boolOffColor).not.toBe(boolOnColor);
  await app.clear("plugin-setting-input-ConfigProbe-2");
  await app.type("plugin-setting-input-ConfigProbe-2", "120");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");

  // Enum options open from the trigger and persist the chosen label/value.
  const enumTrigger = app.layout("id:plugin-setting-select-ConfigProbe-3");
  expect(enumTrigger?.width).toBeLessThanOrEqual(220.5);
  expect(
    app.viewStyle("id:plugin-setting-select-ConfigProbe-3")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.subtleCellBg));
  await app.press("id:plugin-setting-select-ConfigProbe-3");
  expect(app.shows("id:plugin-setting-popup-ConfigProbe-3")).toBe(true);
  expect(
    app.viewStyle("id:plugin-setting-popup-ConfigProbe-3")?.backgroundColor?.toLowerCase(),
  ).toBe(resolvedColor(LIGHT.dialogSurface));
  await app.press("id:plugin-setting-option-ConfigProbe-3-1");
  expect(app.shows("id:plugin-setting-popup-ConfigProbe-3")).toBe(false);
  expect(app.texts()).toContain("稳定");

  await app.clear("plugin-setting-input-ConfigProbe-4");
  await app.type("plugin-setting-input-ConfigProbe-4", "F2");
  await app.clear("plugin-setting-input-ConfigProbe-5");
  await app.type("plugin-setting-input-ConfigProbe-5", "自定义");

  // Selecting another item and returning reloads the persisted configuration from disk.
  await app.press("id:plugin-row-GenshinGoAgent");
  expect(app.shows("id:plugin-inspector-name")).toBe(true);
  expect(app.texts()).toContain("游戏内代理（圣遗物穿戴）");
  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-ConfigProbe"));
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-0"));
  expect(app.value("plugin-setting-input-ConfigProbe-0")).toBe("2.5");
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");
  expect(app.value("plugin-setting-input-ConfigProbe-4")).toBe("F2");
  expect(app.value("plugin-setting-input-ConfigProbe-5")).toBe("自定义");
  expect(app.texts()).toContain("稳定");
  expect(app.viewStyle("id:plugin-setting-switch-ConfigProbe-1")?.backgroundColor)
    .toBe(boolOffColor);

  // An invalid numeric draft is never written and reverts on reload.
  await app.clear("plugin-setting-input-ConfigProbe-2");
  await app.type("plugin-setting-input-ConfigProbe-2", "-");
  await app.press("id:plugin-row-GenshinGoAgent");
  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-2"));
  expect(app.value("plugin-setting-input-ConfigProbe-2")).toBe("120");
}, 60000);
