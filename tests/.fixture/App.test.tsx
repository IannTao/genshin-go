import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../ui/design/tokens";

type TestApp = Awaited<ReturnType<typeof open>>;
type AccessibilityNode = NonNullable<ReturnType<TestApp["accessibility"]>>;

function accessibilityNodes(node: AccessibilityNode | null): AccessibilityNode[] {
  if (!node) return [];
  return [node, ...node.children.flatMap(accessibilityNodes)];
}

function findAccessibilityNode(
  app: TestApp,
  role: string,
  name: string,
): AccessibilityNode | undefined {
  return accessibilityNodes(app.accessibility()).find(
    (node) => node.role === role && node.name === name,
  );
}

async function openNotificationCenter(app: TestApp) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
  }
  await app.waitFor("id:launcher-notification-center");
}

async function closeNotificationCenter(app: TestApp) {
  if (app.shows("id:launcher-notification-center")) {
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function dismissLaunchToast(app: TestApp) {
  for (let attempt = 0; attempt < 4; attempt += 1) {
    if (app.shows("id:home-launch-toast-dismiss")) {
      await app.press("id:home-launch-toast-dismiss");
      return;
    }
    await app.wait(20);
  }
}

async function waitReceipt(
  app: Awaited<ReturnType<typeof open>>,
  text: string,
  timeout = 8000,
) {
  await openNotificationCenter(app);
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(text)),
    { timeout },
  );
  await closeNotificationCenter(app);
}

async function waitCommunityRequests(
  app: Awaited<ReturnType<typeof open>>,
  count: number,
  timeout = 8000,
) {
  await app.waitUntil(
    () => app.texts().includes(`签到请求次数：${count}`),
    { timeout },
  );
}

async function waitGameRequests(
  app: Awaited<ReturnType<typeof open>>,
  count: number,
  timeout = 8000,
) {
  await app.waitUntil(
    () => app.texts().includes(`游戏签到请求次数：${count}`),
    { timeout },
  );
}

async function expectCommunityDay(
  app: Awaited<ReturnType<typeof open>>,
  date: string,
  status: string,
  reward?: string,
) {
  await openCommunityCalendar(app);
  const row = `id:community-sign-in-day-${date}`;
  expect(app.shows(row)).toBe(true);
  expect(app.shows(`${row} >> text:${date}`)).toBe(true);
  expect(app.shows(`${row} >> text:${status}`)).toBe(true);
  if (reward) {
    expect(app.shows(`${row} >> text:${reward}`)).toBe(true);
  }
}

async function openCommunityCalendar(app: Awaited<ReturnType<typeof open>>) {
  if (!app.shows("id:community-sign-in-calendar")) {
    if (!app.shows("id:community-sign-in-calendar-toggle")) {
      await app.waitFor("id:community-sign-in-calendar-toggle", { timeout: 8000 });
    }
    await app.press("id:community-sign-in-calendar-toggle");
  }
}

async function openGameSignInHistory(app: Awaited<ReturnType<typeof open>>) {
  if (!app.shows("id:game-sign-in-history")) {
    if (!app.shows("id:game-sign-in-history-toggle")) {
      await app.waitFor("id:game-sign-in-history-toggle", { timeout: 8000 });
    }
    await app.press("id:game-sign-in-history-toggle");
  }
}

async function expectGameDay(
  app: Awaited<ReturnType<typeof open>>,
  date: string,
  status: string,
  reward?: string,
  month?: string,
) {
  await openGameSignInHistory(app);
  const row = `id:game-sign-in-day-${date}`;
  await app.waitUntil(() => app.shows(`${row} >> text:${date}`), { timeout: 8000 });
  await app.waitUntil(() => app.shows(`${row} >> text:${status}`), { timeout: 8000 });
  if (reward) {
    expect(app.shows(`${row} >> text:${reward}`)).toBe(true);
  }
  if (month) {
    expect(app.shows(`${row} >> text:${month}`)).toBe(true);
  }
}

async function setGameSignInMode(
  app: Awaited<ReturnType<typeof open>>,
  label: string,
) {
  await app.press("id:fixture-game-sign-in-controls");
  await app.press(label);
  await app.press("id:fixture-game-sign-in-controls");
}

async function openAccount(app: Awaited<ReturnType<typeof open>>) {
  await app.press("id:nav-account");
}

async function closeAccountSpaces(app: Awaited<ReturnType<typeof open>>) {
  if (app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel", { state: "gone" });
  }
}

async function openAccountSpaces(app: Awaited<ReturnType<typeof open>>) {
  await openAccount(app);
  if (app.shows("id:account-overview-empty")) {
    if (!app.shows("id:game-uid")) {
      await app.press("id:account-empty-create");
      await app.waitFor("id:game-uid");
    }
    return;
  }
  if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
  }
}

async function createUidSpace(
  app: Awaited<ReturnType<typeof open>>,
  uid: string,
) {
  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(
    () => app.shows(`id:account-active-uid >> text:UID ${uid}`),
    { timeout: 8000 },
  );
}

async function switchUidSpace(
  app: Awaited<ReturnType<typeof open>>,
  uid: string,
) {
  await openAccountSpaces(app);
  await app.press(`id:account-switch-uid-${uid}`);
  await app.waitUntil(
    () => app.shows(`id:account-active-uid >> text:UID ${uid}`),
    { timeout: 8000 },
  );
  await app.waitFor("id:account-spaces-panel", { state: "gone" });
}

async function openAccountRescan(app: Awaited<ReturnType<typeof open>>) {
  if (!app.shows("id:account-rescan")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-rescan");
  }
  await app.press("id:account-rescan");
  await app.waitFor("id:account-scan-dialog");
}

async function startScan(
  app: Awaited<ReturnType<typeof open>>,
  scenario?: string,
) {
  if (scenario) {
    await app.press(scenario);
  }
  if (app.shows("id:account-empty-scan")) {
    await app.press("id:account-empty-scan");
  } else if (app.shows("id:account-auth-scan")) {
    await app.press("id:account-auth-scan");
  } else if (app.shows("id:account-renewal-action")) {
    await app.press("id:account-renewal-action");
  } else {
    await openAccountRescan(app);
    return;
  }
  await app.waitFor("id:account-scan-dialog");
}

async function scanToAccount(
  app: Awaited<ReturnType<typeof open>>,
  scenario = "模拟扫码确认",
  accountId = "10001",
) {
  await openAccount(app);
  await startScan(app, scenario);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitUntil(
    () => app.shows(`id:account-authorization-card >> text:米哈游账号：${accountId}`),
    { timeout: 12000 },
  );
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
}

async function authorize(
  app: Awaited<ReturnType<typeof open>>,
  scenario = "模拟扫码确认",
  accountId = "10001",
) {
  await scanToAccount(app, scenario, accountId);
  await waitReceipt(app, "米游社授权已保存", 12000);
}

test("navigates launcher pages and launches from a reopened home without authorization", async () => {
  const app = await open(".", { width: 1040, height: 720 });
  expect(app.shows("id:home-preset-badge")).toBe(true);
  expect(app.shows("id:home-preset-badge >> text:注入未开启")).toBe(true);
  expect(app.shows("id:home-preset-auto-wear-state")).toBe(true);
  expect(app.texts()).not.toContain("原神启动器");
  expect(app.texts()).not.toContain("启动游戏");
  expect(app.texts()).toContain("选择：C:/原神");
  expect(app.texts()).toContain("选择：D:/原神");
  await app.press("选择：D:/原神");
  expect(app.texts()).not.toContain("启动游戏");
  await app.press("确认保存目录");
  expect(app.texts()).toContain("启动游戏");
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("前往账号管理");
  expect(app.texts()).not.toContain("选择游戏目录");
  await app.press("id:nav-account");
  expect(app.texts()).toContain("尚未保存米哈游账号");
  expect(app.shows("id:account-overview-empty")).toBe(true);
  expect(app.shows("id:account-spaces-panel")).toBe(false);
  expect(app.shows("id:account-uid-switcher-toggle")).toBe(false);
  await app.press("id:account-empty-create");
  await app.waitFor("id:game-uid");
  expect(app.shows("id:account-create-uid")).toBe(true);
  await app.press("首页");
  expect(app.texts()).toContain("启动游戏");

  await app.press("重新打开启动器");
  await app.setViewport(480, 640);
  expect(app.texts()).not.toContain("默认目录已载入");
  await app.press("启动游戏");
  await app.waitFor("id:home-launch-toast");
  expect(app.texts()).toContain("进度已收纳至通知中心");
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes("请求启动：D:/原神")),
  );
});

test("shows the account summary, today's sign-in and the reward calendar on the account page", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟当天签到尚未完成");
  await scanToAccount(app);
  await app.waitFor("社区签到：待处理", { timeout: 8000 });
  await app.waitFor("社区签到：成功", { timeout: 8000 });
  await waitReceipt(app, "米游社授权已保存", 12000);
  const expected = [
    "米哈游账号：10001",
    "更多管理",
    "社区签到：成功",
  ];
  expect(app.texts().filter(text => expected.includes(text))).toEqual(expected);
  expect(app.shows("id:account-manage-toggle >> text:更多管理")).toBe(true);
  expect(app.shows("id:community-sign-in-calendar")).toBe(false);
  await expectCommunityDay(app, "1970-01-02", "已领取", "30 米游币");
  expect(app.texts()).not.toContain("重试社区签到");
});

test("automatically checks community sign-in for the saved account when reopening", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  expect(app.texts()).toContain("签到请求次数：0");
  await scanToAccount(app);
  await app.waitFor("社区签到：待处理", { timeout: 8000 });
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await waitReceipt(app, "米游社授权已保存", 12000);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitFor("社区签到：待处理", { timeout: 8000 });
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  expect(app.texts()).toContain("米哈游账号：10001");
  expect(app.texts()).not.toContain("重试社区签到");
});

test("checks community sign-in again after a new day and a same-day resume", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await app.press("模拟休眠恢复");
  await waitCommunityRequests(app, 2);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await createUidSpace(app, "987654321");
  await app.press("模拟签到网络失败");
  await app.press("模拟签到跨日");
  await waitCommunityRequests(app, 3);
  await openAccount(app);
  await app.waitFor("社区签到：失败，无法连接米游社", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-03", "失败", "未领取");
  await expectCommunityDay(app, "1970-01-02", "已领取", "30 米游币");
  expect(
    app.shows("id:community-sign-in-day-1970-01-03 >> text:已领取"),
  ).toBe(false);
  await app.press("模拟当天签到尚未完成");
  await app.press("模拟休眠恢复");
  await app.waitFor("社区签到：成功", { timeout: 8000 });
  expect(app.texts()).toContain("米哈游账号：10001");
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 987654321");
  await openAccount(app);
  await app.press("模拟签到网络失败");
  await app.press("模拟休眠恢复");
  await waitCommunityRequests(app, 5);
  await app.wait(2000);
  expect(app.texts()).toContain("社区签到：成功");
  expect(app.texts()).not.toContain("重试社区签到");
});

test("bounds community sign-in timeout retries and lets the user retry unfinished sign-in", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到超时");
  await scanToAccount(app);
  await app.waitFor("社区签到：待处理", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-02", "待处理", "未知");
  await app.wait(7000);
  const recovery = [
    "更多管理",
    "社区签到：失败，网络超时，请重试",
    "重试社区签到",
  ];
  expect(app.texts().filter(text => recovery.includes(text))).toEqual(recovery);
  await expectCommunityDay(app, "1970-01-02", "失败", "未领取");
  expect(app.texts()).toContain("签到请求次数：3");
  await app.press("模拟当天签到尚未完成");
  await app.press("id:community-sign-in-action");
  await app.waitFor("社区签到：成功", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-02", "已领取", "30 米游币");
  expect(app.texts()).toContain("签到请求次数：4");
  expect(app.texts()).not.toContain("重试社区签到");
});

test("keeps the reward unconfirmed when only community sign-in is confirmed", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到已完成但奖励未确认");
  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-02", "已签到", "领取待确认");
  expect(
    app.shows("id:community-sign-in-day-1970-01-02 >> text:已领取"),
  ).toBe(false);
  expect(app.texts()).not.toContain("重试社区签到");
  await createUidSpace(app, "987654321");
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  await app.wait(2000);
  await openAccount(app);
  await openCommunityCalendar(app);
  const pending = [
    "米哈游账号：10001",
    "更多管理",
    "检查奖励领取",
  ];
  expect(app.texts().filter(text => pending.includes(text))).toEqual(pending);
  await expectCommunityDay(app, "1970-01-02", "已签到", "领取待确认");
  expect(app.texts()).toContain("签到请求次数：1");
  await app.press("模拟当天签到尚未完成");
  await app.press("id:community-sign-in-action");
  await waitCommunityRequests(app, 2);
  await app.waitUntil(() =>
    app.shows("id:community-sign-in-action >> text:检查奖励领取"),
    { timeout: 8000 },
  );
  await expectCommunityDay(app, "1970-01-02", "已签到", "领取待确认");
  await app.press("模拟签到状态已确认领取");
  await app.press("id:community-sign-in-action");
  await app.waitFor("已领取 · 30 米游币", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-02", "已领取", "30 米游币");
  expect(app.texts()).not.toContain("检查奖励领取");
});

test("shows an explicit unknown reward when the mission definition omits the amount", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到奖励数量缺失");
  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-02", "已领取", "未知");
  expect(app.texts()).toContain("已领取 · 奖励数量未知");
  expect(app.texts()).toContain("检查奖励领取");
  expect(app.texts()).not.toContain("0 米游币");
});

test("does not carry a verification retry into the next day's blocked sign-in", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到已完成但奖励未确认");
  await authorize(app);
  await app.waitFor("已签到 · 领取待确认", { timeout: 8000 });
  await app.press("模拟签到需要人工验证");
  await app.press("id:community-sign-in-action");
  await app.waitFor("社区签到：失败，请在米游社完成安全验证后重试", {
    timeout: 8000,
  });
  expect(app.texts()).toContain("服务代码 5003 · 请完成安全验证 · 2026-12-31 15:56:28");
  expect(app.texts()).not.toContain("检查奖励领取");

  await app.press("模拟当天签到尚未完成");
  await app.press("id:community-sign-in-action");
  await app.press("模拟签到跨日");
  await app.wait(4000);
  await openCommunityCalendar(app);
  await app.waitUntil(() =>
    app.shows("id:community-sign-in-day-1970-01-02 >> text:已签到"),
  );
  await expectCommunityDay(app, "1970-01-02", "已签到", "领取待确认");
  expect(app.texts()).toContain("签到请求次数：2");
});

test("waits for the user when community sign-in requires verification or a new scan", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到需要人工验证");
  await scanToAccount(app);
  await waitCommunityRequests(app, 1);
  await app.waitFor("社区签到：失败，请在米游社完成安全验证后重试", {
    timeout: 8000,
  });
  await app.press("模拟签到跨日");
  await app.waitFor("社区签到：失败，请在米游社完成安全验证后重试");
  await app.press("模拟休眠恢复");
  await app.press("模拟签到跨日");
  await app.wait(4000);
  expect(app.texts()).toContain("签到请求次数：1");

  await app.press("模拟签到授权失效");
  await app.press("id:community-sign-in-action");
  const expired = "社区签到：失败，签到授权已失效，请重新扫码续期";
  await app.waitFor(expired, { timeout: 8000 });
  expect(app.shows("id:account-renewal-banner")).toBe(true);
  expect(app.shows("id:account-renewal-action >> text:重新扫码续期")).toBe(true);
  expect(app.texts().filter((text) => text === "重新扫码续期").length).toBe(1);
  expect(app.shows("id:account-refresh-profile")).toBe(false);
  expect(app.shows("id:community-sign-in-rescan")).toBe(false);
  expect(app.shows("id:game-sign-in-rescan")).toBe(false);
  expect(app.shows("id:account-authorization-status >> text:需续期")).toBe(true);
  expect(
    app.viewStyle("id:account-authorization-status")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.warningBg}ff`.toLowerCase());
  expect(app.texts()).not.toContain("重试社区签到");
  expect(app.texts()).toContain("米游社授权已过期，请重新扫码续期。");
  await app.press("模拟签到跨日");
  await app.wait(4000);
  expect(app.texts()).toContain("签到请求次数：2");

  await app.press("模拟当天签到尚未完成");
  await app.press("模拟扫码确认新凭据");
  await openCommunityCalendar(app);
  await expectCommunityDay(app, "1970-01-02", "失败");
  await app.press("id:account-renewal-action");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  expect(app.texts()).toContain("续期米游社授权：10001");
  await app.waitUntil(
    () => app.shows("id:account-scan-message >> text:等待扫描：请使用米游社扫码"),
    { timeout: 8000 },
  );
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(app, "米游社授权已续期", 12000);
  await app.waitFor("社区签到：成功", { timeout: 12000 });
  expect(app.texts()).toContain("签到请求次数：3");
});

test("cancels pending community sign-in retries when the saved account is removed", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟签到超时");
  await scanToAccount(app);
  await waitCommunityRequests(app, 1);
  if (!app.shows("id:account-remove-account")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-remove-account");
  }
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  await app.press("account-removal-confirm");
  await app.waitFor("尚未保存米哈游账号", { timeout: 8000 });
  await app.wait(7000);
  expect(app.texts()).toContain("签到请求次数：1");
  expect(app.texts()).not.toContain("社区签到：待处理");
});

test("automatically completes and persists today's game sign-in alongside community sign-in", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  expect(app.shows("id:game-sign-in-card")).toBe(false);

  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:今日")).toBe(true);

  expect(app.texts()).toContain("原神 · 天空岛（国服官服）");
  expect(app.texts()).toContain("UID 123456789");
  expect(app.texts()).toContain("本月已签 12 天");
  expect(app.texts()).toContain("原石 × 20");
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.texts()).toContain("签到请求次数：1");
  expect(app.texts().join("\n")).not.toContain("自动签到策略");

  await app.press("重新打开启动器");
  await openAccount(app);
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:今日")).toBe(true);
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await app.press("模拟签到跨日");
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-03 >> text:今日")).toBe(true);
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：2");
  await app.press("重新打开启动器");
  await openAccount(app);
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：2");
});

test("keeps the home sign-in card in step with the MiYouShe page and its game switch", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");

  // The home card mirrors both rows from the MiYouShe page without echoing the
  // account id or UID already shown in the sidebar account card.
  await app.press("首页");
  expect(app.shows("id:home-signin-badge >> text:双项已签到")).toBe(true);
  expect(app.shows("id:home-signin-account-value")).toBe(false);
  expect(app.shows("id:home-signin-role-value")).toBe(false);
  expect(app.shows("id:home-signin-bound-details")).toBe(true);
  expect(app.shows("text:已领取 · 30 米游币")).toBe(true);
  expect(app.shows("text:已签到 · 原石 × 20（本月 12 天）")).toBe(true);

  // Disabling the independent game switch makes only the game row miss the new day.
  await openAccount(app);
  await app.press("id:game-sign-in-auto-switch");
  await app.waitFor("自动签到已关闭", { timeout: 8000 });
  await app.press("模拟签到跨日");
  await waitCommunityRequests(app, 2);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  await app.press("首页");
  expect(app.shows("id:home-signin-badge >> text:部分已签到")).toBe(true);
  expect(app.shows("text:已领取 · 30 米游币")).toBe(true);
  expect(app.shows("text:自动签到已关闭")).toBe(true);

  // A manual game sign-in updates the same home card immediately.
  await openAccount(app);
  await app.waitFor("id:game-sign-in-action >> text:立即游戏签到", { timeout: 8000 });
  await app.press("id:game-sign-in-action");
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-03 >> text:今日")).toBe(true);
  await app.press("首页");
  expect(app.shows("id:home-signin-badge >> text:双项已签到")).toBe(true);
  expect(app.shows("text:已签到 · 原石 × 20（本月 12 天）")).toBe(true);
});

test("keeps game sign-in history isolated when the authorized account changes", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");

  if (!app.shows("id:account-remove-account")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-remove-account");
  }
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  await app.press("account-removal-confirm");
  await waitReceipt(app, "已移除米游社授权，游戏记录已保留。", 8000);
  expect(app.shows("id:game-sign-in-card")).toBe(false);

  await app.press("模拟另一米哈游账号");
  await authorize(app, "模拟扫码确认", "10002");
  await app.waitFor("今日已签到", { timeout: 12000 });
  await expectGameDay(app, "1970-01-02", "已签到", "摩拉 × 5000", "本月 3 天");
  expect(app.texts()).toContain("原神 · 天空岛（国服官服）");
  expect(app.shows("id:account-authorization-card >> text:米哈游账号：10002")).toBe(true);
  expect(app.shows("id:game-sign-in-day-1970-01-02 >> text:原石 × 20")).toBe(false);
  expect(app.texts()).toContain("游戏签到请求次数：2");
  await openAccountSpaces(app);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
});

test("keeps automatic game sign-in disabled across restarts without stopping community sign-in", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.texts()).toContain("已开启");

  await app.press("id:game-sign-in-auto-switch");
  await app.waitFor("自动签到已关闭", { timeout: 8000 });
  expect(app.texts()).toContain("已关闭");

  await app.press("重新打开启动器");
  await openAccount(app);
  await waitCommunityRequests(app, 2);
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.texts()).toContain("自动签到已关闭");
  expect(app.texts()).not.toContain("今日签到失败");

  await app.press("模拟签到跨日");
  await waitCommunityRequests(app, 3);
  expect(app.texts()).toContain("游戏签到请求次数：1");
  await app.press("模拟休眠恢复");
  await waitCommunityRequests(app, 4);
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await app.waitFor("id:game-sign-in-action >> text:立即游戏签到", {
    timeout: 8000,
  });
  await app.press("id:game-sign-in-action");
  await waitGameRequests(app, 2);
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-03 >> text:今日")).toBe(true);
  expect(app.texts()).toContain("自动签到已关闭");
});

test("checks game sign-in automatically after a new Beijing day and a system resume", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await setGameSignInMode(app, "模拟游戏签到网络失败");
  await app.press("模拟签到跨日");
  await expectGameDay(app, "1970-01-03", "签到失败", "—", "—");
  expect(app.texts()).toContain("今日签到失败");
  expect(app.texts()).toContain("游戏签到请求次数：2");

  await setGameSignInMode(app, "模拟游戏签到已签到");
  await app.press("模拟休眠恢复");
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：3");
  expect(app.texts()).toContain("今日已签到");
});

test("completes a new Beijing day's game sign-in without reopening", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.waitFor("今日已签到", { timeout: 8000 });
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await app.press("模拟签到跨日");
  await expectGameDay(app, "1970-01-03", "已签到", "原石 × 20", "本月 12 天");
  expect(app.shows("id:game-sign-in-day-1970-01-03 >> text:今日")).toBe(true);
  await expectGameDay(app, "1970-01-02", "已签到", "原石 × 20", "本月 12 天");
  expect(app.texts()).toContain("游戏签到请求次数：2");
});

test("keeps today's verification pause across a launcher restart", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await setGameSignInMode(app, "模拟游戏签到需要安全验证");
  await authorize(app);
  await app.waitFor("需要安全验证", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await app.press("重新打开启动器");
  await openAccount(app);
  await waitCommunityRequests(app, 2);
  await app.waitFor("需要安全验证", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.texts()).toContain("重试游戏签到");

  await setGameSignInMode(app, "模拟游戏签到已签到");
  await app.press("id:game-sign-in-action");
  await app.waitFor("今日已签到", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：2");
});

test("retries timed-out game sign-in twice before offering an in-place retry", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await setGameSignInMode(app, "模拟游戏签到超时");
  await authorize(app);
  await app.waitFor("今日签到失败（网络超时）", { timeout: 15000 });
  expect(app.texts()).toContain("游戏签到请求次数：3");
  expect(app.texts()).toContain("重试游戏签到");

  await setGameSignInMode(app, "模拟游戏签到已签到");
  await app.press("id:game-sign-in-action");
  await app.waitFor("今日已签到", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：4");
  expect(app.texts()).not.toContain("重试游戏签到");
});

test("pauses automatic game sign-in after verification without affecting community sign-in", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await setGameSignInMode(app, "模拟游戏签到需要安全验证");
  await authorize(app);
  await app.waitFor("需要安全验证", { timeout: 8000 });
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.shows("id:game-sign-in-status >> text:需要安全验证")).toBe(true);
  expect(app.texts()).toContain("重试游戏签到");
  expect(app.texts()).not.toContain("需在米游社完成安全验证后重试。");

  await app.press("模拟休眠恢复");
  await waitCommunityRequests(app, 2);
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await setGameSignInMode(app, "模拟游戏签到已签到");
  await app.press("id:game-sign-in-action");
  await app.waitFor("今日已签到", { timeout: 8000 });
  expect(app.texts()).toContain("游戏签到请求次数：2");
  expect(app.texts()).not.toContain("重试游戏签到");
});

test("pauses game sign-in when authorization expires and resumes after the shared rescan", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await setGameSignInMode(app, "模拟游戏签到授权失效");
  await authorize(app);
  await app.waitFor("授权不可用", { timeout: 8000 });
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  expect(app.shows("id:account-renewal-banner")).toBe(true);
  expect(app.shows("id:account-renewal-action >> text:重新扫码续期")).toBe(true);
  expect(app.texts().filter(text => text === "重新扫码续期").length).toBe(1);
  expect(app.shows("id:account-refresh-profile")).toBe(false);
  expect(app.shows("id:community-sign-in-rescan")).toBe(false);
  expect(app.shows("id:game-sign-in-rescan")).toBe(false);
  expect(app.texts()).not.toContain("重新扫码：10001");
  expect(app.shows("id:game-sign-in-card-auto-row >> text:已暂停")).toBe(true);
  expect(app.shows("id:game-sign-in-card-auto-row >> text:已开启")).toBe(false);
  expect(app.texts()).not.toContain("重试游戏签到");
  expect(app.texts()).toContain("游戏签到请求次数：1");
  expect(app.texts()).toContain("米游社授权已过期，请重新扫码续期。");

  await app.press("模拟休眠恢复");
  await waitCommunityRequests(app, 2);
  expect(app.texts()).toContain("游戏签到请求次数：1");

  await setGameSignInMode(app, "模拟游戏签到已签到");
  await app.press("模拟扫码确认新凭据");
  await app.press("id:account-renewal-action");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  expect(app.texts()).toContain("续期米游社授权：10001");
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(app, "米游社授权已续期", 12000);
  await app.waitFor("今日已签到", { timeout: 8000 });
  expect(app.shows("id:account-renewal-banner")).toBe(false);
  expect(app.texts()).toContain("游戏签到请求次数：2");
});

test("follows one download across pages and waits for manual resume after reopening", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 720 });
  const texts = () => app.texts().map(text => text.replaceAll("\\", "/"));
  const target = "F:/新安装位置/Genshin Impact Game";
  await app.press("模拟安装已移除");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("id:game-first-use-download");
  await app.press("选择安装位置");
  expect(texts()).toContain(`安装目录：${target}`);
  await app.press("开始下载");
  await app.press("首页");
  await app.waitFor("id:home-task-summary");
  await app.waitFor("已写入 1%（1 B / 100 B）");
  expect(app.shows("id:home-task-summary-title")).toBe(true);
  expect(app.texts()).toContain("下载国服官服");
  expect(app.shows("id:home-task-summary-game")).toBe(true);
  expect(app.texts()).toContain("前往游戏管理");
  // Home is a read-only summary; pause/continue stay on Game Management.
  expect(app.shows("id:launcher-home >> text:暂停下载")).toBe(false);
  expect(app.shows("id:launcher-home >> text:继续下载")).toBe(false);
  await app.press("id:home-task-summary-game");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
  await app.press("暂停下载");
  await app.waitFor("下载已暂停");
  await app.press("继续下载");
  await app.waitFor("下载中");
  await app.waitFor("已写入 1%（1 B / 100 B）");
  await openAccountSpaces(app);
  await app.press("id:nav-game");
  await app.waitFor("已写入 1%（1 B / 100 B）");
  expect(app.accessibility("id:game-focus-progress")?.role).toBe("progressbar");
  expect(app.shows("id:game-focus-progress-track")).toBe(true);
  expect(app.shows("id:game-focus-steps")).toBe(true);
  expect(app.shows("id:game-focus-readout")).toBe(true);
  expect(app.texts()).toContain("已写入 1%（1 B / 100 B）");
  await app.press("模拟下载进度更新");
  await app.waitFor("已写入 40%（40 B / 100 B）");
  expect(app.texts()).toContain("下载中");
  expect(texts()).toContain(`安装目录：${target}`);
  await app.press("暂停下载");
  await app.waitFor("下载已暂停");
  await app.press("继续下载");

  await openAccountSpaces(app);
  await app.press("模拟下载网络中断");
  await app.press("id:nav-game");
  await app.waitFor("下载或安装失败：下载连接断开");
  await openAccountSpaces(app);
  expect(app.shows("id:account-create-uid")).toBe(true);
  expect(app.shows("id:game-uid")).toBe(true);
  expect(app.texts()).toContain("仅创建本地 UID 空间");
  expect(app.texts()).not.toContain("下载或安装失败：下载连接断开");
  await app.press("id:nav-game");
  expect(texts()).toContain(`安装目录：${target}`);
  expect(app.texts()).toContain("下载或安装失败：下载连接断开");
  expect(app.texts()).toContain("已写入 40%（40 B / 100 B）");
  await app.press("继续下载");
  await app.waitFor("正在下载并安装…");
  await app.press("重新打开启动器");
  await app.waitFor("有未完成的安装，等待手动继续");
  expect(app.texts()).toContain("继续下载后将校验已下载的进度");
  await app.wait(5000);
  expect(app.shows("id:home-task-summary")).toBe(true);
  expect(app.shows("id:launcher-home >> text:继续下载")).toBe(false);
  expect(app.shows("id:launcher-home >> text:暂停下载")).toBe(false);
  expect(app.texts()).not.toContain("启动游戏");
  expect(texts()).not.toContain(`默认目录：${target}`);

  await app.press("id:home-task-summary-game");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
  expect(texts()).toContain(`安装目录：${target}`);
  expect(app.texts()).not.toContain("选择安装位置");
  await app.press("继续下载");
  await app.waitFor("已写入 40%（40 B / 100 B）");
  await app.press("模拟下载完成");
  await app.press("首页");
  await app.waitFor("游戏下载并安装完成");
  expect(app.shows("id:home-task-summary")).toBe(true);
  await app.press("启动游戏");
  await app.waitUntil(() => texts().some((line) => line.includes(`请求启动：${target}`)));
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(texts()).toContain(target);
  expect(texts()).not.toContain("继续下载");
});

test("reports a competing first save and displays the account that won", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟另一启动器先保存授权");
  await app.press("模拟扫码确认");
  await startScan(app);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(
    app,
    "保存米游社授权失败：本机授权已在另一启动器中更改",
    12000,
  );
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10002"),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-auth-scan")).toBe(false);
  await openNotificationCenter(app);
  expect(app.texts()).not.toContain("米游社授权已保存");
  await closeNotificationCenter(app);
  if (!app.shows("id:account-rescan")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-rescan");
  }
  expect(app.texts()).toContain("重新扫码：10002");
  expect(app.shows("id:account-check-authorization")).toBe(true);
  expect(app.shows("id:account-remove-account")).toBe(true);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10002"),
    { timeout: 8000 },
  );
});

test("creates and switches independent game UID spaces without signing in", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await openAccountSpaces(app);
  expect(app.shows("id:account-overview-empty")).toBe(true);
  expect(app.shows("id:account-profile-flow")).toBe(false);
  expect(app.shows("id:game-uid")).toBe(true);
  await app.type("game-uid", "123456789");
  await app.press("id:account-create-uid");
  await app.waitUntil(
    () => app.shows("id:account-active-uid >> text:UID 123456789"),
    { timeout: 8000 },
  );
  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", "987654321");
  await app.press("id:account-create-uid");
  await app.waitUntil(
    () => app.shows("id:account-active-uid >> text:UID 987654321"),
    { timeout: 8000 },
  );
  await switchUidSpace(app, "123456789");
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitFor("id:account-active-uid >> text:UID 123456789", {
    timeout: 8000,
  });
  await openAccountSpaces(app);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
  for (const control of ["读取 UIGF 文件", "读取 UIAF 文件", "读取文件", "角色养成计划"]) {
    expect(app.shows(control)).toBe(false);
  }
  await closeAccountSpaces(app);
  await openAccount(app);
  expect(app.texts()).toContain("尚未保存米哈游账号");
  expect(app.shows("id:account-auth-scan")).toBe(true);
});

test("starts QR authorization and can cancel without adding an account", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await openAccount(app);
  expect(app.shows("id:account-empty-scan >> text:扫码绑定")).toBe(true);
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitUntil(
    () => app.shows("id:account-scan-message >> text:等待扫描：请使用米游社扫码"),
    { timeout: 8000 },
  );
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
  await waitReceipt(app, "已取消扫码", 8000);
  expect(app.texts()).toContain("尚未保存米哈游账号");
  expect(app.shows("id:account-overview-empty")).toBe(true);
  expect(app.shows("id:account-empty-scan")).toBe(true);
});

test("shows the existing UID space notice and opens a newly created space after a scan", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await openAccount(app);
  await authorize(app);
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  await openAccountSpaces(app);
  await app.type("game-uid", "123456789");
  await app.press("id:account-create-uid");
  await waitReceipt(app, "已打开 UID 123456789 的数据空间", 8000);
  expect(app.texts()).not.toContain("请输入 9 或 10 位有效游戏 UID");
  await app.waitFor("id:account-spaces-panel", { state: "gone" });
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);

  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", "987654321");
  await app.press("id:account-create-uid");
  await waitReceipt(app, "已打开 UID 987654321 的数据空间", 8000);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  await openAccountSpaces(app);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
});

test("links only the verified UID without changing the selected manual space", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "987654321");
  await authorize(app);
  await waitCommunityRequests(app, 1);
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 987654321");
  await openAccount(app);
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(true);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  await openAccountSpaces(app);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
});

test("retries a failed first scan and restores only the verified account's controls", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "123456789");
  await app.press("模拟查不到游戏 UID");
  await startScan(app, "模拟扫码确认");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(app, "未查到该米哈游账号的游戏 UID", 12000);
  expect(app.texts()).toContain("尚未保存米哈游账号");
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(() => app.texts().includes("尚未保存米哈游账号"), {
    timeout: 8000,
  });
  expect(app.shows("id:account-auth-scan")).toBe(true);
  await app.press("id:nav-profile");
  expect(app.texts()).toContain("UID 123456789");

  await openAccount(app);
  await app.press("模拟查到唯一游戏 UID");
  await authorize(app);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  expect(app.shows("id:account-rescan")).toBe(false);
  await app.press("id:account-manage-toggle");
  await app.waitFor("id:account-rescan");
  expect(app.texts()).toContain("重新扫码：10001");
  expect(app.shows("id:account-check-authorization")).toBe(true);
  expect(app.shows("id:account-remove-account")).toBe(true);
  expect(app.shows("id:account-auth-scan")).toBe(false);
  expect(app.texts()).not.toContain("扫码绑定");
  expect(app.shows("id:account-scan-dialog")).toBe(false);
});

test("removes the old authorization and restores only the new account with both UID spaces", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "987654321");
  await authorize(app);

  expect(app.shows("id:account-remove-account")).toBe(false);
  await app.press("id:account-manage-toggle");
  await app.waitFor("id:account-remove-account");
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  expect(app.texts()).toContain("移除米哈游账号 10001？");
  expect(app.texts()).toContain(
    "移除后，米哈游账号 10001 的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地已拥有角色记录会保留。",
  );
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(true);
  await app.press("account-removal-confirm");
  await waitReceipt(app, "已移除米游社授权，游戏记录已保留。", 8000);
  expect(app.texts()).toContain("尚未保存米哈游账号");
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(() => app.texts().includes("尚未保存米哈游账号"), {
    timeout: 8000,
  });
  await openAccountSpaces(app);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
  await closeAccountSpaces(app);

  await app.press("模拟另一米哈游账号");
  await authorize(app, "模拟扫码确认", "10002");
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10002"),
  ).toBe(true);
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(false);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10002"),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  await openAccountSpaces(app);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  await switchUidSpace(app, "123456789");
  await switchUidSpace(app, "987654321");
  await openAccount(app);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10002"),
  ).toBe(true);
});

test("confirms history deletion for the current UID and preserves spaces and authorization", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "987654321");
  await authorize(app);

  await openAccountSpaces(app);
  expect(app.texts()).not.toContain("删除历史记录");
  expect(app.shows("id:account-clear-history-uid-987654321")).toBe(true);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  expect(app.texts()).toContain("删除 UID 987654321 的历史记录？");
  expect(app.texts()).toContain(
    "将清除 UID 987654321 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。",
  );
  expect(app.texts()).not.toContain("已清除 UID 987654321 的本机历史记录");
  await app.press("profile-history-delete-cancel");
  await app.waitFor("id:profile-history-delete-dialog", { state: "gone" });
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);

  await switchUidSpace(app, "123456789");
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  await switchUidSpace(app, "987654321");
  await openAccountSpaces(app);
  expect(app.shows("id:account-clear-history-uid-987654321")).toBe(true);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  await app.press("profile-history-delete-confirm");
  await waitReceipt(app, "已清除 UID 987654321 的本机历史记录", 8000);
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  await openAccountSpaces(app);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(true);
  expect(app.shows("id:account-active-uid >> text:UID 987654321")).toBe(true);
});

test("shows scanned and expired states and refreshes an expired QR", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟已扫描");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitUntil(
    () =>
      app.shows(
        "id:account-scan-message >> text:等待确认：请在米游社确认授权",
      ),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-empty-scan")).toBe(false);
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
  await waitReceipt(app, "已取消扫码", 8000);

  await app.press("模拟二维码过期");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-expired-overlay", { timeout: 8000 });
  expect(app.texts()).toContain("二维码已过期，请刷新二维码");
  await app.press("id:account-scan-refresh");
  await app.waitFor("id:account-scan-expired-overlay", {
    state: "gone",
    timeout: 8000,
  });
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitUntil(
    () => app.texts().includes("等待扫描：请使用米游社扫码"),
    { timeout: 8000 },
  );
  expect(app.count("id:authorization-qr")).toBe(1);
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
  expect(app.shows("id:account-empty-scan >> text:扫码绑定")).toBe(true);
  expect(app.texts()).not.toContain("取消扫码");
});

test("commits renewed credentials after a successful write", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  if (!app.shows("id:account-check-authorization")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-check-authorization");
  }
  await app.press("id:account-check-authorization");
  await waitReceipt(app, "账号 10001 授权已失效，请重新扫码", 8000);
  expect(app.texts()).not.toContain("账号 10001 授权已失效，请重新扫码");

  await app.press("模拟扫码确认新凭据");
  await openAccountRescan(app);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(app, "米游社授权已续期", 12000);
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  expect(app.texts().filter(t => t === "米哈游账号：10001").length).toBe(1);
  if (!app.shows("id:account-check-authorization")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-check-authorization");
  }
  await app.press("id:account-check-authorization");
  await waitReceipt(app, "账号 10001 米游社授权有效", 8000);
});

test("keeps the scan status while a replacement QR is being created", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app);
  await app.press("模拟延迟创建二维码");
  await openAccountRescan(app);
  expect(app.shows("id:account-scan-dialog")).toBe(true);
  await app.waitFor("正在获取二维码…", { timeout: 8000 });
  expect(app.texts()).toContain("续期米游社授权：10001");
  expect(app.texts()).not.toContain("等待扫描：请使用米游社扫码");
  await app.waitUntil(
    () => app.texts().includes("等待扫描：请使用米游社扫码"),
    { timeout: 8000 },
  );
  expect(app.texts()).toContain("续期米游社授权：10001");
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
});

test("reports phone cancellation and network failure without saving authorization", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟手机取消");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 8000 });
  await waitReceipt(app, "已取消扫码", 8000);
  expect(app.texts()).toContain("尚未保存米哈游账号");

  await app.press("模拟扫码网络失败");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-expired-overlay", {
    timeout: 8000,
  });
  expect(app.texts()).toContain("网络失败：无法连接米哈游服务，请重试");
  expect(app.texts()).toContain("尚未保存米哈游账号");
  await app.press("id:account-scan-refresh");
  await app.waitFor("id:account-scan-expired-overlay", {
    state: "gone",
    timeout: 8000,
  });
  await app.waitUntil(
    () => app.texts().includes("等待扫描：请使用米游社扫码"),
    { timeout: 8000 },
  );
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
});

test("does not save a confirmed authorization after cancellation", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟扫码确认");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
  await app.wait(4000);
  await app.press("重新打开启动器");
  await openAccount(app);
  expect(app.texts()).toContain("尚未保存米哈游账号");
  expect(app.shows("id:account-overview-empty")).toBe(true);
});

test("reports service risk rejection without saving authorization", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await app.press("模拟服务风控");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-expired-overlay", { timeout: 8000 });
  await app.waitUntil(
    () =>
      app.texts().includes(
        "扫码服务拒绝请求：设备或网络环境存在风险（-3503）",
      ),
    { timeout: 8000 },
  );
  expect(app.texts()).toContain("尚未保存米哈游账号");
  await app.press("id:account-scan-cancel");
  await app.waitFor("id:account-scan-dialog", { state: "gone" });
  expect(app.shows("id:account-overview-empty")).toBe(true);
});

test("rejects another account during renewal and restores the original", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app, "模拟扫码确认新凭据");
  await app.press("模拟另一米哈游账号");
  await openAccountRescan(app);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(
    app,
    "扫码账号与待更新账号不一致，请使用原账号重新扫码",
    12000,
  );
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  expect(app.texts()).not.toContain("米哈游账号：10002");
  if (!app.shows("id:account-check-authorization")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-check-authorization");
  }
  await app.press("id:account-check-authorization");
  await waitReceipt(app, "账号 10001 米游社授权有效", 8000);
});

test("restores the original authorization after interrupted renewal scans", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app, "模拟扫码确认新凭据");

  for (const [scenario, status] of [
    ["取消扫码", "已取消扫码"],
    ["模拟手机取消", "已取消扫码"],
    ["模拟二维码过期", "二维码已过期，请刷新二维码"],
    ["模拟扫码网络失败", "网络失败：无法连接米哈游服务，请重试"],
  ]) {
    if (scenario === "取消扫码") {
      await openAccountRescan(app);
      await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
      await app.press("id:account-scan-cancel");
    } else {
      await app.press(scenario);
      await openAccountRescan(app);
      await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
      if (scenario === "模拟手机取消") {
        await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 8000 });
      } else {
        await app.waitFor("id:account-scan-expired-overlay", { timeout: 8000 });
        await app.waitUntil(() => app.texts().includes(status), { timeout: 8000 });
        await app.press("id:account-scan-cancel");
      }
    }
    await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
    await app.press("重新打开启动器");
    await openAccount(app);
    await app.waitUntil(
      () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
      { timeout: 8000 },
    );
    if (!app.shows("id:account-check-authorization")) {
      await app.press("id:account-manage-toggle");
      await app.waitFor("id:account-check-authorization");
    }
    await app.press("id:account-check-authorization");
    await waitReceipt(app, "账号 10001 米游社授权有效", 8000);
  }
});

test("retains the original account and UID when renewal cannot verify the same UID", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await authorize(app, "模拟扫码确认新凭据");

  await app.press("模拟查不到游戏 UID");
  await app.press("模拟扫码确认");
  await openAccountRescan(app);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(app, "未查到该米哈游账号的游戏 UID", 12000);
  await app.press("模拟归属 UID 改变");
  await app.press("模拟扫码确认");
  await openAccountRescan(app);
  await app.waitUntil(() => app.shows("id:authorization-qr"), { timeout: 8000 });
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await waitReceipt(
    app,
    "验证所得游戏 UID 与原授权不一致，已保留原授权",
    12000,
  );
  await app.press("重新打开启动器");
  await openAccount(app);
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 8000 },
  );
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  await openAccountSpaces(app);
  expect(app.shows("id:account-switch-uid-123456789")).toBe(true);
  expect(app.shows("id:account-switch-uid-987654321")).toBe(false);
  await closeAccountSpaces(app);
  if (!app.shows("id:account-check-authorization")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-check-authorization");
  }
  await app.press("id:account-check-authorization");
  await waitReceipt(app, "账号 10001 米游社授权有效", 8000);
});

test("chooses a discovered installation and keeps the default after reopening", async () => {
  const app = await open(".");
  await app.press("游戏管理");
  expect(app.texts()).not.toContain("重新查找");
  expect(app.shows("id:game-first-use")).toBe(true);
  expect(app.shows("id:game-maintenance")).toBe(false);
  expect(app.shows("id:playtime-section")).toBe(false);
  await app.press("id:game-first-use-locate");
  expect(app.texts()).toContain("重新查找");
  expect(app.texts()).toContain("本机探测到的安装目录");
  expect(app.texts()).toContain("浏览或手动指定");
  expect(app.texts()).toContain("客户端版本 5.2.0");
  await app.press("id:game-directory-candidate-1");
  await app.press("确认使用选中目录");
  expect(app.texts()).toContain("D:/原神");
  expect(app.texts()).not.toContain("重新查找");
  expect(app.shows("id:game-maintenance")).toBe(true);
  expect(app.shows("id:game-open-directory")).toBe(true);
  await app.press("id:game-open-directory");
  expect(app.texts()).toContain("已请求打开游戏目录：D:/原神");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("D:/原神");
  expect(app.shows("id:game-directory-status >> text:已就绪")).toBe(true);
  await app.press("id:nav-account");
  expect(app.texts()).toContain("尚未保存米哈游账号");
  await app.press("首页");
  await app.press("启动游戏");
  await app.waitUntil(() => app.texts().includes("请求启动：D:/原神"));
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  expect(app.texts()).toContain("已请求启动游戏");
  await closeNotificationCenter(app);
});

test("starts the game independently of saved MiYouShe authorization", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await openAccount(app);
  await authorize(app);
  if (!app.shows("id:account-check-authorization")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-check-authorization");
  }
  await app.press("id:account-check-authorization");
  await waitReceipt(app, "账号 10001 授权已失效，请重新扫码", 8000);
  expect(app.texts()).not.toContain("账号 10001 授权已失效，请重新扫码");
  await app.press("首页");
  await app.press("启动游戏");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("请求启动：D:/原神");
  await closeNotificationCenter(app);
  await openAccount(app);
  expect(app.texts()).not.toContain("账号 10001 授权已失效，请重新扫码");
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(true);
  await openNotificationCenter(app);
  await app.waitUntil(() =>
    app.texts().includes("账号 10001 授权已失效，请重新扫码"),
  );
  expect(app.texts()).toContain("账号 10001 授权已失效，请重新扫码");
  await closeNotificationCenter(app);
});

test("chooses a directory from the picker and can also enter a valid path", async () => {
  const app = await open(".");
  await app.press("游戏管理");
  await app.press("id:game-first-use-locate");
  await app.press("id:game-directory-browse");
  expect(app.texts()).toContain("E:/手动目录");
  await app.press("id:game-directory-toggle");
  await app.type("game-directory", "D:/原神");
  await app.press("使用此目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("D:/原神");
});

test("rediscovers a moved installation and restores launch after reopening", async () => {
  const app = await open(".");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await app.press("模拟移动安装");
  await app.press("启动游戏");
  expect(app.texts()).toContain("启动失败：目录已失效：不是国服官服游戏目录。请重新选择游戏目录。");
  expect(app.texts()).not.toContain("请求启动：D:/原神");
  // NSH 0.12 rejects presses covered by another hit target; the launch toast
  // stays across this simulated reopen, so dismiss it before page controls.
  await dismissLaunchToast(app);
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("默认目录已失效：不是国服官服游戏目录。请重新选择游戏目录。");
  expect(app.texts()).toContain("D:/原神");
  expect(app.shows("id:game-directory-status >> text:目录已失效")).toBe(true);
  // Collapsed invalid state: one danger banner and one page primary button.
  expect(app.shows("id:game-directory-invalid-focus")).toBe(true);
  expect(app.shows("id:game-directory-relocate")).toBe(true);
  expect(app.shows("id:game-maintenance")).toBe(false);
  expect(app.shows("id:game-directory-toggle")).toBe(false);
  await app.press("id:game-directory-relocate");
  // Expanded recovery panel: warning moves inside the directory card above the panel.
  expect(app.shows("id:game-directory-invalid-banner")).toBe(true);
  expect(app.shows("id:game-directory-invalid-focus")).toBe(false);
  expect(app.shows("id:game-directory-confirm-primary")).toBe(false);
  await app.press("id:game-directory-rediscover");
  expect(app.texts()).toContain("F:/已移动/原神");
  await app.press("确认使用选中目录");
  expect(app.texts()).toContain("F:/已移动/原神");
  expect(app.shows("id:game-directory-invalid-banner")).toBe(false);
  await app.press("重新打开启动器");
  await app.press("启动游戏");
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes("请求启动：F:/已移动/原神")),
  );
});

test("does not claim to save a new default when settings cannot be written", async () => {
  const app = await open(".");
  await app.press("选择：C:/原神");
  await app.press("确认保存目录");
  await app.press("游戏管理");
  await app.press("id:game-directory-toggle");
  await app.press("模拟配置写入失败");
  await app.press("id:game-directory-candidate-1");
  await app.press("确认使用选中目录");
  expect(app.texts()).toContain("无法保存默认目录：无法写入目标文件，请检查目录权限或磁盘空间后重试。");
  expect(app.texts()).toContain("C:/原神");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("C:/原神");
  await app.press("首页");
  await app.press("启动游戏");
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes("请求启动：C:/原神")),
  );
});

test("keeps the saved game directory after changing appearance", async () => {
  const app = await open(".");
  await app.press("id:nav-game");
  await app.press("id:game-first-use-locate");
  await app.press("id:game-directory-candidate-1");
  await app.press("确认使用选中目录");
  expect(app.texts()).toContain("D:/原神");

  await app.press("id:nav-settings");
  expect(app.shows("id:launcher-page-title >> text:系统设置")).toBe(true);
  // Fixture 的 launcher 由动态节点承载，写入外观设置会让它重建回首页。
  await app.press("id:theme-option-dark");
  await app.press("id:nav-settings");
  await app.press("id:sidebar-option-collapsed");

  await app.press("id:nav-game");
  expect(app.texts()).toContain("D:/原神");
  await app.press("重新打开启动器");
  await app.press("id:nav-game");
  expect(app.texts()).toContain("D:/原神");
});

test("reports a system launch failure without reporting success", async () => {
  const app = await open(".");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await app.press("模拟系统启动失败");
  await app.press("启动游戏");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().some(line => line.includes("启动失败：系统拒绝启动")));
  expect(app.texts()).not.toContain("已请求启动游戏");
  await closeNotificationCenter(app);
});

test("keeps an empty home focused on picking an existing game and routes installation through Game Management", async () => {
  const app = await open(".");
  await app.press("模拟未自动发现安装");
  await app.press("重新打开启动器");
  expect(app.texts()).toContain("未找到游戏。可选择已有游戏目录，或在游戏管理下载国服官服。");
  expect(app.texts()).not.toContain("启动游戏");
  expect(app.shows("id:home-empty-pick")).toBe(true);
  expect(app.shows("id:home-empty-install")).toBe(true);
  expect(app.shows("id:home-empty-install >> text:前往下载安装")).toBe(true);
  expect(app.shows("id:launcher-home >> text:下载安装")).toBe(false);
  expect(app.shows("id:launcher-home >> text:管理游戏")).toBe(false);
  expect(app.shows("id:launcher-page-title >> text:管理游戏")).toBe(false);
  expect(app.shows("id:launcher-page-title >> text:首页")).toBe(true);
  expect(app.shows("id:home-library >> text:游戏资料库")).toBe(true);
  expect(app.viewStyle("id:home-empty-pick")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.primaryBg}ff`,
  );
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-account")).toBe(true);
  expect(app.shows("id:launcher-sidebar-nav >> id:nav-account")).toBe(false);
  await app.press("id:home-empty-install");
  await app.waitFor("id:game-first-use");
  expect(app.shows("id:launcher-page-title >> text:游戏管理")).toBe(true);
  expect(app.shows("id:game-first-use >> text:尚未定位游戏目录")).toBe(true);
  expect(app.shows("id:game-first-use-locate >> text:定位已有游戏目录")).toBe(true);
  expect(app.shows("id:game-first-use-download >> text:全新下载国服官服")).toBe(true);
  expect(app.shows("id:playtime-section")).toBe(false);
  expect(app.shows("id:game-maintenance")).toBe(false);
  await app.press("id:game-first-use-download");
  await app.waitFor("id:game-install-fresh-content");
  expect(app.shows("id:game-install-fresh-content >> text:下载国服官服")).toBe(true);
  expect(app.shows("id:game-install-fresh-content >> text:选择安装位置")).toBe(true);
  await app.press("id:nav-home");
  expect(app.shows("id:home-task-summary")).toBe(false);
  expect(app.shows("id:home-empty-pick")).toBe(true);
  await app.press("选择已有游戏");
  await app.press("启动游戏");
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes("请求启动：E:/手动目录")),
  );
});

test("opens the installation location picker from Game Management after an empty home", async () => {
  const app = await open(".");
  await app.press("模拟安装已移除");
  await app.press("重新打开启动器");
  await app.press("id:home-empty-install");
  await app.press("id:game-first-use-download");
  await app.press("选择安装位置");
  await app.waitFor("开始下载");
  expect(app.shows("id:game-fresh-progress")).toBe(false);
  expect(app.texts()).not.toContain("退出游戏后应用更新");
  expect(app.texts().map(text => text.replaceAll("\\", "/")))
    .toContain("安装目录：F:/新安装位置/Genshin Impact Game");
});

test("shows the full path of a single installation before confirmation", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  const path = String.raw`D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game`;
  expect(app.texts()).toContain(path);
  expect(app.texts()).not.toContain("启动游戏");
  await app.press("确认保存目录");
  expect(app.texts()).toContain("启动游戏");
  await app.press("重新打开启动器");
  await app.press("启动游戏");
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes(`请求启动：${path}`)),
  );
});

test("rejects an invalid manual directory without replacing the saved default", async () => {
  const app = await open(".");
  await app.press("选择：C:/原神");
  await app.press("确认保存目录");
  await app.press("游戏管理");
  await app.press("id:game-directory-toggle");
  await app.type("game-directory", "E:/not-a-game");
  await app.press("使用此目录");
  expect(app.texts()).toContain("无法选择目录：不是国服官服游戏目录");
  expect(app.texts()).toContain("C:/原神");
  expect(app.shows("id:game-directory-invalid-banner")).toBe(false);
  expect(app.shows("id:game-directory-shell")).toBe(true);
});

test("confirms plugin injection, opens folder, discovers plugins, persists toggles, and deletes plugins", async () => {
  const app = await open(".", { width: 1040, height: 800 });
  await app.press("id:nav-plugins");
  expect(app.shows("id:launcher-page-title >> text:插件管理")).toBe(true);
  expect(app.shows("id:plugins-master-bar")).toBe(true);
  expect(app.shows("id:plugins-risk-link")).toBe(true);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-get")).toBe(true);
  expect(app.shows("id:plugins-empty-state")).toBe(true);

  const offSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(offSwitchColor).toBeTruthy();
  const initialCopy = app.texts().join("\n");
  for (const forbidden of ["跨重启保持", "[General]", "plugins-state.json", "扩展", "插件设置"]) {
    expect(initialCopy).not.toContain(forbidden);
  }

  // Risk explanation lives in a lightweight popover instead of a persistent banner.
  await app.press("id:plugins-risk-link");
  await app.waitFor("id:plugins-risk-popover");
  expect(app.texts().some((line) => line.includes("注入第三方插件需要管理员权限"))).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:plugins-risk-popover", { state: "gone" });

  // Master toggle OFF -> ON requires secondary confirmation; default focus stays on Cancel.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  expect(app.texts()).toContain("开启插件注入？");

  await app.keyboard.press("enter");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);

  // Re-open from the master switch; Esc cancels without enabling.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);

  // Re-open, verify Tab loop between Cancel and Accept, then confirm.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offSwitchColor,
  );
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugins-open-folder")).toBe(true);
  expect(app.texts()).toContain("尚未安装游戏插件");

  const onSwitchColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  expect(onSwitchColor).toBeTruthy();
  expect(onSwitchColor).not.toBe(offSwitchColor);

  // Open folder creates Plugins dir and invokes open_directory, surfacing open errors clearly.
  await app.press("id:plugins-open-folder");
  expect(
    app.texts()
      .map((line) => line.replaceAll("\\", "/"))
      .some((line) => line.startsWith("已请求打开插件目录：") && line.endsWith("/Plugins")),
  ).toBe(true);
  await app.press("验插件盘");
  expect(app.texts().some((line) => line.includes("plugins_dir=true"))).toBe(true);

  await app.press("切开目错");
  await app.press("id:plugins-open-folder");
  expect(app.texts()).toContain("模拟打开插件目录失败");
  await app.press("切开目错");

  // Discover compliant plugins on foreground return while skipping invalid folders.
  await app.setLifecycle("background");
  await app.press("放插件");
  await app.setLifecycle("active");

  expect(app.shows("id:plugin-row-AlphaTool")).toBe(true);
  expect(app.shows("id:plugin-row-ZedPlugin")).toBe(true);
  await app.press("id:plugin-row-ZedPlugin");
  await app.press("id:plugin-inspector-tab-info");
  expect(app.texts()).toContain("主界面UI自定义");
  expect(app.texts()).toContain("v1.2.0");
  expect(app.texts()).toContain("风间千雪");
  expect(app.texts()).toContain("隐藏界面元素");
  await app.press("id:plugin-row-AlphaTool");
  expect(app.accessibility("id:plugin-row-AlphaTool")?.selected).toBe(true);
  expect(
    app.viewStyle("id:plugin-row-AlphaTool")?.backgroundColor?.toLowerCase(),
  ).toBe(`${LIGHT.navActiveBg.toLowerCase()}ff`);
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-AlphaTool"));
  expect(app.shows("id:plugin-setting-description-AlphaTool-0")).toBe(true);
  expect(app.texts()).toContain("解锁后的最高帧率");
  expect(app.shows("id:plugin-setting-switch-AlphaTool-1")).toBe(true);
  expect(app.shows("id:plugin-setting-select-AlphaTool-4")).toBe(true);
  expect(app.shows("id:plugin-setting-select-AlphaTool-5")).toBe(true);
  expect(app.shows("id:plugin-setting-input-AlphaTool-6")).toBe(true);
  expect(app.texts()).toContain("AlphaTool");
  expect(app.texts()).toContain("游戏内代理（圣遗物穿戴）");
  expect(app.texts()).toContain("v2.0");
  for (const invalid of ["MissingIni", "MissingDll", "TwoDlls", "UnsafeFile"]) {
    expect(app.shows(`id:plugin-row-${invalid}`)).toBe(false);
  }
  // Load log tab projects the skipped invalid directories.
  await app.press("id:plugin-inspector-tab-log");
  expect(app.shows("id:plugin-load-skipped-count >> text:4")).toBe(true);
  await app.press("id:plugin-inspector-tab-config");

  // Newly discovered plugins default ON; toggling preserves DLL bytes on disk and persists.
  expect(app.viewStyle("id:plugin-toggle-AlphaTool")?.backgroundColor).toBe(onSwitchColor);
  expect(app.viewStyle("id:plugin-toggle-ZedPlugin")?.backgroundColor).toBe(onSwitchColor);

  await app.press("id:plugin-toggle-ZedPlugin");
  expect(app.viewStyle("id:plugin-toggle-ZedPlugin")?.backgroundColor).toBe(offSwitchColor);
  await app.press("验插件盘");
  expect(app.texts().some((line) => line.includes("zed_dll=true") && line.includes("db_exists=true"))).toBe(true);

  await app.press("重新打开启动器");
  await app.press("id:nav-plugins");
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(onSwitchColor);
  expect(app.viewStyle("id:plugin-toggle-ZedPlugin")?.backgroundColor).toBe(offSwitchColor);
  expect(app.viewStyle("id:plugin-toggle-AlphaTool")?.backgroundColor).toBe(onSwitchColor);

  // Toggling master OFF keeps the read-only plugin list without confirmation and persists across restarts.
  await app.press("id:plugins-injection-switch");
  expect(app.shows("id:plugins-confirm-dialog")).toBe(false);
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugin-row-AlphaTool")).toBe(true);

  await app.press("重新打开启动器");
  await app.press("id:nav-plugins");
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.shows("id:plugin-row-AlphaTool")).toBe(true);
  expect(app.viewStyle("id:plugins-injection-switch")?.backgroundColor).toBe(offSwitchColor);

  // Re-enabling master via confirmation keeps prior per-plugin toggle states.
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offSwitchColor,
  );
  expect(app.shows("id:plugins-management-area")).toBe(true);
  expect(app.viewStyle("id:plugin-toggle-ZedPlugin")?.backgroundColor).toBe(offSwitchColor);
  expect(app.viewStyle("id:plugin-toggle-AlphaTool")?.backgroundColor).toBe(onSwitchColor);

  // Deleting removes folder and clears prior OFF toggle state if plugin dir is added again later.
  await app.press("id:plugin-row-AlphaTool");
  await app.press("id:plugin-toggle-AlphaTool");
  expect(app.viewStyle("id:plugin-toggle-AlphaTool")?.backgroundColor).toBe(offSwitchColor);
  await app.press("id:plugin-delete-AlphaTool");
  await app.press("id:plugins-delete-confirm");
  expect(app.shows("id:plugin-row-AlphaTool")).toBe(false);
  await app.press("验插件盘");
  expect(app.texts().some((line) => line.includes("alpha_exists=false"))).toBe(true);

  await app.press("补Alpha");
  await app.press("id:nav-home");
  await app.press("id:nav-plugins");
  expect(app.shows("id:plugin-row-AlphaTool")).toBe(true);
  expect(app.viewStyle("id:plugin-toggle-AlphaTool")?.backgroundColor).toBe(onSwitchColor);
});

test("edits plugin settings inline and saves each control to config.ini without losing its format", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-plugins");
  const offColor = app.viewStyle("id:plugins-injection-switch")?.backgroundColor;
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  await app.waitUntil(
    () => app.viewStyle("id:plugins-injection-switch")?.backgroundColor !== offColor,
  );
  await app.setLifecycle("background");
  await app.press("放插件");
  await app.setLifecycle("active");

  await app.press("id:plugin-row-AlphaTool");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-AlphaTool"));
  expect(app.shows("id:plugin-settings-grid-AlphaTool")).toBe(true);
  const panelCopy = app.texts().join("\n");
  for (const technical of ["[Fps]", "[General]", "Type=", "Value=", "Options=", "boolean", "integer"]) {
    expect(panelCopy).not.toContain(technical);
  }
  expect(panelCopy).toContain("帧率上限");
  expect(panelCopy).toContain("解锁后的最高帧率");
  expect(panelCopy).toContain("极速");
  expect(panelCopy).toContain("A 键");

  // Every control writes its own section immediately, with no save button.
  await app.clear("id:plugin-setting-input-AlphaTool-0");
  await app.type("id:plugin-setting-input-AlphaTool-0", "144");
  await app.press("id:plugin-setting-switch-AlphaTool-1");
  await app.clear("id:plugin-setting-input-AlphaTool-2");
  await app.type("id:plugin-setting-input-AlphaTool-2", "2.5");
  await app.clear("id:plugin-setting-input-AlphaTool-3");
  await app.type("id:plugin-setting-input-AlphaTool-3", "F9");
  await app.press("id:plugin-setting-select-AlphaTool-4");
  await app.press("id:plugin-setting-option-AlphaTool-4-1");
  expect(app.texts()).toContain("稳定");
  // The gamepad enum keeps all 16 controller key presets intact.
  await app.press("id:plugin-setting-select-AlphaTool-5");
  await app.waitFor("id:plugin-setting-popup-AlphaTool-5");
  for (let option = 0; option < 16; option += 1) {
    expect(app.shows(`id:plugin-setting-option-AlphaTool-5-${option}`)).toBe(true);
  }
  await app.press("id:plugin-setting-option-AlphaTool-5-1");
  expect(app.texts()).toContain("B 键");
  await app.clear("id:plugin-setting-input-AlphaTool-6");
  await app.type("id:plugin-setting-input-AlphaTool-6", "更新文本");
  // Broken enum metadata falls back to a text input.
  expect(app.shows("id:plugin-setting-input-AlphaTool-7")).toBe(true);
  await app.clear("id:plugin-setting-input-AlphaTool-7");
  await app.type("id:plugin-setting-input-AlphaTool-7", "覆盖");

  await app.press("验配置");
  expect(app.texts()).toContain(
    "插件配置：bom=true crlf=true comment=true fps=144 boost=0 rate=2.5 hotkey=F9 mode=stable pad=B note=更新文本 broken=覆盖",
  );

  // Selecting another plugin and returning reloads the updated values from disk.
  await app.press("id:plugin-row-ZedPlugin");
  await app.press("id:plugin-row-AlphaTool");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-AlphaTool"));
  expect(app.value("id:plugin-setting-input-AlphaTool-0")).toBe("144");
  expect(app.value("id:plugin-setting-input-AlphaTool-2")).toBe("2.5");
  expect(app.value("id:plugin-setting-input-AlphaTool-6")).toBe("更新文本");

  // Restarting the launcher keeps reading the same saved configuration.
  await app.press("重新打开启动器");
  await app.press("id:nav-plugins");
  await app.waitUntil(() => app.shows("id:plugin-settings-panel-AlphaTool"));
  expect(app.value("id:plugin-setting-input-AlphaTool-0")).toBe("144");
  expect(app.value("id:plugin-setting-input-AlphaTool-6")).toBe("更新文本");
  expect(app.texts()).toContain("稳定");
  expect(app.texts()).toContain("B 键");
});

test("shows all seven Beijing dates including unchecked days on the sign-in calendar", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await openAccount(app);
  await authorize(app);
  await app.waitFor("社区签到：已签到", { timeout: 8000 });
  expect(app.shows("id:community-sign-in-cell-1970-01-02 >> text:今日")).toBe(true);
  expect(app.shows("id:community-sign-in-cell-1970-01-02")).toBe(true);
  expect(app.shows("id:community-sign-in-cell-1970-01-01")).toBe(true);
  expect(app.shows("id:community-sign-in-cell-1969-12-27")).toBe(true);
  expect(app.shows("id:community-sign-in-day-1970-01-02")).toBe(false);
  await openCommunityCalendar(app);
  const calendarTable = findAccessibilityNode(
    app,
    "table",
    "社区签到近 7 日明细",
  );
  expect(calendarTable?.role).toBe("table");
  const calendarNodes = accessibilityNodes(calendarTable ?? null);
  for (const column of ["日期", "签到状态", "当日奖励", "累计"]) {
    expect(
      calendarNodes.some(
        (node) => node.role === "columnheader" && node.name === column,
      ),
    ).toBe(true);
  }
  expect(
    calendarNodes.some(
      (node) =>
        node.role === "row" &&
        accessibilityNodes(node).some(
          (cell) => cell.role === "cell" && cell.name.includes("1970-01-02"),
        ),
    ),
  ).toBe(true);
  for (const [date, status, reward] of [
    ["1970-01-02", "已领取", "30 米游币"],
    ["1970-01-01", "未检查", "未知"],
    ["1969-12-31", "未检查", "未知"],
    ["1969-12-30", "未检查", "未知"],
    ["1969-12-29", "未检查", "未知"],
    ["1969-12-28", "未检查", "未知"],
    ["1969-12-27", "未检查", "未知"],
  ] as const) {
    await expectCommunityDay(app, date, status, reward);
  }
  expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:今日")).toBe(true);
  expect(app.shows("id:community-sign-in-day-1970-01-02 >> text:近 7 日 1 天")).toBe(true);

  await app.press("模拟签到网络失败");
  await app.press("模拟签到跨日");
  await app.waitFor("社区签到：失败，无法连接米游社", { timeout: 8000 });
  await expectCommunityDay(app, "1970-01-03", "失败", "未领取");
  await app.press("模拟签到已完成但奖励未确认");
  await app.press("模拟签到跨日");
  await app.press("模拟签到跨日");
  await app.waitUntil(
    () => app.shows("id:community-sign-in-day-1970-01-05 >> text:已签到"),
    { timeout: 8000 },
  );
  for (const [date, status, reward] of [
    ["1970-01-05", "已签到", "领取待确认"],
    ["1970-01-04", "未检查", "未知"],
    ["1970-01-03", "失败", "未领取"],
    ["1970-01-02", "已领取", "30 米游币"],
    ["1970-01-01", "未检查", "未知"],
    ["1969-12-31", "未检查", "未知"],
    ["1969-12-30", "未检查", "未知"],
  ] as const) {
    await expectCommunityDay(app, date, status, reward);
  }
  expect(app.shows("id:community-sign-in-day-1969-12-29")).toBe(false);
});

test("opens removal and history dialogs and keeps cancel safe", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 960 });
  await openAccount(app);
  await authorize(app);
  await waitCommunityRequests(app, 1);
  expect(app.texts()).toContain("签到请求次数：1");

  if (!app.shows("id:account-remove-account")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-remove-account");
  }
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  expect(app.texts()).toContain("移除米哈游账号 10001？");
  expect(findAccessibilityNode(app, "header", "移除米哈游账号 10001？")?.level).toBe(2);
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(true);
  await app.keyboard.press("enter");
  await app.waitFor("id:account-removal-dialog", { state: "gone" });
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  expect(
    app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
  ).toBe(true);

  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  await app.press("account-removal-confirm");
  await app.waitFor("尚未保存米哈游账号", { timeout: 8000 });
  await waitReceipt(app, "已移除米游社授权，游戏记录已保留。", 8000);

  await app.press("模拟签到跨日");
  await app.press("模拟休眠恢复");
  await app.wait(3000);
  expect(app.texts()).toContain("签到请求次数：1");

  await openAccountSpaces(app);
  expect(app.shows("id:account-active-uid >> text:UID 123456789")).toBe(true);
  await app.type("game-uid", "987654321");
  await app.press("id:account-create-uid");
  await app.waitUntil(
    () => app.shows("id:account-active-uid >> text:UID 987654321"),
    { timeout: 8000 },
  );
  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  expect(app.texts()).toContain("删除 UID 987654321 的历史记录？");
  expect(app.texts()).not.toContain("已清除 UID 987654321 的本机历史记录");

  await app.press("profile-history-delete-cancel");
  await app.waitFor("id:profile-history-delete-dialog", {
    state: "gone",
    timeout: 5000,
  });
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 987654321 的本机历史记录");

  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  await app.press("profile-history-delete-confirm");
  await waitReceipt(app, "已清除 UID 987654321 的本机历史记录", 8000);
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 987654321 的本机历史记录");
  await openAccountSpaces(app);
  expect(app.shows("id:account-clear-history-uid-987654321")).toBe(true);
});

test("clears playtime only after the cancel-first confirmation and restarts running or idle sessions", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("fixture-playtime-controls");
  await app.press("选择：C:/原神");
  await app.press("确认保存目录");
  await app.press("游戏管理");
  expect(app.shows("id:playtime-empty")).toBe(true);
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);
  await app.press("fixture-playtime-start");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");

  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");
  expect(app.shows("id:playtime-empty")).toBe(false);

  // Playtime analysis is expanded by default, so the low-weight clear action is visible.
  await app.waitFor("id:playtime-clear");
  expect(app.shows("id:playtime-session-filter-all >> text:全部 (1)")).toBe(true);
  expect(app.shows("id:playtime-session-filter-week >> text:近 7 天")).toBe(true);
  expect(app.shows("id:playtime-session-filter-cross >> text:跨日会话")).toBe(true);
  expect(app.shows("id:playtime-metric-average")).toBe(true);

  // The first press only opens the confirmation; its default answer cancels it.
  await app.press("id:playtime-clear");
  expect(app.shows("id:playtime-clear-dialog")).toBe(true);
  expect(app.texts()).toContain("确认清空全部游玩记录？");
  expect(app.texts()).toContain(
    "将永久删除本机保存的所有游玩时长、每日统计与会话明细；若当前正在游戏中，本次计时将从当前时刻重新累计。此操作不影响各游戏 UID 的数据或米游社授权。",
  );
  expect(app.texts()).toContain("1 次");
  await app.press("id:playtime-clear-cancel");
  expect(app.shows("id:playtime-clear-dialog")).toBe(false);
  expect(app.texts()).toContain("1 次");

  // Clearing while the game runs restarts the live session at the clear moment.
  await app.press("fixture-playtime-start");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");

  await app.press("id:playtime-clear");
  await app.press("id:playtime-clear-confirm");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  expect(app.shows("id:playtime-metric-total-value")).toBe(true);
  expect(app.texts()).toContain("1 次");
  expect(app.shows("id:playtime-empty")).toBe(false);

  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");
  expect(app.texts()).toContain("1 分");
  expect(app.texts()).toContain("1 次");

  // The cleared-and-restarted history survives a launcher restart.
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");

  // Clearing while idle leaves an empty state that also survives a restart.
  await app.press("id:playtime-clear");
  await app.press("id:playtime-clear-confirm");
  await app.waitFor("暂无游玩记录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("暂无游玩记录");
  expect(app.texts()).not.toContain("0 次");
});

test("keeps playtime after removing the account and deleting a UID's history", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("fixture-playtime-controls");
  await createUidSpace(app, "987654321");
  await authorize(app);
  await waitCommunityRequests(app, 1);

  await app.press("fixture-playtime-start");
  await app.press("游戏管理");
  await app.waitFor("游戏中 · 本次已玩 0 分");
  await app.press("fixture-playtime-advance");
  await app.waitFor("游戏中 · 本次已玩 1 分");
  await app.press("fixture-playtime-stop");
  await app.waitFor("未运行");
  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");
  await app.waitFor("id:playtime-sessions-table");
  const playtimeTable = findAccessibilityNode(app, "table", "近期游玩会话");
  expect(playtimeTable?.role).toBe("table");
  const playtimeNodes = accessibilityNodes(playtimeTable ?? null);
  for (const column of ["开始时间", "结束时间", "持续时长"]) {
    expect(
      playtimeNodes.some(
        (node) => node.role === "columnheader" && node.name === column,
      ),
    ).toBe(true);
  }
  expect(
    playtimeNodes.some(
      (node) =>
        node.role === "row" &&
        accessibilityNodes(node).some((cell) => cell.role === "cell"),
    ),
  ).toBe(true);

  await openAccount(app);
  if (!app.shows("id:account-remove-account")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-remove-account");
  }
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  expect(app.texts()).toContain("移除米哈游账号 10001？");
  await app.press("account-removal-cancel");
  await app.waitFor("id:account-removal-dialog", { state: "gone" });
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  await app.press("id:account-remove-account");
  await app.waitFor("id:account-removal-dialog");
  await app.press("account-removal-confirm");
  await app.waitFor("尚未保存米哈游账号", { timeout: 8000 });

  await app.press("游戏管理");
  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");

  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  expect(app.texts()).toContain("删除 UID 987654321 的历史记录？");
  await app.press("profile-history-delete-cancel");
  await app.waitFor("id:profile-history-delete-dialog", { state: "gone" });
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  await openAccountSpaces(app);
  await app.press("id:account-clear-history-uid-987654321");
  await app.waitFor("id:profile-history-delete-dialog");
  await app.press("profile-history-delete-confirm");
  await waitReceipt(app, "已清除 UID 987654321 的本机历史记录", 8000);

  await app.press("游戏管理");
  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("1 分");
  expect(app.texts()).toContain("1 次");
});

test("keeps ordinary launch, full path confirmation, and data pages usable in a narrow window", async () => {
  const app = await open(".", { width: 520, height: 720, colorScheme: "light", clock: {} });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.setViewport(520, 720);

  const longPath = String.raw`D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game`;
  expect(app.texts()).toContain(longPath);
  await app.press("确认保存目录");
  expect(app.texts()).toContain("启动游戏");
  await app.press("启动游戏");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain(`请求启动：${longPath}`);
  // 内置抓包在登录后异步落库；等本次同步收尾再切换页面，避免与重排竞争。
  await app.waitUntil(() => app.texts().some(line => line.includes("本次同步已结束")));
  await closeNotificationCenter(app);
  await dismissLaunchToast(app);

  await app.press("id:launcher-theme-toggle");
  await app.press("id:launcher-sidebar-toggle");
  expect(app.shows("id:launcher-topbar >> label:展开侧栏")).toBe(true);
  expect(app.shows("id:launcher-topbar >> label:切换浅色模式")).toBe(true);

  await app.press("id:nav-profile");
  await openAccount(app);
  expect(app.shows("id:launcher-page-title >> text:账号管理")).toBe(true);
  await openAccountSpaces(app);
  await app.clear("game-uid");
  await app.type("game-uid", "123456789");
  await app.press("id:account-create-uid");
  await app.waitFor("id:account-spaces-panel", { state: "gone" });
  await app.press("id:nav-profile");
  expect(app.shows("id:launcher-page-title >> text:已拥有角色")).toBe(true);
  await app.waitFor("UID 123456789", { timeout: 8000 });
  expect(app.texts()).toContain("UID 123456789");

  await app.press("id:nav-settings");
  expect(app.shows("id:launcher-page-title >> text:系统设置")).toBe(true);
  expect(app.spanStyle("id:theme-option-dark >> text:深色").fontWeight).toBe(500);
  expect(app.spanStyle("id:sidebar-option-collapsed >> text:仅图标").fontWeight).toBe(500);
});

test("verifies game files, lists each issue, and repairs only the problem files", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("校验并修复游戏文件");
  expect(app.shows("id:game-verify-task-card")).toBe(true);

  await app.press("模拟校验发现问题");
  await app.press("模拟修复成功");
  await app.press("开始校验");
  await app.waitFor("共检查 4 个文件：缺失 1，大小不符 0，内容不一致 1");
  expect(app.shows("id:game-verify-issues-content")).toBe(true);
  expect(app.shows("id:game-verify-issues-table")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:缺失")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:内容不一致")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:data.bin")).toBe(true);
  expect(app.texts()).toContain("发现 2 个问题文件，可以修复");

  await app.press("修复 2 个问题文件");
  await app.waitFor("修复完成：已修复 2 个文件，重新校验全部通过");
  expect(app.texts()).toContain("共检查 4 个文件：缺失 0，大小不符 0，内容不一致 0，全部完整，无需修复");
  expect(app.texts()).not.toContain("修复 2 个问题文件");
  expect(app.shows("id:game-verify-issues-content")).toBe(false);

  // A clean scan says so explicitly and offers no repair.
  await app.press("模拟校验无问题");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("开始校验");
  await app.waitFor("校验通过，全部文件完整，无需修复");
  expect(app.texts()).toContain("共检查 4 个文件：缺失 0，大小不符 0，内容不一致 0，全部完整，无需修复");
  expect(app.texts()).not.toContain("修复 2 个问题文件");
});

test("filters verification issues by missing, size mismatch and content mismatch", async () => {
  const app = await open(".", { clock: {}, width: 1440, height: 1000 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验三类问题");
  await app.press("开始校验");
  await app.waitFor("共检查 5 个文件：缺失 1，大小不符 1，内容不一致 1");
  expect(app.shows("id:game-verify-issues-table")).toBe(true);
  expect(app.shows("id:game-verify-issue-filter-all >> text:全部 (3)")).toBe(true);
  expect(app.shows("id:game-verify-issue-filter-missing >> text:缺失 (1)")).toBe(true);
  expect(app.shows("id:game-verify-issue-filter-size >> text:大小不符 (1)")).toBe(true);
  expect(app.shows("id:game-verify-issue-filter-hash >> text:内容不一致 (1)")).toBe(true);
  const issueFilterIds = [
    "game-verify-issue-filter-all",
    "game-verify-issue-filter-missing",
    "game-verify-issue-filter-size",
    "game-verify-issue-filter-hash",
  ];
  const issueFilters = issueFilterIds.map((id) => {
    const box = app.layout(`id:${id}`);
    if (!box) throw new Error(`missing layout: ${id}`);
    expect(box.height).toBe(28);
    return box;
  });
  expect(Math.abs(app.layout("id:game-verify-issue-filters")!.x - issueFilters[0].x)).toBeLessThanOrEqual(0.5);
  for (let index = 1; index < issueFilters.length; index++) {
    const previous = issueFilters[index - 1];
    const current = issueFilters[index];
    expect(Math.abs(current.y - previous.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(current.x - (previous.x + previous.width) - 8)).toBeLessThanOrEqual(1);
  }
  const allIssueLabel = app.spanStyle("id:game-verify-issue-filter-all >> text:全部 (3)");
  expect(allIssueLabel.fontSize).toBe(12);
  expect(allIssueLabel.fontWeight).toBe(500);
  expect(allIssueLabel.color.toLowerCase()).toBe(`${LIGHT.navActiveInk.toLowerCase()}ff`);
  expect(app.viewStyle("id:game-verify-issue-filter-all")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.navActiveBg.toLowerCase()}ff`,
  );
  expect(app.shows("id:game-verify-issue-filter-counts")).toBe(false);
  await app.press("id:game-verify-issue-filter-size");
  expect(app.shows("id:game-verify-issues-table >> text:sized.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(false);
  expect(app.shows("id:game-verify-issues-table >> text:data.bin")).toBe(false);
  await app.press("id:game-verify-issue-filter-missing");
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:sized.bin")).toBe(false);
  await app.press("id:game-verify-issue-filter-hash");
  expect(app.shows("id:game-verify-issues-table >> text:data.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(false);
  await app.press("id:game-verify-issue-filter-all");
  expect(app.shows("id:game-verify-issues-table >> text:missing.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:sized.bin")).toBe(true);
  expect(app.shows("id:game-verify-issues-table >> text:data.bin")).toBe(true);
});

test("preloads without installing, then installs staged resources after release", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("预下载更新");
  expect(app.shows("id:game-preload-task-card")).toBe(true);

  await app.press("检查预下载");
  await app.waitFor("当前版本 7.2.0 → 预下载版本 7.3.0（约 100 B），官方当前版本 7.2.0");
  expect(app.texts()).toContain("可预下载 7.3.0，下载完成后不会立即安装");

  await app.press("开始预下载");
  await app.waitFor("暂停预下载");
  await app.press("模拟预下载完成");
  await app.waitFor("预下载完成：7.3.0 已下载到暂存区，尚未安装，等待正式发布");
  // Downloaded is not installed: no install offer, no completion claim.
  expect(app.texts()).not.toContain("安装更新");
  expect(app.texts()).not.toContain("已安装到 7.3.0");

  await app.press("模拟预下载已发布");
  await app.press("检查预下载");
  await app.waitFor("7.3.0 已正式发布，预下载资源可直接安装（不会重复下载）");

  await app.press("安装更新");
  await app.waitFor("已安装到 7.3.0");
});

test("restores a paused preload after restart and cleans up expired staging", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("预下载更新");

  await app.press("检查预下载");
  await app.waitFor("可预下载 7.3.0，下载完成后不会立即安装");
  await app.press("开始预下载");
  await app.waitFor("暂停预下载");
  await app.press("暂停预下载");
  await app.waitFor("预下载已暂停，已下载部分保留在暂存区，可继续下载（尚未写入游戏文件）");

  // A restart restores the paused task for manual resume only.
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("有未完成的预下载，等待手动继续");

  await app.press("模拟预下载完成");
  await app.press("继续预下载");
  await app.waitFor("预下载完成：7.3.0 已下载到暂存区，尚未安装，等待正式发布");

  await app.press("模拟预下载过期");
  await app.press("检查预下载");
  await app.waitFor("预下载资源已过期：官方已不再提供 7.3.0（官方当前版本 7.4.0），可清理暂存后重新检查");

  await app.press("清理预下载");
  await app.press("id:game-preload-clear-confirm");
  await app.waitFor("预下载暂存已清理");
  expect(app.texts()).not.toContain("预下载版本 7.3.0");
  await app.press("id:launcher-notifications-toggle");
  await app.waitFor("id:launcher-notification-center");
  await app.waitFor("id:game-receipt-preload-clear");
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
});

test("shares the elevation restart prompt and recovery with incremental updates", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("增量更新");

  await app.press("模拟修复需要管理员权限");
  await app.press("检查并更新");
  await app.waitUntil(() =>
    app.texts().some(text => text.includes("当前目录需要管理员权限才能更新")),
  );
  expect(app.texts()).toContain("以管理员身份重启启动器");
  expect(app.texts()).not.toContain("检查并更新");

  await app.press("以管理员身份重启启动器");
  await app.waitFor("正在以管理员身份重启启动器…");
  await app.press("取消");
  await app.waitFor("已取消管理员权限更新，未修改任何游戏文件，可重新检查并更新");
  expect(app.texts()).toContain("检查并更新");

  await app.press("检查并更新");
  await app.waitUntil(() =>
    app.texts().some(text => text.includes("当前目录需要管理员权限才能更新")),
  );
  await app.press("以管理员身份重启启动器");
  await app.waitFor("正在以管理员身份重启启动器…");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("有未完成的增量更新，等待手动继续");

  await app.press("模拟修复成功");
  await app.press("继续下载更新");
  await app.waitFor("已更新到 7.3.0");
});


test("shares the elevation restart prompt and recovery with preload", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("预下载更新");

  await app.press("模拟修复需要管理员权限");
  await app.press("检查预下载");
  await app.waitFor("可预下载 7.3.0，下载完成后不会立即安装");
  await app.press("开始预下载");
  await app.waitUntil(() =>
    app.texts().some(text => text.includes("当前目录需要管理员权限才能预下载")),
  );
  expect(app.texts()).toContain("以管理员身份重启启动器");
  expect(app.texts()).not.toContain("开始预下载");

  await app.press("以管理员身份重启启动器");
  await app.waitFor("正在以管理员身份重启启动器…");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("有未完成的预下载，等待手动继续");

  await app.press("模拟修复成功");
  await app.press("继续预下载");
  await app.waitFor("暂停预下载");
  await app.press("模拟预下载完成");
  await app.waitFor("预下载完成：7.3.0 已下载到暂存区，尚未安装，等待正式发布");

  await app.press("清理预下载");
  await app.press("id:game-preload-clear-confirm");
  await app.waitFor("预下载暂存已清理");
  await app.press("检查预下载");
  await app.waitFor("可预下载 7.3.0，下载完成后不会立即安装");
  await app.press("模拟修复需要管理员权限");
  await app.press("开始预下载");
  await app.waitUntil(() =>
    app.texts().some(text => text.includes("当前目录需要管理员权限才能预下载")),
  );
  await app.press("取消");
  await app.waitFor("已取消管理员权限预下载，未修改任何游戏文件，可重新检查预下载");
  expect(app.texts()).toContain("检查预下载");
});

test("classifies character banner five stars from the game pack schedule", async () => {
  const app = await open(".", { clock: {}, width: 1200, height: 1600 });
  await createUidSpace(app, "123456789");
  await app.press("模拟祈愿记录");
  await app.waitFor("已写入祈愿样本");
  await app.press("重新打开启动器");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  await app.waitFor("id:wish-pool-character-progress");
  await app.waitFor("id:wish-progress-row-character-6");
  expect(app.shows("id:wish-pool-character-stats")).toBe(true);
  expect(app.shows("id:wish-pool-character-progress-toggle")).toBe(false);

  const texts = app.texts();
  // Historical single UP: 刻晴 inside 1.3, plus the standard 琴 in the same
  // window. Regular dual banners: the 301 米提亚 and 400 芙宁娜 pages, plus
  // another standard 琴. Beyond the known schedule: 神里绫华 falls back to
  // UP while standard 琴 is off-banner.
  expect(texts.filter(text => text === "up!").length).toBe(4);
  expect(texts.filter(text => text === "歪").length).toBe(3);
  expect(texts.some(text => text.includes("小保底不歪率"))).toBe(true);
  expect(texts.some(text => text.includes("当前"))).toBe(true);
  expect(app.shows("id:wish-detail-row-900000000000000001 >> text:角色池")).toBe(true);
});

test("shows a rolled-back repair failure without marking it complete", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验发现问题");
  await app.press("模拟修复失败回退");
  await app.press("开始校验");
  await app.waitFor("发现 2 个问题文件，可以修复");
  await app.press("修复 2 个问题文件");
  await app.waitFor("修复失败：写入 data.bin 失败。已回退到修复前状态，可重新校验或重试修复");
  expect(app.texts()).toContain("修复失败：写入 data.bin 失败。已回退到修复前状态，可重新校验或重试修复");
  expect(app.texts()).not.toContain("重新校验全部通过");
  // The failure never pins the card: verifying again is still offered.
  expect(app.texts().filter(text => text === "开始校验").length).toBeGreaterThan(0);
});

test("keeps verification available after a repair failed before writing", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验发现问题");
  await app.press("模拟修复拒绝访问");
  await app.press("开始校验");
  await app.waitFor("发现 2 个问题文件，可以修复");
  await app.press("修复 2 个问题文件");
  await app.waitUntil(() => app.texts().some(text => text.includes("拒绝访问：当前用户没有该目录或文件的写入权限")));
  expect(app.texts().some(text => text.includes("请以管理员身份重启启动器"))).toBe(true);
  expect(app.texts()).not.toContain("os error 5");

  await app.press("开始校验");
  await app.waitFor("发现 2 个问题文件，可以修复");
});

test("prompts for an administrator restart when the game directory needs elevation", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验发现问题");
  await app.press("模拟修复需要管理员权限");
  await app.press("开始校验");
  await app.waitFor("发现 2 个问题文件，可以修复");
  await app.press("修复 2 个问题文件");
  await app.waitUntil(() => app.texts().some(text => text.includes("当前目录需要管理员权限才能修复 2 个问题文件")));
  expect(app.texts()).toContain("以管理员身份重启启动器");
  expect(app.texts()).not.toContain("修复 2 个问题文件");
  expect(app.texts()).not.toContain("开始校验");

  await app.press("以管理员身份重启启动器");
  await app.waitFor("正在以管理员身份重启启动器…");

  // Declining keeps the card usable: verification is offered again.
  await app.press("取消");
  await app.waitFor("已取消管理员权限修复，未修改任何游戏文件，可重新校验");
  expect(app.texts()).toContain("开始校验");
});

test("restores a repair waiting for elevation after the elevated restart", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.press("模拟校验发现问题");
  await app.press("模拟修复需要管理员权限");
  await app.press("开始校验");
  await app.waitFor("发现 2 个问题文件，可以修复");
  await app.press("修复 2 个问题文件");
  await app.waitUntil(() => app.texts().some(text => text.includes("当前目录需要管理员权限才能修复 2 个问题文件")));
  await app.press("以管理员身份重启启动器");
  await app.waitFor("正在以管理员身份重启启动器…");

  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("有未完成的修复，等待手动继续");
  await app.press("模拟修复成功");
  await app.press("继续修复");
  await app.waitFor("修复完成：已修复 2 个文件，重新校验全部通过");
});

test("persists the administrator launch switch and records a declined UAC once", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("id:nav-settings");
  await app.waitFor("当前以普通权限运行。");
  expect(app.texts()).toContain("管理员启动");
  expect(app.texts()).toContain("管理员重启次数：0");
  expect(app.shows("id:startup-admin-label >> text:管理员启动")).toBe(true);
  const adminLabel = app.layout("id:startup-admin-label");
  const adminSwitch = app.layout("id:startup-launch-as-admin");
  if (!adminLabel || !adminSwitch) {
    throw new Error("startup admin label or switch layout missing");
  }
  expect(adminLabel.width).toBeLessThanOrEqual(96.5);
  expect(adminLabel.height).toBeLessThanOrEqual(28);
  expect(adminLabel.x + adminLabel.width).toBeLessThanOrEqual(adminSwitch.x);
  expect(
    Math.abs(
      adminLabel.y + adminLabel.height / 2 - (adminSwitch.y + adminSwitch.height / 2),
    ),
  ).toBeLessThanOrEqual(2);

  await app.press("模拟取消管理员启动");
  await app.press("id:startup-launch-as-admin");
  await app.press("id:nav-settings");
  await waitReceipt(app, "已取消提权，当前以普通权限运行。");
  expect(app.texts()).toContain("管理员重启次数：1");
  await app.wait(500);
  expect(app.texts()).toContain("管理员重启次数：1");

  await app.press("id:startup-admin-restart");
  await app.waitFor("管理员重启次数：2");

  // Reopening reads the saved switch and requests elevation once automatically.
  await app.press("模拟管理员启动成功");
  await app.press("重新打开启动器");
  await app.press("id:nav-settings");
  await app.waitFor("管理员重启次数：3");
  await waitReceipt(app, "正在请求以管理员身份重启启动器…");
  await app.wait(500);
  expect(app.texts()).toContain("管理员重启次数：3");
});

test("keeps login-item starts non-elevated and allows an explicit manual restart", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("id:nav-settings");
  await app.press("模拟取消管理员启动");
  await app.press("id:startup-launch-as-admin");
  await app.waitFor("管理员重启次数：1");

  await app.press("模拟管理员启动成功");
  await app.press("模拟开机自启启动");
  await app.press("重新打开启动器");
  await app.press("id:nav-settings");
  await app.waitFor("开机自启时保持普通权限，可手动重启提权。");
  expect(app.texts()).toContain("管理员重启次数：1");

  await app.press("id:startup-admin-restart");
  await waitReceipt(app, "正在请求以管理员身份重启启动器…");
  expect(app.texts()).toContain("管理员重启次数：2");
});

test("does not prompt when the launcher is already elevated", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("模拟已是管理员");
  await app.press("id:nav-settings");
  await app.press("id:startup-launch-as-admin");
  await app.press("id:nav-settings");
  await app.waitFor("当前已以管理员身份运行。");
  expect(app.texts()).toContain("管理员重启次数：0");
});

test("routes Settings directory and path receipts to the notification center", async () => {
  const app = await open(".", { width: 1040, height: 900 });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-storage");
  expect(app.count("id:settings-open-log-directory")).toBe(1);
  await app.press("id:settings-open-data-directory");
  await waitReceipt(app, "已在文件管理器中打开数据目录");
  await app.press("id:settings-open-log-directory");
  await waitReceipt(app, "已在文件管理器中打开日志文件夹");
  await app.press("id:settings-copy-data-directory");
  await waitReceipt(app, "已复制数据目录路径。");
  await app.press("id:settings-copy-log-directory");
  await waitReceipt(app, "已复制日志目录路径。");
  expect(app.shows("id:settings-data-message")).toBe(false);
  expect(app.shows("id:settings-notice")).toBe(false);
});
test("syncs wish records from the cache with progress, cancel and dedupe refresh", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "123450888");
  await app.press("id:nav-wishes");
  await app.waitFor("UID 123450888 暂无祈愿记录");
  expect(app.shows("id:wish-sync")).toBe(true);

  await app.press("id:wish-sync");
  await app.waitFor("id:wish-sync-progress");
  await app.waitUntil(() =>
    app.texts().some(text =>
      text.startsWith("正在同步") && text.includes("/5）") && text.includes("已获取"),
    ),
  );
  await app.press("id:wish-sync-cancel");
  await waitReceipt(app, "已取消同步祈愿记录，本次结果未写入");
  expect(app.shows("id:wish-sync-progress")).toBe(false);
  expect(app.shows("id:wish-overview")).toBe(false);

  await app.press("id:wish-sync");
  await waitReceipt(app, "已同步 UID 123450888 的祈愿记录：新增 3 条");
  expect(app.shows("id:wish-overview")).toBe(true);
  expect(app.texts()).toContain("祈愿统计 · 共 3 抽");
  expect(app.shows("id:wish-pool-character >> text:2 抽")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:1 抽")).toBe(true);
  expect(app.shows("id:wish-sync-progress")).toBe(false);

  expect(app.shows("id:wish-detail-row-9000000000000000001 >> text:神里绫华")).toBe(true);
  expect(app.shows("id:wish-detail-row-9000000000000000001 >> text:2025-10-05 10:00:00")).toBe(true);
  expect(app.shows("id:wish-detail-row-9000000000000000001 >> text:角色池")).toBe(true);

  await app.press("id:wish-sync");
  await waitReceipt(app, "已同步 UID 123450888 的祈愿记录：没有新增记录");
  expect(app.texts()).toContain("祈愿统计 · 共 3 抽");
  expect(app.texts().join("\n")).not.toContain("authkey");
});

test("hides wish sync without a UID and surfaces concise sync error states", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await app.press("id:nav-wishes");
  await app.waitFor("尚未选择游戏 UID");
  expect(app.shows("id:wish-sync")).toBe(false);
  expect(app.shows("id:wish-open-account")).toBe(true);
  await createUidSpace(app, "123450888");
  await app.press("id:nav-wishes");
  await app.waitFor("UID 123450888 暂无祈愿记录");
  expect(app.shows("id:wish-sync")).toBe(true);
  await app.press("id:wish-sync");
  await waitReceipt(app, "已同步 UID 123450888 的祈愿记录：新增 3 条");
  await app.waitFor("id:wish-header-meta");
  expect(app.texts().some(text => text.startsWith("UID 123450888"))).toBe(true);
  expect(app.texts()).toContain("祈愿统计 · 共 3 抽");

  await app.press("模拟祈愿同步未找到目录");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error"));
  expect(app.shows("id:wish-sync-error >> text:未找到游戏目录，请在游戏管理中选择正确的游戏目录")).toBe(true);

  await app.press("模拟祈愿同步未打开历史");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:未在游戏内打开祈愿历史记录，请在游戏内打开祈愿历史记录后重试"));

  await app.press("模拟祈愿同步链接过期");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:祈愿记录链接已过期，请在游戏内重新打开祈愿历史记录后重试"));

  await app.press("模拟祈愿同步请求频繁");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:请求过于频繁，请稍后重试"));

  await app.press("模拟祈愿同步网络异常");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:网络连接异常，请检查网络后重试"));

  await app.press("模拟祈愿同步UID不一致");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.texts().some(text =>
    text.includes("UID 123450999") && text.includes("UID 123450888") && text.includes("请先切换"),
  ));
  expect(app.shows("id:wish-sync-repair >> text:前往账号管理")).toBe(true);

  await app.press("模拟祈愿同步服务拒绝");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:祈愿服务返回异常（错误码 400001），请稍后重试"));

  await app.press("模拟祈愿同步响应异常");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:祈愿服务返回内容无法解析，请稍后重试"));

  await app.press("模拟祈愿同步HTTP异常");
  await app.press("id:wish-sync");
  await app.waitUntil(() => app.shows("id:wish-sync-error >> text:祈愿服务返回 HTTP 503，请稍后重试"));

  expect(app.texts()).toContain("祈愿统计 · 共 3 抽");
  expect(app.texts().join("\n")).not.toContain("authkey");
  expect(app.texts().join("\n")).not.toContain("fixture-wish-token");
  await app.press("模拟祈愿同步成功");
});

test("keeps wish sync progress across page switches and releases subscriptions", async () => {
  const app = await open(".", { clock: {}, width: 1040, height: 900 });
  await createUidSpace(app, "123450888");
  await app.press("id:nav-wishes");
  await app.press("id:wish-sync");
  await app.waitFor("id:wish-sync-progress");
  await app.press("id:nav-home");
  await app.press("id:nav-wishes");
  await waitReceipt(app, "已同步 UID 123450888 的祈愿记录：新增 3 条");
  expect(app.texts()).toContain("祈愿统计 · 共 3 抽");
});

test("persists dragged wish pool order across launcher reopen and resets from the more menu", async () => {
  const app = await open(".", { clock: {}, width: 1920, height: 1280 });
  await createUidSpace(app, "123450777");
  await app.press("模拟祈愿记录");
  await app.waitFor("已写入祈愿样本");
  await app.press("重新打开启动器");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  const order = () =>
    ["character", "weapon", "chronicled", "standard"]
      .map((key) => ({ key, x: app.layout(`id:wish-pool-${key}`)?.x ?? 0 }))
      .sort((left, right) => left.x - right.x)
      .map((item) => item.key);
  expect(order()).toEqual(["character", "weapon", "chronicled", "standard"]);
  await app.drag("id:wish-pool-character-grip", "id:wish-pool-standard");
  await app.waitUntil(
    () => order().join(",") === "weapon,chronicled,standard,character",
  );
  await app.press("重新打开启动器");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  expect(order()).toEqual(["weapon", "chronicled", "standard", "character"]);
  const pills = ["character", "weapon", "chronicled", "standard", "beginner"]
    .map((key) => ({ key, x: app.layout(`id:wish-filter-pool-${key}`)?.x ?? 0 }))
    .sort((left, right) => left.x - right.x)
    .map((item) => item.key);
  expect(pills).toEqual([
    "weapon",
    "chronicled",
    "standard",
    "character",
    "beginner",
  ]);
  await app.press("id:wish-more-open");
  await app.waitFor("id:wish-more-menu");
  await app.press("id:wish-more-reset-order");
  await app.waitUntil(
    () => order().join(",") === "character,weapon,chronicled,standard",
  );
});
