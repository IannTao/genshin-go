// Wide-desktop contract for the Plugins scheme A v3 split console: 1600px
// master-detail layout, typography-only list without search or placeholder icon
// boxes, status filters with reset empty state, adaptive three-column parameter
// grid with six control kinds, six-state proxy panel and load log tab.
import { expect, open, test } from "nsh/test";
import { expectPageHeaderActionRow } from "../tests/.fixture/ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

function required(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) {
    throw new Error(`plugins layout missing: ${selector}`);
  }
  return layout;
}

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

test("keeps the plugins split console redesign contracts in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("id:nav-plugins");
  await app.waitFor("id:plugin-row-GenshinGoAgent");
  expectPageHeaderActionRow(app, [
    "plugins-rescan",
    "plugins-open-folder",
    "plugins-get",
  ]);

  // 1600px wide console with left grouped list and right three-tab inspector.
  const shell = required(app, "id:launcher-page-shell");
  expect(Math.abs(shell.width - 1600)).toBeLessThanOrEqual(1);
  const list = required(app, "id:plugins-list-panel");
  const inspector = required(app, "id:plugins-inspector");
  expect(list.x + list.width).toBeLessThanOrEqual(inspector.x);
  expect(Math.abs(list.y - inspector.y)).toBeLessThanOrEqual(0.5);
  expect(inspector.width).toBeGreaterThan(900);

  // No plugin search input; only the five state segments are present.
  expect(app.shows("id:plugins-search")).toBe(false);
  expect(
    accessibilityNodes(app.accessibility()).some(
      (node) =>
        node.role === "searchbox" ||
        (node.role === "textbox" && node.name.includes("搜索")),
    ),
  ).toBe(false);
  const texts = app.texts();
  for (const label of ["全部", "已启用", "已停用", "可配置", "需注意"]) {
    expect(texts).toContain(label);
  }

  // Pure typography list: no decorative placeholder icon box in rows/inspector.
  expect(app.shows("id:plugin-row-GenshinGoAgent-icon")).toBe(false);
  const listCopy = app.texts().join("\n");
  expect(listCopy).not.toContain("选择插件图标");

  // Built-in inspector exposes the six-state proxy panel structured fields.
  expect(app.shows("id:plugin-proxy-panel")).toBe(true);
  for (const label of ["运行状态与协议", "代理版本", "游戏版本", "协议版本", "写入权限"]) {
    expect(app.texts()).toContain(label);
  }
  expect(app.shows("id:plugins-proxy-state")).toBe(true);
  expect(app.shows("id:plugins-proxy-version")).toBe(true);
  expect(app.shows("id:plugins-proxy-game")).toBe(true);
  expect(app.shows("id:plugins-proxy-protocol")).toBe(true);
  expect(app.shows("id:plugins-proxy-writable")).toBe(true);
  expect(app.texts().some((line) => line === "可写" || line === "只读")).toBe(true);
  await app.press("id:plugin-inspector-tab-log");
  expect(app.shows("id:plugin-load-log")).toBe(true);
  await app.press("id:plugin-inspector-tab-info");

  // Status filter with no match shows the dedicated empty state and reset action.
  await app.press("id:plugins-filter-disabled");
  await app.waitFor("id:plugins-filter-empty");
  expect(app.texts()).toContain("没有匹配的插件");
  expect(app.accessibility("id:plugins-filter-disabled")?.checked).toBe("true");
  expect(app.shows("id:plugins-filter-reset")).toBe(true);
  await app.press("id:plugins-filter-reset");
  await app.waitUntil(() => app.shows("id:plugin-row-GenshinGoAgent"));
  expect(app.accessibility("id:plugins-filter-all")?.checked).toBe("true");
  expect(app.shows("id:plugins-filter-empty")).toBe(false);

  // Install the six-kind configuration probe plugin through the 680px dialog.
  await app.press("id:plugins-get");
  const cardWidth = app.layout("id:plugins-get-card")?.width ?? 0;
  expect(cardWidth).toBeGreaterThanOrEqual(600);
  expect(cardWidth).toBeLessThanOrEqual(680);
  await app.press("id:plugins-get-tab-local");
  expect(app.shows("id:plugins-url-input")).toBe(false);
  expect(app.shows("id:plugins-local-label >> text:本地路径")).toBe(true);
  await app.type("plugins-local-input", "tests/data/plugin-config-probe.zip");
  await app.press("id:plugins-local-install");
  await app.press("id:plugins-get-tab-catalog");
  await app.waitUntil(() => app.shows("id:plugins-asset-status-2 >> text:已安装"), {
    timeout: 15000,
  });
  await app.press("id:plugins-get-close");

  await app.waitFor("id:plugin-row-ConfigProbe");
  await app.press("id:plugin-row-ConfigProbe");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-ConfigProbe"));
  await app.waitUntil(() => app.shows("id:plugin-setting-input-ConfigProbe-0"));

  // Adaptive three-column grid on the wide right inspector without nested cards.
  const cell0 = required(app, "id:plugin-setting-ConfigProbe-0");
  const cell1 = required(app, "id:plugin-setting-ConfigProbe-1");
  const cell2 = required(app, "id:plugin-setting-ConfigProbe-2");
  const cell3 = required(app, "id:plugin-setting-ConfigProbe-3");
  expect(Math.abs(cell0.y - cell1.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(cell1.y - cell2.y)).toBeLessThanOrEqual(1);
  expect(cell1.x).toBeGreaterThan(cell0.x + cell0.width - 1);
  expect(cell2.x).toBeGreaterThan(cell1.x + cell1.width - 1);
  expect(cell3.y).toBeGreaterThan(cell0.y + 1);
  expect(Math.abs(cell3.x - cell0.x)).toBeLessThanOrEqual(2);
  expect(cell0.width).toBeGreaterThan(200);

  // All six control kinds and visible parameter descriptions render.
  expect(app.shows("id:plugin-setting-switch-ConfigProbe-1")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-0")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-2")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-4")).toBe(true);
  expect(app.shows("id:plugin-setting-select-ConfigProbe-3")).toBe(true);
  expect(app.shows("id:plugin-setting-input-ConfigProbe-5")).toBe(true);
  expect(app.shows("id:plugin-setting-name-ConfigProbe-0")).toBe(true);
  expect(app.shows("id:plugin-setting-description-ConfigProbe-0")).toBe(true);

  // Filter strips built-in from configurable results and empty attention resets.
  await app.press("id:plugins-filter-configurable");
  expect(app.shows("id:plugin-row-ConfigProbe")).toBe(true);
  expect(app.shows("id:plugin-row-GenshinGoAgent")).toBe(false);
  await app.press("id:plugins-filter-attention");
  await app.waitFor("id:plugins-filter-empty");
  await app.press("id:plugins-filter-reset");

  // Info tab states source, entry file, permission explanation and upgrade policy.
  await app.press("id:plugin-inspector-tab-info");
  expect(app.shows("id:plugin-info-source")).toBe(true);
  expect(app.shows("id:plugin-info-entry")).toBe(true);
  expect(app.texts()).toContain("本地");
  expect(app.texts()).toContain("probe.dll");
  expect(app.texts()).toContain("权限说明");
  expect(app.texts()).toContain("升级保留策略");

  await app.press("id:plugin-inspector-tab-log");
  expect(app.shows("id:plugin-load-log")).toBe(true);
  expect(app.shows("id:plugin-load-log-empty")).toBe(true);
});
