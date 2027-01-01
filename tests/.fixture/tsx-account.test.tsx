import { expect, open, test } from "nsh/test";
import { DARK, LIGHT } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;

async function openAccount(app: TestApp) {
  await app.press("id:nav-account");
}

async function openCreateSurface(app: TestApp) {
  await openAccount(app);
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
    }
    return;
  }
  if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
  }
}

async function createUid(app: TestApp, uid: string) {
  await openCreateSurface(app);
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

async function switchUid(app: TestApp, uid: string) {
  await openAccount(app);
  if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
  }
  await app.press(`id:account-switch-uid-${uid}`);
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

async function openReceipts(app: TestApp) {
  if (!app.shows("id:launcher-notification-center")) {
    // Let a closing MotionDialog finish its exit animation before pressing
    // outside the top modal layer.
    await app.wait(200);
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
}

async function closeReceipts(app: TestApp) {
  if (app.shows("id:launcher-notification-center")) {
    await app.wait(500);
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function waitReceipt(app: TestApp, text: string, timeout = 8000) {
  await openReceipts(app);
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(text)),
    { timeout },
  );
  await closeReceipts(app);
}

async function startScan(app: TestApp, scenario = "模拟扫码确认") {
  await app.press(scenario);
  if (app.shows("id:account-empty-scan")) {
    await app.press("id:account-empty-scan");
  } else if (app.shows("id:account-auth-scan")) {
    await app.press("id:account-auth-scan");
  } else {
    if (!app.shows("id:account-rescan")) {
      await app.press("id:account-manage-toggle");
    }
    await app.press("id:account-rescan");
  }
  await app.waitFor("id:account-scan-dialog");
}

async function authorize(app: TestApp, scenario = "模拟扫码确认") {
  await openAccount(app);
  await startScan(app, scenario);
  await app.waitFor("id:authorization-qr");
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 12000 },
  );
  await waitReceipt(app, "米游社授权已保存");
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
  "drives the modal QR scan steps, expiration recovery, cancellation and renewal receipts",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1080, height: 1000 });
    await openAccount(app);
    expect(app.shows("id:account-overview-empty")).toBe(true);
    expect(app.texts()).toContain("尚未保存米哈游账号");
    expect(app.texts()).toContain("仅创建本地 UID 空间");
    expect(app.shows("id:account-uid-switcher-toggle")).toBe(false);

    await app.press("id:account-empty-create");
    await app.type("game-uid", "12345678");
    expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
    await app.clear("game-uid");
    await app.press("id:account-empty-create");

    // Waiting stage: step 0 is current and cancel keeps the empty state.
    await app.press("id:account-empty-scan");
    await app.waitFor("id:account-scan-dialog");
    await app.waitFor("id:authorization-qr");
    expect(app.texts()).toContain("等待扫描：请使用米游社扫码");
    expect(app.texts()).toContain("扫码绑定米哈游账号");
    expect(app.accessibility("id:account-scan-steps-step-0")?.current).toBe("step");
    expect(app.accessibility("id:account-scan-steps-step-1")?.current ?? null).toBe(null);
    expect(app.shows("id:account-empty-scan")).toBe(false);
    await app.press("id:account-scan-cancel");
    await app.waitFor("id:account-scan-dialog", { state: "gone" });
    await waitReceipt(app, "已取消扫码");
    expect(app.texts()).toContain("尚未保存米哈游账号");

    // Escape safely cancels the modal scan and keeps the empty state.
    await app.press("id:account-empty-scan");
    await app.waitFor("id:account-scan-dialog");
    await app.waitFor("id:authorization-qr");
    await app.keyboard.press("escape");
    await app.waitFor("id:account-scan-dialog", { state: "gone" });
    await waitReceipt(app, "已取消扫码");
    expect(app.texts()).toContain("尚未保存米哈游账号");

    // Expired stage keeps step 0 current and refreshes in place.
    await app.press("模拟二维码过期");
    await app.press("id:account-empty-scan");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-expired-overlay");
    expect(app.texts()).toContain("二维码已过期，请刷新二维码");
    expect(app.accessibility("id:account-scan-steps-step-0")?.current).toBe("step");
    expect(app.accessibility("id:account-scan-steps-step-1")?.current ?? null).toBe(null);
    await app.press("id:account-scan-refresh");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-expired-overlay", { state: "gone" });
    await app.press("id:account-scan-cancel");
    await app.waitFor("id:account-scan-dialog", { state: "gone" });
    await waitReceipt(app, "已取消扫码");

    // Scanned stage marks step 1 current and then confirms.
    await app.press("模拟已扫描");
    await app.press("id:account-empty-scan");
    await app.waitFor("id:authorization-qr");
    await app.waitUntil(
      () => app.texts().includes("等待确认：请在米游社确认授权"),
      { timeout: 8000 },
    );
    expect(app.accessibility("id:account-scan-steps-step-1")?.current).toBe("step");
    await app.waitUntil(
      () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
      { timeout: 12000 },
    );
    expect(app.shows("id:account-authorization-card >> text:已验证游戏 UID：123456789")).toBe(false);
    expect(app.shows("id:account-last-sync")).toBe(true);
    await app.waitUntil(() => app.shows("id:community-sign-in-today"), { timeout: 8000 });
    await waitReceipt(app, "米游社授权已保存");

    await app.press("id:account-refresh-profile");
    await waitReceipt(app, "已刷新米游社账号资料");

    if (!app.shows("id:account-rescan")) {
      await app.press("id:account-manage-toggle");
    }
    await app.press("id:account-check-authorization");
    await waitReceipt(app, "账号 10001 授权已失效，请重新扫码");

    await app.press("模拟扫码确认新凭据");
    await app.press("id:account-rescan");
    await app.waitFor("id:account-scan-dialog");
    expect(app.texts()).toContain("续期米游社授权：10001");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
    await waitReceipt(app, "米游社授权已续期");
    if (!app.shows("id:account-check-authorization")) {
      await app.press("id:account-manage-toggle");
    }
    await app.press("id:account-check-authorization");
    await waitReceipt(app, "账号 10001 米游社授权有效");

    await app.press("模拟扫码确认");
    await app.press("id:account-rescan");
    await app.waitUntil(() => app.shows("id:account-scan-dialog"), { timeout: 3000 });
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
    await waitReceipt(app, "米游社授权已续期");
    if (!app.shows("id:account-check-authorization")) {
      await app.press("id:account-manage-toggle");
    }
    await app.press("id:account-check-authorization");
    await waitReceipt(app, "账号 10001 授权已失效，请重新扫码");

    // Phone cancellation keeps the saved account.
    await startScan(app, "模拟手机取消");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 8000 });
    await waitReceipt(app, "已取消扫码");
    expect(app.texts()).toContain("米哈游账号：10001");

    // Network failure and risk rejection stay in place with refresh and cancel.
    await startScan(app, "模拟扫码网络失败");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-expired-overlay", { timeout: 8000 });
    expect(app.texts()).toContain("网络失败：无法连接米哈游服务，请重试");
    await app.press("id:account-scan-refresh");
    await app.waitFor("id:authorization-qr");
    await app.press("id:account-scan-cancel");
    await app.waitFor("id:account-scan-dialog", { state: "gone" });
    await waitReceipt(app, "已取消扫码");

    await app.press("模拟服务风控");
    await startScan(app, "模拟服务风控");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-expired-overlay", { timeout: 8000 });
    expect(app.texts()).toContain("扫码服务拒绝请求：设备或网络环境存在风险（-3503）");
    await app.press("id:account-scan-cancel");
    await app.waitFor("id:account-scan-dialog", { state: "gone" });
    await waitReceipt(app, "已取消扫码");

    // Another account cannot replace the running renewal target.
    await app.press("模拟另一米哈游账号");
    await app.waitUntil(
      () => app.shows("id:account-remove-account"),
      { timeout: 12000 },
    );
    await app.press("模拟扫码确认");
    await app.press("id:account-rescan");
    await app.waitFor("id:authorization-qr");
    await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
    await waitReceipt(app, "扫码账号与待更新账号不一致，请使用原账号重新扫码");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.shows("id:account-authorization-card >> text:已验证游戏 UID：123456789")).toBe(false);
  },
  90000,
);

test(
  "renders mirrored sign-in cards, seven-day grids and four-column tables with reversible switches",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1440, height: 1700 });
    await openAccount(app);
    await app.press("模拟签到已完成但奖励未确认");
    await authorize(app);
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });
    await app.waitUntil(() => app.texts().includes("今日已签到"), { timeout: 8000 });
    expect(app.texts()).toContain("米游社社区 · 米游币奖励");
    expect(app.texts()).toContain("已签到 · 领取待确认");
    expect(app.texts()).toContain("原神 · 天空岛（国服官服）");
    expect(app.texts()).toContain("本月已签 12 天");
    expect(app.texts()).toContain("原石 × 20");
    expect(app.texts()).toContain("近 7 日已签 1 天");
    expect(app.texts()).toContain("满好感 26");
    expect(app.texts()).not.toContain("自动签到策略");

    const communityCard = layoutById(app, "community-sign-in-today");
    const gameCard = layoutById(app, "game-sign-in-card");
    expect(Math.abs(communityCard.y - gameCard.y)).toBeLessThanOrEqual(1.5);
    expect(communityCard.x).toBeLessThan(gameCard.x);
    expect(Math.abs(communityCard.width - gameCard.width)).toBeLessThanOrEqual(1.5);

    await openCommunityCalendar(app);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:今日")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:已签到")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:领取待确认")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-01 >> text:未检查")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-01 >> text:未知")).toBe(true);
    expect(app.texts()).not.toContain("0 米游币");

    await openGameHistory(app);
    expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:今日")).toBe(true);
    expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:已签到")).toBe(true);
    expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:原石 × 20")).toBe(true);
    expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:本月 12 天")).toBe(true);
    expect(app.shows("id:game-sign-in-day-1970-01-01 >> text:未检查")).toBe(true);
    expect(app.shows("id:game-sign-in-day-1970-01-01 >> text:—")).toBe(true);
    expect(app.texts()).not.toContain("游戏角色");

    await app.press("模拟签到状态已确认领取");
    await app.press("id:community-sign-in-action");
    await app.waitUntil(() => app.texts().includes("已领取 · 30 米游币"), { timeout: 8000 });
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:30 米游币")).toBe(true);
    expect(app.shows("id:community-sign-in-action")).toBe(false);

    await app.waitUntil(() => app.shows("id:nav-account >> text:已签到"), { timeout: 8000 });
    expect(app.shows("id:nav-account >> text:UID 123456789")).toBe(true);
    expect(app.shows("id:nav-account >> text:望月旅人")).toBe(true);

    expect(app.shows("id:game-sign-in-auto-switch")).toBe(true);
    await app.press("id:game-sign-in-auto-switch");
    await app.waitFor("id:game-sign-in-card-auto-row >> text:已关闭");
    await app.press("模拟签到跨日");
    await app.waitFor("id:game-sign-in-day-1970-01-03 >> text:今日");
    await app.waitUntil(() => app.texts().includes("签到请求次数：3"), { timeout: 8000 });
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });
    expect(app.texts()).toContain("游戏签到请求次数：1");
    await app.waitFor("id:game-sign-in-action >> text:立即游戏签到");
    await app.press("id:game-sign-in-action");
    await app.waitFor("游戏签到请求次数：2");
    await app.waitUntil(() =>
      app.shows("id:game-sign-in-day-1970-01-03 >> text:原石 × 20"),
      { timeout: 8000 },
    );
    expect(app.shows("id:game-sign-in-day-1970-01-03 >> text:已签到")).toBe(true);

    if (!app.shows("id:account-remove-account")) {
      await app.press("id:account-manage-toggle");
    }
    await app.press("id:account-remove-account");
    expect(app.shows("id:account-removal-dialog")).toBe(true);
    expect(app.texts()).toContain("移除米哈游账号 10001？");
    await app.press("account-removal-confirm");
    await waitReceipt(app, "已移除米游社授权，游戏记录已保留。");
    expect(app.shows("id:game-sign-in-card")).toBe(false);
    expect(app.texts()).toContain("尚未保存米哈游账号");
    await app.waitUntil(() => app.shows("id:nav-account >> text:未授权"), { timeout: 8000 });
  },
  90000,
);

test(
  "keeps explicit failed days, retries manually and leaves one renewal path when authorization expires",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1080, height: 1000 });
    await authorize(app);
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });

    await app.press("模拟签到需要人工验证");
    await app.press("模拟签到跨日");
    await app.waitUntil(
      () => app.texts().includes("社区签到：失败，请在米游社完成安全验证后重试"),
      { timeout: 8000 },
    );
    expect(
      app.shows(
        "id:community-sign-in-today-failure-detail-row >> text:服务代码 5003 · 请完成安全验证 · 2026-12-31 15:56:28",
      ),
    ).toBe(true);
    expect(app.texts()).toContain("重试社区签到");
    await openCommunityCalendar(app);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:失败")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:未领取")).toBe(true);
    expect(app.texts()).not.toContain("0 米游币");
    await app.press("模拟当天签到尚未完成");
    await app.press("id:community-sign-in-action");
    await app.waitUntil(() => app.texts().includes("社区签到：成功"), { timeout: 8000 });
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-03 >> text:30 米游币")).toBe(true);

    await app.press("模拟签到授权失效");
    await app.press("模拟签到跨日");
    await app.waitUntil(
      () =>
        app.texts().includes("社区签到：失败，签到授权已失效，请重新扫码续期"),
      { timeout: 8000 },
    );
    expect(
      app.shows(
        "id:community-sign-in-today-failure-detail-row >> text:服务代码 -100 · 请先登录 · 2026-12-31 15:56:28",
      ),
    ).toBe(true);
    expect(app.shows("id:account-renewal-banner")).toBe(true);
    expect(app.texts().filter((text) => text === "重新扫码续期").length).toBe(1);
    expect(app.shows("id:account-refresh-profile")).toBe(false);
    expect(app.shows("id:community-sign-in-rescan")).toBe(false);
    expect(app.shows("id:game-sign-in-rescan")).toBe(false);
    expect(app.shows("id:account-authorization-status >> text:需续期")).toBe(true);
    expect(
      app.viewStyle("id:account-authorization-status")?.backgroundColor?.toLowerCase(),
    ).toBe(`${LIGHT.warningBg}ff`.toLowerCase());
    expect(app.texts()).not.toContain("重试社区签到");
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:失败")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:未领取")).toBe(true);

    await app.press("模拟当天签到尚未完成");
    await app.press("模拟扫码确认新凭据");
    await app.press("id:account-renewal-action");
    await app.waitFor("id:account-scan-dialog");
    expect(app.texts()).toContain("续期米游社授权：10001");
    await app.waitFor("id:authorization-qr");
    await app.waitUntil(
      () => app.texts().includes("社区签到：成功"),
      { timeout: 12000 },
    );
    await waitReceipt(app, "米游社授权已续期");
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:已领取")).toBe(true);
    expect(app.shows("id:community-sign-in-day-1970-01-04 >> text:30 米游币")).toBe(true);
  },
  90000,
);

test(
  "creates, switches, clears history and removes local UID spaces from the header dropdown",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1080, height: 1000 });
    await openAccount(app);
    await app.press("id:account-empty-create");
    await app.type("game-uid", "12345678");
    expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
    await app.clear("game-uid");
    await app.type("game-uid", "123456789");
    await app.press("id:account-create-uid");
    await app.waitFor("id:account-active-uid >> text:UID 123456789");
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.wait(300);
    await app.keyboard.press("escape");
    await app.waitFor("id:account-spaces-panel", { state: "gone" });
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.type("game-uid", "9876543210");
    await app.press("id:account-create-uid");
    await app.waitFor("id:account-active-uid >> text:UID 9876543210");
    expect(app.texts()).toContain("管理 UID 空间（2）");

    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    expect(app.shows("id:account-switch-uid-123456789 >> text:UID 123456789")).toBe(true);
    expect(app.shows("id:account-switch-uid-123456789 >> text:0 份快照")).toBe(true);
    await app.press("id:account-switch-uid-123456789");
    await app.waitFor("id:account-active-uid >> text:UID 123456789");
    expect(app.shows("id:account-spaces-panel")).toBe(false);

    await authorize(app);
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.shows("id:account-authorization-card >> text:已验证游戏 UID：123456789")).toBe(false);
    await app.waitUntil(
      () => app.texts().includes("望月旅人"),
      { timeout: 8000 },
    );
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    expect(app.shows("id:account-uid-row-123456789 >> text:望月旅人 · 天空岛 · 0 份快照")).toBe(true);

    await app.press("id:account-clear-history-uid-123456789");
    expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
    expect(app.texts()).toContain("清除记录");
    expect(app.texts()).toContain("删除 UID 123456789 的历史记录？");
    expect(app.texts()).toContain(
      "将清除 UID 123456789 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。",
    );
    await app.press("id:profile-history-delete-cancel");
    expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.press("id:account-clear-history-uid-123456789");
    await app.press("profile-history-delete-confirm");
    await waitReceipt(app, "已清除 UID 123456789 的本机历史记录");

    await app.press("id:nav-profile");
    expect(app.texts()).toContain("UID 123456789");
    await openAccount(app);
    if (!app.shows("id:account-remove-account")) {
      await app.press("id:account-manage-toggle");
      await app.waitFor("id:account-remove-account");
    }
    await app.press("id:account-remove-account");
    await app.press("account-removal-confirm");
    await waitReceipt(app, "已移除米游社授权，游戏记录已保留。");
    expect(app.texts()).toContain("尚未保存米哈游账号");
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    expect(app.shows("id:account-switch-uid-9876543210 >> text:UID 9876543210")).toBe(true);
    await app.press("id:account-switch-uid-9876543210");
    await app.waitFor("id:account-active-uid >> text:UID 9876543210");
  },
  60000,
);

test(
  "removes UID spaces after destructive confirmation while preserving other spaces and authorization",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1080, height: 1000 });
    await createUid(app, "123456789");
    await createUid(app, "9876543210");
    await authorize(app);
    expect(app.texts()).toContain("米哈游账号：10001");

    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.press("id:account-remove-uid-9876543210");
    expect(app.shows("id:account-uid-space-delete-dialog")).toBe(true);
    expect(app.texts()).toContain("移除 UID 9876543210 的数据空间？");
    expect(app.texts()).toContain(
      "将永久删除 UID 9876543210 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。当前游戏 UID 将切换到剩余 UID 或清空选择。",
    );
    await app.press("account-uid-space-delete-cancel");
    expect(app.shows("id:account-uid-space-delete-dialog")).toBe(false);
    expect(app.texts()).not.toContain("已移除 UID 9876543210 的数据空间");
    expect(app.shows("id:account-active-uid >> text:UID 9876543210")).toBe(true);

    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.press("id:account-remove-uid-9876543210");
    await app.press("account-uid-space-delete-confirm");
    await waitReceipt(app, "已移除 UID 9876543210 的数据空间");
    expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    expect(app.shows("id:account-switch-uid-9876543210")).toBe(false);
    expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.shows("id:account-authorization-card >> text:已验证游戏 UID：123456789")).toBe(false);

    await app.press("id:account-remove-uid-123456789");
    expect(app.texts()).toContain(
      "将永久删除 UID 123456789 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。当前游戏 UID 将切换到剩余 UID 或清空选择。",
    );
    await app.press("account-uid-space-delete-confirm");
    await waitReceipt(app, "已移除 UID 123456789 的数据空间");
    expect(app.shows("id:account-uid-switcher-toggle >> text:管理 UID 空间（0）")).toBe(true);
    expect(app.texts()).toContain("米哈游账号：10001");

    await app.press("id:nav-profile");
    expect(app.texts()).toContain("尚未选择游戏 UID");
    await openAccount(app);
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.type("game-uid", "123456789");
    await app.press("id:account-create-uid");
    await app.waitFor("id:account-active-uid >> text:UID 123456789");
    expect(app.texts()).toContain("米哈游账号：10001");
    expect(app.texts()).not.toContain("9876543210");
  },
  60000,
);

test(
  "masks and copies the true UID, shows dropdown metadata and preserves auto community switch across restarts",
  async () => {
    const app = await open("./App.tsx", {
      clock: {},
      width: 1080,
      height: 1000,
      clipboard: null,
    });
    await openAccount(app);
    await app.press("id:account-empty-create");
    await app.type("game-uid", "123456789");
    await app.press("id:account-create-uid");
    await app.waitFor("id:account-active-uid >> text:UID 123456789");
    expect(app.shows("id:account-stats-row")).toBe(false);
    await authorize(app);
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });
    await app.waitUntil(() => app.texts().some((line) => line.includes("上次同步")), { timeout: 8000 });

    const copy = app.layout("id:account-uid-copy");
    if (!copy) throw new Error("copy button layout missing");
    expect(Math.round(copy.width)).toBe(28);
    expect(Math.round(copy.height)).toBe(28);
    await app.press("id:account-uid-mask-toggle");
    await app.waitFor("id:account-active-uid >> text:UID 12*****89");
    await app.press("id:account-uid-copy");
    await app.waitUntil(() => app.clipboard() === "123456789", { timeout: 3000 });
    expect(app.texts()).toContain("已复制 UID");
    expect(app.accessibility("id:account-uid-copy")?.name).toBe("已复制 UID");
    await app.wait(1600);
    expect(app.accessibility("id:account-uid-copy")?.name).toBe("复制 UID");

    expect(app.shows("id:community-sign-in-today-auto-row >> text:已开启")).toBe(true);
    await app.press("id:community-sign-in-auto-switch");
    await app.waitFor("id:community-sign-in-today-auto-row >> text:已关闭");
    await app.press("重新打开启动器");
    await openAccount(app);
    await app.waitFor("id:community-sign-in-today");
    expect(app.shows("id:community-sign-in-today-auto-row >> text:已关闭")).toBe(true);
    expect(app.texts()).toContain("签到请求次数：1");
    await app.waitFor("id:community-sign-in-action >> text:立即社区签到");
    await app.press("id:community-sign-in-action");
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });
    await app.waitFor("签到请求次数：2");
  },
  60000,
);

test(
  "keeps account statistics and six ordered data metrics in stable grids across widths",
  async () => {
    const variants = [
      { width: 1040, uid: "123450279", columns: 3 },
      { width: 1920, uid: "123450379", columns: 6 },
      { width: 760, uid: "123450479", columns: 2 },
    ];
    const statIds = [
      "account-stat-adventure-rank-cell",
      "account-stat-active-days-cell",
      "account-stat-achievements-cell",
      "account-stat-friendship-cell",
      "account-stat-abyss-cell",
      "account-stat-theater-cell",
    ];
    const metricIds = [
      "account-metric-primogem-card",
      "account-metric-mora-card",
      "account-metric-wishes-card",
      "account-metric-characters-card",
      "account-metric-weapons-card",
      "account-metric-artifacts-card",
    ];
    for (const variant of variants) {
      const app = await open("./App.tsx", {
        clock: {},
        width: variant.width,
        height: 1280,
      });
      await openAccount(app);
      await createUid(app, variant.uid);
      const shell = layoutById(app, "launcher-page-shell");
      expect(shell.width).toBeLessThanOrEqual(1440.5);
      expect(app.shows("id:account-stats-row")).toBe(false);
      expect(app.shows("id:account-data-overview-grid")).toBe(true);
      expect(app.shows("id:account-metric-low-artifacts-card")).toBe(false);
      expect(app.texts()).toContain("原石");
      expect(app.texts()).toContain("摩拉");
      expect(app.texts()).not.toContain("暂无快照");
      expect(app.texts()).not.toContain("需 2 份快照");
      expect(app.texts().join("\n")).not.toContain("4 星 / 3 星圣遗物");
      expectDataGrid(app, "account-data-overview-grid", metricIds, variant.columns);
      const firstRow = metricIds.slice(0, Math.min(3, variant.columns)).map((id) => layoutById(app, id));
      for (let index = 1; index < firstRow.length; index++) {
        expect(firstRow[index - 1].x).toBeLessThan(firstRow[index].x);
      }

      await authorize(app);
      await app.waitFor("id:account-stats-row");
      expect(app.texts()).not.toContain("暂无快照");
      expectGridRows(
        app,
        "account-stats-row",
        statIds,
        variant.columns,
      );
      expectDataGrid(app, "account-data-overview-grid", metricIds, variant.columns);
    }
  },
  90000,
);

function layoutById(app: TestApp, id: string) {
  const box = app.layout(`id:${id}`);
  if (!box) throw new Error(`missing layout: ${id}`);
  return box;
}

function expectDataGrid(app: TestApp, gridId: string, itemIds: string[], columns: number) {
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

function expectGridRows(app: TestApp, gridId: string, itemIds: string[], columns: number) {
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

test(
  "uses restrained completed and dashed unchecked day cells and marks selection with the outer ring only",
  async () => {
    const app = await open("./App.tsx", {
      clock: {},
      width: 1080,
      height: 1000,
      colorScheme: "light",
    });
    await authorize(app);
    await app.waitUntil(() => app.texts().includes("社区签到：已签到"), { timeout: 8000 });
    const completed = app.viewStyle("id:community-sign-in-cell-1970-01-02");
    expect(completed?.backgroundColor?.toLowerCase()).toBe(
      `${LIGHT.card.toLowerCase()}ff`,
    );
    expect(completed?.borderColors?.[0]?.toLowerCase()).toBe(
      `${LIGHT.border.toLowerCase()}ff`,
    );
    const unchecked = app.viewStyle("id:community-sign-in-cell-1970-01-01");
    expect(unchecked?.backgroundColor?.toLowerCase()).toBe(
      `${LIGHT.subtleCellBg.toLowerCase()}ff`,
    );
    expect(unchecked?.borderColors?.[0]?.toLowerCase()).toBe(
      `${LIGHT.border.toLowerCase()}ff`,
    );
    expect(app.accessibility("id:community-sign-in-cell-1970-01-02")?.selected).toBe(true);
    await app.press("id:community-sign-in-cell-1970-01-01");
    await app.waitFor("id:community-sign-in-calendar");
    expect(app.accessibility("id:community-sign-in-cell-1970-01-01")?.selected).toBe(true);
    const selectedUnchecked = app.viewStyle("id:community-sign-in-cell-1970-01-01");
    expect(selectedUnchecked?.backgroundColor?.toLowerCase()).toBe(
      `${LIGHT.subtleCellBg.toLowerCase()}ff`,
    );
  },
  60000,
);

test(
  "keeps the local UID create form inline with the design label, input and button alignment",
  async () => {
    const app = await open("./App.tsx", {
      clock: {},
      width: 1080,
      height: 1000,
      colorScheme: "light",
    });
    await openAccount(app);
    await app.press("id:account-empty-create");
    await app.waitFor("id:game-uid");

    expect(app.shows("id:game-uid-label >> text:新建本地 UID")).toBe(true);
    expect(app.shows("id:game-uid-field >> label:新建本地 UID")).toBe(true);
    const field = layoutById(app, "game-uid-field");
    const label = layoutById(app, "game-uid-label");
    const shell = layoutById(app, "game-uid-shell");
    const create = layoutById(app, "account-create-uid");
    const labelStyle = app.spanStyle("id:game-uid-label >> text:新建本地 UID");
    const shellStyle = app.viewStyle("id:game-uid-shell");
    const labelCenter = label.y + label.height / 2;
    const shellCenter = shell.y + shell.height / 2;
    expect(Math.abs(labelCenter - shellCenter)).toBeLessThanOrEqual(1.5);
    expect(Math.abs(label.x - field.x)).toBeLessThanOrEqual(1);
    expect(Math.abs(shell.x - (label.x + label.width) - 6)).toBeLessThanOrEqual(1.5);
    expect(shell.x + shell.width).toBeLessThanOrEqual(field.x + field.width + 0.5);
    expect(Math.abs(create.y + create.height / 2 - shellCenter)).toBeLessThanOrEqual(1.5);
    expect(create.x).toBeGreaterThanOrEqual(shell.x + shell.width + 6);

    // Shared InlineField label typography and the design's 36px bordered input.
    expect(labelStyle.fontSize).toBe(12);
    expect(labelStyle.fontWeight).toBe(500);
    expect(labelStyle.color.toLowerCase()).toBe(`${LIGHT.mutedInk.toLowerCase()}ff`);
    expect(shell.height).toBe(36);
    expect(shellStyle?.backgroundColor?.toLowerCase()).toBe(`${LIGHT.card.toLowerCase()}ff`);
    expect(shellStyle?.borderColors?.[0]?.toLowerCase()).toBe(
      `${LIGHT.border.toLowerCase()}ff`,
    );
    expect(shellStyle?.cornerRadii?.every((radius) => radius === 6)).toBe(true);
    expect(create.height).toBe(36);
    expect(app.enabled("id:account-create-uid")).toBe(false);

    // Validation copy and behavior stay unchanged; the error sits below the
    // inline row and creating a valid UID still selects its data space.
    await app.type("game-uid", "12345678");
    await app.waitFor("id:game-uid-error");
    expect(app.texts()).toContain("请输入 9 或 10 位有效游戏 UID");
    const error = layoutById(app, "game-uid-error");
    expect(error.y).toBeGreaterThanOrEqual(shell.y + shell.height);
    expect(app.shows("id:game-uid-clear")).toBe(true);
    await app.clear("game-uid");
    await app.type("game-uid", "123456789");
    expect(app.enabled("id:account-create-uid")).toBe(true);
    await app.press("id:account-create-uid");
    await app.waitUntil(() =>
      app.shows("id:account-active-uid >> text:UID 123456789"),
    );

    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.setColorScheme("dark");
    await app.wait(120);
    expect(
      app.spanStyle("id:game-uid-label >> text:新建本地 UID").color.toLowerCase(),
    ).toBe(`${DARK.mutedInk.toLowerCase()}ff`);
    expect(
      app.viewStyle("id:game-uid-shell")?.backgroundColor?.toLowerCase(),
    ).toBe(`${DARK.card.toLowerCase()}ff`);
  },
  60000,
);

test(
  "routes authorization, refresh, sign-in and UID space receipts into the notification center",
  async () => {
    const app = await open("./App.tsx", { clock: {}, width: 1080, height: 1000 });
    await openAccount(app);
    await authorize(app);
    await openReceipts(app);
    await app.waitFor("id:notification-account-message");
    await app.waitFor("id:notification-account-community");
    await app.waitFor("id:notification-account-game");
    await closeReceipts(app);

    await app.press("id:account-refresh-profile");
    await openReceipts(app);
    await app.waitFor("id:notification-account-refresh");
    await app.waitUntil(() =>
      app.texts().some((line) => line.includes("已刷新米游社账号资料")),
    );
    await closeReceipts(app);

    if (!app.shows("id:account-check-authorization")) {
      await app.press("id:account-manage-toggle");
      await app.waitFor("id:account-check-authorization");
    }
    await app.press("id:account-check-authorization");
    await openReceipts(app);
    await app.waitFor("id:notification-account-message");
    await app.waitUntil(() =>
      app.texts().some((line) => line.includes("账号 10001 授权已失效，请重新扫码")),
    );
    await closeReceipts(app);

    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
    await app.type("game-uid", "987654321");
    await app.press("id:account-create-uid");
    await app.waitFor("id:account-active-uid >> text:UID 987654321");
    await openReceipts(app);
    await app.waitFor("id:notification-account-space");
    await app.waitUntil(() =>
      app.texts().some((line) => line.includes("已打开 UID 987654321 的数据空间")),
    );
    await closeReceipts(app);
  },
  90000,
);
