import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

async function openAccount(app: TestApp) {
  await app.press("id:nav-account");
}

async function openSpaces(app: TestApp) {
  await openAccount(app);
  if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
  }
}

async function createUid(app: TestApp, uid: string) {
  await openSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("创建 UID 数据空间");
}

async function authorize(app: TestApp) {
  await openAccount(app);
  await app.press("扫码添加米哈游账号");
  await app.press("模拟扫码确认");
  await app.waitFor("米游社授权已保存");
}

async function openCommunityCalendar(app: TestApp) {
  if (!app.shows("id:community-sign-in-calendar")) {
    await app.press("id:community-sign-in-calendar-toggle");
  }
}

async function openGameHistory(app: TestApp) {
  if (!app.shows("id:game-sign-in-history")) {
    await app.press("id:game-sign-in-history-toggle");
  }
}

test(
  "drives QR scan stages, authorization checks and credential renewal on the TSX account page",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1000 });
    await openAccount(app);
    expect(app.shows("id:account-overview-empty")).toBe(true);
    expect(app.texts()).toContain("尚未保存米哈游账号");
    expect(app.texts()).toContain("打开 UID 管理");

    await app.press("扫码添加米哈游账号");
    await app.waitFor("等待扫描：请使用米游社扫码");
    expect(app.shows("id:authorization-qr")).toBe(true);
    expect(app.texts()).not.toContain("扫码添加米哈游账号");
    await app.press("模拟已扫描");
    await app.waitUntil(() => app.texts().includes("等待确认：请在米游社确认授权"), {
      timeout: 8000,
    });
    await app.press("模拟二维码过期");
    await app.waitUntil(() => app.texts().includes("二维码已过期，请刷新二维码"), {
      timeout: 8000,
    });
    expect(app.shows("id:authorization-qr")).toBe(false);
    await app.press("刷新二维码");
    await app.waitFor("等待扫描：请使用米游社扫码");
    expect(app.shows("id:authorization-qr")).toBe(true);
    await app.press("取消扫码");
    expect(app.texts()).toContain("已取消扫码");
    expect(app.texts()).toContain("尚未保存米哈游账号");

    await app.press("扫码添加米哈游账号");
    await app.press("模拟手机取消");
    await app.waitUntil(() => app.texts().includes("已取消扫码"), { timeout: 8000 });
    expect(app.texts()).toContain("尚未保存米哈游账号");

    await app.press("扫码添加米哈游账号");
    await app.press("模拟扫码网络失败");
    await app.waitUntil(
      () => app.texts().includes("网络失败：无法连接米哈游服务，请重试"),
      { timeout: 8000 },
    );
    expect(app.texts()).toContain("尚未保存米哈游账号");
    await app.press("刷新二维码");
    await app.waitFor("等待扫描：请使用米游社扫码");
    await app.press("取消扫码");

    await app.press("扫码添加米哈游账号");
    await app.press("模拟服务风控");
    await app.waitUntil(
      () => app.texts().includes("扫码服务拒绝请求：设备或网络环境存在风险（-3503）"),
      { timeout: 8000 },
    );
    await app.press("取消扫码");

    await app.press("扫码添加米哈游账号");
    await app.press("模拟扫码确认新凭据");
    await app.waitFor("米游社授权已保存");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
    await app.waitUntil(() => app.texts().includes("刷新米游社资料"));
    expect(app.shows("id:nav-account >> text:UID 123456789")).toBe(true);
    await app.waitUntil(() => app.shows("id:nav-account >> text:望月旅人"));

    await app.press("管理授权");
    await app.press("检查授权：10001");
    await app.waitFor("账号 10001 米游社授权有效");

    await app.press("重新扫码：10001");
    await app.press("模拟扫码确认");
    await app.waitFor("米游社授权已续期");
    await app.press("检查授权：10001");
    await app.waitFor("账号 10001 授权已失效，请重新扫码");

    await app.press("重新扫码：10001");
    await app.press("模拟另一米哈游账号");
    await app.press("模拟扫码确认");
    await app.waitFor("扫码账号与待更新账号不一致，请使用原账号重新扫码");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
  },
  60000,
);

test(
  "renders community and game sign-in cards, near seven-day calendars and sidebar linkage",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1100 });
    await openAccount(app);
    await app.press("模拟签到已完成但奖励未确认");
    await authorize(app);
    await app.waitFor("社区签到：已签到");
    await app.waitFor("今日已签到");
    expect(app.texts()).toContain("米游社社区 · 米游币奖励");
    expect(app.texts()).toContain("已签到 · 领取待确认");
    expect(app.texts()).toContain("原神 · 天空岛（国服官服）");
    expect(app.texts()).toContain("本月已签 12 天");
    expect(app.texts()).toContain("原石 × 20");
    await openCommunityCalendar(app);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:已签到")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:领取待确认")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-01 >> text:未检查")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-01 >> text:未知")).toBe(true);
    expect(app.texts()).not.toContain("0 米游币");

    await openGameHistory(app);
    expect(app.texts()).toContain("1970-01-02（今日） · 已签到 · 原石 × 20 · 本月 12 天");
    expect(app.texts()).toContain("1970-01-01 · 未检查 · — · —");

    await app.press("模拟签到状态已确认领取");
    await app.press("检查奖励领取");
    await app.waitFor("已领取 · 30 米游币");
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:30 米游币")).toBe(true);
    expect(app.texts()).not.toContain("检查奖励领取");

    await app.waitUntil(() => app.shows("id:nav-account >> text:已签到"));
    expect(app.shows("id:nav-account >> text:UID 123456789")).toBe(true);
    expect(app.shows("id:nav-account >> text:望月旅人")).toBe(true);

    await app.press("id:game-sign-in-auto-switch");
    expect(app.texts()).toContain("自动签到已关闭");
    await app.press("模拟签到跨日");
    await app.waitFor("签到请求次数：2");
    await app.waitFor("社区签到：已签到");
    await app.waitUntil(() => app.texts().includes("1970-01-03（今日） · 未检查 · — · —"));
    expect(app.texts()).toContain("游戏签到请求次数：1");
    await app.press("id:game-sign-in-action");
    await app.waitFor("游戏签到请求次数：2");
    await app.waitUntil(() =>
      app.texts().includes("1970-01-03（今日） · 已签到 · 原石 × 20 · 本月 12 天"),
    );

    await app.press("管理授权");
    await app.press("移除账号：10001");
    await app.press("account-removal-confirm");
    await app.waitFor("已移除米游社授权，游戏记录已保留。");
    expect(app.shows("id:game-sign-in-card")).toBe(false);
    expect(app.texts()).toContain("尚未保存米哈游账号");
    await app.waitUntil(() => app.shows("id:nav-account >> text:未授权"));
  },
  60000,
);

test(
  "keeps failed and expired community sign-in days explicit, supports retry and recovers after rescanning",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1000 });
    await authorize(app);
    await app.waitFor("社区签到：已签到");

    await app.press("模拟签到需要人工验证");
    await app.press("模拟签到跨日");
    await app.waitFor("社区签到：失败，请在米游社完成验证或签到后重试");
    expect(app.texts()).toContain("重试社区签到");
    await openCommunityCalendar(app);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:失败")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:未领取")).toBe(true);
    expect(app.texts()).not.toContain("0 米游币");
    await app.press("模拟当天签到尚未完成");
    await app.press("重试社区签到");
    await app.waitFor("社区签到：成功");
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:30 米游币")).toBe(true);

    await app.press("模拟签到授权失效");
    await app.press("模拟签到跨日");
    await app.waitFor("社区签到：失败，签到授权不可用");
    expect(app.shows("id:account-primary-cta >> text:重新扫码续期")).toBe(true);
    expect(app.shows("id:community-sign-in-rescan >> text:重新扫码续期")).toBe(true);
    expect(app.shows("id:account-authorization-status >> text:需续期")).toBe(true);
    expect(app.viewStyle("id:account-authorization-status")?.backgroundColor?.toLowerCase()).toBe(
      `${LIGHT.warningBadgeBg}ff`.toLowerCase(),
    );
    expect(app.texts()).not.toContain("重试社区签到");
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:失败")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:未领取")).toBe(true);

    await app.press("模拟当天签到尚未完成");
    await app.press("id:community-sign-in-rescan");
    await app.waitFor("等待扫描：请使用米游社扫码");
    await app.press("模拟扫码确认新凭据");
    await app.waitFor("米游社授权已续期");
    await app.waitFor("社区签到：成功");
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:30 米游币")).toBe(true);
  },
  60000,
);

test(
  "creates and switches 9- and 10-digit UID spaces and deletes history within one UID only",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1000 });
    await openSpaces(app);
    await app.type("game-uid", "12345678");
    await app.press("创建 UID 数据空间");
    expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
    await app.clear("game-uid");
    await app.type("game-uid", "123456789");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：123456789");
    await app.type("game-uid", "9876543210");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：9876543210");
    expect(app.texts()).toContain("切换至 UID：123456789");
    await app.press("切换至 UID：123456789");
    await app.waitFor("当前游戏 UID：123456789");

    await authorize(app);
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
    await app.press("id:nav-inventory");
    expect(app.texts()).toContain("材料同步");
    expect(app.texts()).not.toContain("同步养成材料");
    await app.press("id:inventory-sync-toggle");
    expect(app.shows("id:inventory-sync-materials >> text:同步养成材料")).toBe(true);
    await app.press("id:inventory-sync-close");
    expect(app.shows("id:inventory-sync-panel")).toBe(false);
    await openAccount(app);
    await openSpaces(app);
    expect(app.texts()).toContain("已绑定");

    await app.press("资料管理");
    await app.press("删除历史记录");
    expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
    expect(app.texts()).toContain("删除 UID 123456789 的历史记录？");
    expect(app.texts()).toContain(
      "将清除 UID 123456789 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。",
    );
    await app.press("id:profile-history-delete-cancel");
    expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
    expect(app.texts()).not.toContain("已清除 UID 123456789 的本机历史记录");

    await app.press("删除历史记录");
    await app.press("id:profile-history-delete-confirm");
    await app.waitFor("已清除 UID 123456789 的本机历史记录");
    expect(app.texts()).toContain("切换至 UID：9876543210");
    expect(app.texts()).toContain("米哈游账号：10001");

    await app.press("切换至 UID：9876543210");
    await app.waitFor("当前游戏 UID：9876543210");
    await app.press("id:nav-profile");
    expect(app.texts()).toContain("当前游戏 UID：9876543210");
    await openAccount(app);
    expect(app.texts()).toContain("已验证游戏 UID：123456789");

    await app.press("管理授权");
    await app.press("移除账号：10001");
    await app.press("account-removal-confirm");
    await app.waitFor("已移除米游社授权，游戏记录已保留。");
    expect(app.texts()).toContain("尚未保存米哈游账号");
    await openSpaces(app);
    expect(app.texts()).toContain("当前游戏 UID：9876543210");
    expect(app.texts()).toContain("切换至 UID：123456789");
  },
  60000,
);

test(
  "removes UID data spaces after confirmation while keeping other UIDs and MiYouShe authorization",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1000 });
    await openSpaces(app);
    await app.type("game-uid", "123456789");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：123456789");
    await app.type("game-uid", "9876543210");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：9876543210");

    await app.press("扫码添加米哈游账号");
    await app.press("模拟扫码确认");
    await app.waitFor("米游社授权已保存");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
    await openSpaces(app);
    expect(app.texts()).toContain("已绑定");

    // Cancel keeps the active UID space untouched.
    await app.press("id:account-remove-uid-9876543210");
    expect(app.shows("id:account-uid-space-delete-dialog")).toBe(true);
    expect(app.texts()).toContain("移除 UID 9876543210 的数据空间？");
    expect(app.texts()).toContain(
      "将永久删除 UID 9876543210 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。当前游戏 UID 将切换到剩余 UID 或清空选择。",
    );
    await app.press("account-uid-space-delete-cancel");
    expect(app.shows("id:account-uid-space-delete-dialog")).toBe(false);
    expect(app.texts()).not.toContain("已移除 UID 9876543210 的数据空间");
    expect(app.texts()).toContain("当前游戏 UID：9876543210");

    // Confirming the active removal switches to the remaining UID and keeps auth.
    await app.press("id:account-remove-uid-9876543210");
    await app.press("account-uid-space-delete-confirm");
    await app.waitFor("已移除 UID 9876543210 的数据空间");
    expect(app.texts()).toContain("当前游戏 UID：123456789");
    expect(app.texts()).not.toContain("切换至 UID：9876543210");
    expect(app.texts()).toContain("UID 123456789（当前）");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
    await app.press("id:nav-profile");
    expect(app.texts()).toContain("当前游戏 UID：123456789");
    expect(app.texts().join("\n")).not.toContain("9876543210");

    // Removing the last bound UID clears the active UID and keeps MiYouShe auth.
    await openSpaces(app);
    await app.press("id:account-remove-uid-123456789");
    expect(app.texts()).toContain("移除 UID 123456789 的数据空间？");
    expect(app.texts()).toContain(
      "将永久删除 UID 123456789 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。当前游戏 UID 将切换到剩余 UID 或清空选择。",
    );
    await app.press("account-uid-space-delete-confirm");
    await app.waitFor("已移除 UID 123456789 的数据空间");
    expect(app.texts()).toContain("尚未选择游戏 UID");
    expect(app.texts()).not.toContain("切换至 UID：123456789");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).toContain("已验证游戏 UID：123456789");
    await app.waitFor("id:nav-account >> text:未选择 UID");
    await app.press("id:nav-profile");
    expect(app.texts()).toContain("尚未选择游戏 UID");
    expect(app.texts()).not.toContain("当前游戏 UID：123456789");
    await app.press("id:nav-achievements");
    expect(app.texts()).toContain("尚未选择游戏 UID");
    expect(app.texts().join("\n")).not.toContain("当前游戏 UID：123456789");

    // The retained authorization can recreate a clean space for the same UID.
    await openSpaces(app);
    await app.type("game-uid", "123456789");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：123456789");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).not.toContain("切换至 UID：9876543210");
  },
  60000,
);

test(
  "labels the game UID field and keeps its bounded width aligned",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1040, height: 800 });
    await openSpaces(app);
    expect(app.shows("id:game-uid-label >> text:游戏 UID")).toBe(true);
    expect(app.shows("id:game-uid-field >> label:游戏 UID")).toBe(true);
    const label = app.layout("id:game-uid-label");
    const input = app.layout("id:game-uid");
    if (!label || !input) {
      throw new Error("game-uid label or input layout missing");
    }
    expect(input.width).toBeLessThanOrEqual(220.5);
    expect(input.x).toBeGreaterThanOrEqual(label.x + label.width + 7.5);
  },
  60000,
);

test(
  "keeps the active UID when a non-active data space is removed",
  async () => {
    const app = await open("./AccountApp.tsx", { clock: {}, width: 1080, height: 1000 });
    await openSpaces(app);
    await app.type("game-uid", "123456789");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：123456789");
    await app.type("game-uid", "987654321");
    await app.press("创建 UID 数据空间");
    await app.waitFor("当前游戏 UID：987654321");

    await app.press("id:account-remove-uid-123456789");
    expect(app.texts()).toContain("移除 UID 123456789 的数据空间？");
    expect(app.texts()).toContain(
      "将永久删除 UID 123456789 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。",
    );
    await app.press("account-uid-space-delete-confirm");
    await app.waitFor("已移除 UID 123456789 的数据空间");
    expect(app.texts()).toContain("当前游戏 UID：987654321");
    expect(app.texts()).not.toContain("切换至 UID：123456789");
    expect(app.texts()).toContain("UID 987654321（当前）");
  },
  60000,
);

function layoutById(app: TestApp, id: string) {
  const box = app.layout(`id:${id}`);
  if (!box) throw new Error(`missing layout: ${id}`);
  return box;
}

function expectGridRows(
  app: TestApp,
  gridId: string,
  itemIds: string[],
  columns: number,
) {
  const grid = layoutById(app, gridId);
  const boxes = itemIds.map((id) => layoutById(app, id));
  for (let index = 0; index < boxes.length; index++) {
    const box = boxes[index];
    expect(box.x).toBeGreaterThanOrEqual(grid.x - 1);
    expect(box.x + box.width).toBeLessThanOrEqual(grid.x + grid.width + 1);
    const row = Math.floor(index / columns);
    const column = index % columns;
    const firstInRow = boxes[row * columns];
    expect(Math.abs(box.y - firstInRow.y)).toBeLessThanOrEqual(1.5);
    if (row > 0) {
      expect(box.y).toBeGreaterThan(boxes[(row - 1) * columns].y + 1);
    }
    const firstInColumn = boxes[column];
    expect(Math.abs(box.x - firstInColumn.x)).toBeLessThanOrEqual(1.5);
  }
}

const ACCOUNT_STAT_IDS = [
  "account-stat-adventure-rank-cell",
  "account-stat-active-days-cell",
  "account-stat-achievements-cell",
  "account-stat-friendship-cell",
  "account-stat-abyss-cell",
  "account-stat-theater-cell",
];

const ACCOUNT_METRIC_IDS = [
  "account-metric-mora-card",
  "account-metric-wishes-card",
  "account-metric-characters-card",
  "account-metric-weapons-card",
  "account-metric-artifacts-card",
  "account-metric-low-artifacts-card",
];

test(
  "keeps account statistics and data overview in stable grids across widths",
  async () => {
    const variants = [
      { width: 1040, uid: "123450279", columns: 3 },
      { width: 1920, uid: "123450379", columns: 3 },
      { width: 760, uid: "123450479", columns: 2 },
    ];
    for (const variant of variants) {
      const app = await open("./AccountApp.tsx", {
        clock: {},
        width: variant.width,
        height: 1200,
      });
      await createUid(app, variant.uid);
      await app.waitFor(`当前游戏 UID：${variant.uid}`);
      expectGridRows(
        app,
        "account-stats-row",
        ACCOUNT_STAT_IDS,
        variant.columns,
      );
      expectGridRows(
        app,
        "account-data-overview-grid",
        ACCOUNT_METRIC_IDS,
        variant.columns,
      );
    }
  },
  60000,
);
