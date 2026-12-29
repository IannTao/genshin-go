//! Global session notification center: shell store, home/capture notices and
//! the 48px topbar bell popover. Other pages write receipts with
//! `pushNotification` and reveal the panel with `openNotificationCenter`.

import type { ViewRef } from "nsh";
import { Scroll, Text, View, signal } from "nsh";
import {
  NativeHomeGame,
  type HomeGameSnapshot,
} from "genshin-go/native";
import {
  Button,
  CountBadge,
  IconButton,
  PillBadge,
  Popover,
  StatusChip,
  StatusDot,
  SubtleCell,
} from "../design/components";
import { ICON_BELL } from "../design/icons";
import {
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_6,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";

const MAX_SESSION_NOTIFICATIONS = 30;
const NOTIFICATION_CENTER_WIDTH = 384;

export interface SessionNotification {
  id: number;
  tone: Tone;
  title: string;
  message: string;
  /** Local click time in `HH:mm:ss` form for this session. */
  time: string;
  unread: boolean;
  source?: string;
  testID?: string;
}

export interface SessionNotificationInput {
  tone: Tone;
  title: string;
  message: string;
  source?: string;
  testID?: string;
}

const sessionNotifications = signal<readonly SessionNotification[]>([]);
const centerOpen = signal(false);
let nextNotificationId = 1;

function clockLabel(): string {
  const now = new Date();
  const pad = (value: number) => (value < 10 ? `0${value}` : `${value}`);
  return `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
}

/**
 * Adds one session notification receipt at the top of the list and marks it
 * unread. Used by the shell launch/capture observer and by future pages that
 * need to report completed background actions.
 */
export function pushNotification(input: SessionNotificationInput): number {
  const id = nextNotificationId;
  nextNotificationId += 1;
  const item: SessionNotification = {
    id,
    tone: input.tone,
    title: input.title,
    message: input.message,
    time: clockLabel(),
    unread: true,
    source: input.source,
    testID: input.testID,
  };
  sessionNotifications.update((list) => {
    const next = [item, ...list];
    return next.length > MAX_SESSION_NOTIFICATIONS
      ? next.slice(0, MAX_SESSION_NOTIFICATIONS)
      : next;
  });
  return id;
}

/** Marks one notification as read. */
export function markNotificationRead(id: number) {
  sessionNotifications.update((list) =>
    list.map((item) => (item.id === id ? { ...item, unread: false } : item)),
  );
}

/** Marks every session notification as read. */
export function markAllNotificationsRead() {
  sessionNotifications.update((list) =>
    list.map((item) => (item.unread ? { ...item, unread: false } : item)),
  );
}

/** Clears every session notification receipt. */
export function clearSessionNotifications() {
  sessionNotifications.set([]);
}

/** Reads the current session notification list (tracked). */
export function currentSessionNotifications(): readonly SessionNotification[] {
  return sessionNotifications();
}

/** Reads the unread notification count (tracked). */
export function unreadNotificationCount(): number {
  return sessionNotifications().reduce(
    (count, item) => (item.unread ? count + 1 : count),
    0,
  );
}

/** Opens the topbar notification center. */
export function openNotificationCenter() {
  centerOpen.set(true);
}

/** Closes the topbar notification center. */
export function closeNotificationCenter() {
  centerOpen.set(false);
}

/** Toggles the topbar notification center. */
export function toggleNotificationCenter() {
  centerOpen.update((open) => !open);
}

/** Reads whether the topbar notification center is open (tracked). */
export function notificationCenterOpen(): boolean {
  return centerOpen();
}

/** Clears session notifications and closes the panel (tests/session reset). */
export function resetNotificationCenter() {
  clearSessionNotifications();
  centerOpen.set(false);
}

function snapshotTone(tone: string | undefined): Tone {
  switch (tone) {
    case "accent":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}

/**
 * Records launch and built-in capture transitions from consecutive Home/Game
 * bridge snapshots so navigating away from Home never drops the receipt.
 */
export function observeHomeGameSnapshot(
  previous: HomeGameSnapshot | null,
  next: HomeGameSnapshot,
) {
  if (previous === null) return;
  if (
    next.dailyNote.receipt != null &&
    next.dailyNote.receiptSeq > previous.dailyNote.receiptSeq
  ) {
    const receipt = next.dailyNote.receipt;
    pushNotification({
      tone: snapshotTone(receipt.tone),
      title: receipt.title,
      message: receipt.message,
      source: "daily-note",
      testID: "notification-daily-note",
    });
  }
  if (!previous.launch.launching && next.launch.launching) {
    pushNotification({
      tone: "neutral",
      title: "正在准备启动游戏",
      message:
        next.capture.phase === "preparing" && next.capture.message != null
          ? next.capture.message.message
          : "内置抓包正在初始化监听。",
      source: "launch",
      testID: "notification-launch-request",
    });
  }
  if (
    (next.launch.launching || previous.launch.launching) &&
    next.installation.message != null &&
    next.installation.message.message !== previous.installation.message?.message &&
    next.installation.message.tone !== "neutral"
  ) {
    const tone = snapshotTone(next.installation.message.tone);
    pushNotification({
      tone,
      title:
        tone === "danger"
          ? "启动游戏失败"
          : tone === "warning"
            ? "启动游戏已回退"
            : "已请求启动游戏",
      message: next.installation.message.message,
      source: "launch",
      testID:
        tone === "danger"
          ? "notification-launch-failed"
          : tone === "warning"
            ? "notification-launch-fallback"
            : "notification-launch-requested",
    });
  }
  const previousPhase = previous.capture.phase;
  const nextPhase = next.capture.phase;
  if (previousPhase !== "synchronizing" && nextPhase === "synchronizing") {
    pushNotification({
      tone: "accent",
      title: "游戏已启动 · 内置抓包同步中",
      message:
        next.capture.message?.message ?? "等待登录同步角色、背包与成就。",
      source: "capture",
      testID: "notification-capture-sync",
    });
  }
  if (
    previousPhase !== "idle" &&
    nextPhase === "idle" &&
    next.capture.message != null
  ) {
    const tone = snapshotTone(next.capture.message.tone);
    const title =
      tone === "danger"
        ? "内置抓包同步异常"
        : tone === "accent"
          ? "内置抓包同步完成"
          : tone === "warning"
            ? "内置抓包同步结束"
            : "内置抓包同步结束";
    pushNotification({
      tone,
      title,
      message: next.capture.message.message,
      source: "capture",
      testID: "notification-capture-finished",
    });
  }
}

function topbarBellTooltip(
  danger: boolean,
  live: boolean,
  unread: number,
): string {
  if (danger) return "通知中心（同步异常）";
  if (live) return "通知中心（同步进行中）";
  if (unread > 0) return `通知中心（${unread} 条未读）`;
  return "通知中心";
}

/**
 * Topbar notification bell + 384px flat popover. The trigger follows the
 * shared 36x36 IconButton contract; the popover reuses the shared Popover
 * primitive with 200ms enter / 150ms exit timing.
 */
export function NotificationCenter(props: {
  snapshot: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const anchor = signal<ViewRef | null>(null);
  const capture = () => props.snapshot().capture;
  const notifications = () => currentSessionNotifications();
  const unread = () => unreadNotificationCount();
  const live = () => {
    const phase = capture().phase;
    return phase === "preparing" || phase === "launching" || phase === "synchronizing";
  };
  const captureFailed = () =>
    capture().phase === "idle" && capture().message?.tone === "danger";
  const danger = () =>
    captureFailed() ||
    notifications().some((item) => item.unread && item.tone === "danger");
  const badgeCount = () =>
    danger() ? Math.max(1, unread()) : unread();
  const showLive = () => {
    const phase = capture().phase;
    return live() || (phase === "idle" && capture().message?.tone === "danger");
  };
  const liveTitle = () => {
    switch (capture().phase) {
      case "preparing":
        return "正在准备启动与内置抓包";
      case "launching":
        return "正在启动游戏";
      case "synchronizing":
        return "游戏已启动 · 内置抓包同步中";
      default:
        return "上次启动与同步异常";
    }
  };
  const liveDanger = () =>
    capture().phase === "idle" && capture().message?.tone === "danger";
  const liveMessage = () => capture().message?.message ?? "";
  const syncProgress = () => capture().progress;

  return (
    <>
      <View
        testID="launcher-notifications-trigger"
        style={{ width: 36, height: 36, position: "relative", flexShrink: 0 }}
      >
        <IconButton
          testID="launcher-notifications-toggle"
          icon={ICON_BELL}
          label="通知中心"
          tooltip={topbarBellTooltip(danger(), live(), unread())}
          expanded={notificationCenterOpen()}
          controlRef={(node) => anchor.set(node)}
          onPress={toggleNotificationCenter}
        />
        <If
          when={badgeCount() > 0}
          else={
            <If when={live()}>
              <View
                style={{
                  position: "absolute",
                  top: 6,
                  right: 6,
                  pointerEvents: "none",
                }}
              >
                <StatusDot testID="launcher-notifications-live-dot" tone="accent" size={8} />
              </View>
            </If>
          }
        >
          <View
            testID="launcher-notifications-badge"
            style={{
              position: "absolute",
              top: 4,
              right: 4,
              pointerEvents: "none",
            }}
          >
            <CountBadge
              testID="launcher-notifications-badge-count"
              textTestID="launcher-notifications-badge-text"
              label={`${badgeCount()}`}
              tone={danger() ? "danger" : "accent"}
            />
          </View>
        </If>
      </View>
      <Popover
        open={notificationCenterOpen()}
        onOpenChange={(open) => {
          if (open) openNotificationCenter();
          else closeNotificationCenter();
        }}
        anchor={anchor()}
        label="通知中心"
        testID="launcher-notification-center"
        placement="bottom"
        align="end"
        width={NOTIFICATION_CENTER_WIDTH}
        padding={0}
        style={{ gap: 0 }}
      >
        <View
          testID="notification-center-header"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
            paddingHorizontal: SPACE_3,
            paddingVertical: SPACE_2,
            backgroundColor: p().surface,
            borderBottomWidth: 1,
            borderBottomColor: p().border,
          }}
        >
          <Text
            role="header"
            accessibilityLevel={3}
            style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
          >
            通知中心
          </Text>
          <If when={unread() > 0}>
            <PillBadge
              testID="notification-center-unread"
              label={`${unread()} 未读`}
              tone="accent"
            />
          </If>
          <View style={{ flex: 1, minWidth: 0 }} />
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <Button
              testID="notification-center-mark-read"
              label="全部已读"
              variant="ghost"
              disabled={unread() === 0}
              onPress={markAllNotificationsRead}
              style={{
                minHeight: 28,
                paddingHorizontal: SPACE_2,
                paddingVertical: SPACE_1,
              }}
            />
            <Button
              testID="notification-center-clear"
              label="清空记录"
              variant="ghost"
              disabled={notifications().length === 0}
              onPress={clearSessionNotifications}
              style={{
                minHeight: 28,
                paddingHorizontal: SPACE_2,
                paddingVertical: SPACE_1,
              }}
            />
          </View>
        </View>
        <If when={showLive()}>
          <View
            testID="notification-center-live"
            style={{
              width: "100%",
              minWidth: 0,
              gap: SPACE_2,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_3,
              backgroundColor: liveDanger() ? p().dangerBg : p().subtleCellBg,
              borderBottomWidth: 1,
              borderBottomColor: liveDanger() ? p().dangerBorder : p().border,
            }}
          >
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <StatusDot
                testID="notification-center-live-dot"
                tone={liveDanger() ? "danger" : "accent"}
                size={8}
              />
              <Text
                testID="notification-center-live-title"
                style={{
                  flex: 1,
                  minWidth: 0,
                  fontSize: BODY,
                  fontWeight: "600",
                  color: liveDanger() ? p().dangerInk : p().ink,
                }}
              >
                {liveTitle()}
              </Text>
            </View>
            <If when={liveMessage() !== ""}>
              <Text
                testID="notification-center-live-message"
                style={{
                  width: "100%",
                  minWidth: 0,
                  fontSize: META,
                  color: liveDanger() ? p().dangerInk : p().bodyInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {liveMessage()}
              </Text>
            </If>
            <If when={live()}>
              <View
                testID="notification-center-sync-chips"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  gap: SPACE_1,
                }}
              >
                <StatusChip
                  label={syncProgress().uid ? "UID 已识别" : "UID 等待中"}
                  status={syncProgress().uid ? "done" : "pending"}
                  testID="notification-sync-chip-uid"
                />
                <StatusChip
                  label="已拥有角色"
                  status={syncProgress().roster ? "done" : "pending"}
                  testID="notification-sync-chip-roster"
                />
                <StatusChip
                  label="背包仓库"
                  status={syncProgress().inventory ? "done" : "pending"}
                  testID="notification-sync-chip-inventory"
                />
                <StatusChip
                  label="成就进度"
                  status={syncProgress().achievements ? "done" : "pending"}
                  testID="notification-sync-chip-achievements"
                />
              </View>
            </If>
            <If when={capture().phase === "preparing"}>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                <Button
                  testID="notification-center-skip-capture"
                  label="直接启动游戏"
                  variant="secondary"
                  onPress={() => props.apply(NativeHomeGame.skipCapture())}
                />
              </View>
            </If>
            <If when={capture().phase === "synchronizing"}>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                <Button
                  testID="notification-center-cancel-sync"
                  label="取消本次同步"
                  variant="secondary"
                  onPress={() => props.apply(NativeHomeGame.cancelSync())}
                />
              </View>
            </If>
          </View>
        </If>
        <If
          when={notifications().length === 0}
          else={
            <Scroll
              testID="notification-center-list-scroll"
              style={{ width: "100%", maxHeight: 360 }}
              contentStyle={{ gap: 0 }}
            >
              <View testID="notification-center-list" style={{ width: "100%", minWidth: 0 }}>
                <Each of={notifications()} key={(item) => item.id}>
                  {(item) => (
                    <View style={{ width: "100%", minWidth: 0 }}>
                      <SubtleCell
                        testID={
                          item().testID ?? `notification-item-${item().id}`
                        }
                        accessibilityLabel={`${item().title} ${item().message}`}
                        onPress={() => markNotificationRead(item().id)}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          borderRadius: 0,
                          paddingHorizontal: SPACE_3,
                          paddingVertical: SPACE_2,
                          gap: SPACE_2,
                          backgroundColor: item().unread
                            ? p().subtleCellBg
                            : p().card,
                        }}
                      >
                        <View
                          style={{
                            width: "100%",
                            minWidth: 0,
                            flexDirection: "row",
                            alignItems: "flex-start",
                            gap: SPACE_2,
                          }}
                        >
                          <View style={{ marginTop: SPACE_1 }}>
                            <StatusDot
                              tone={item().tone}
                              size={8}
                              testID={`notification-item-${item().id}-dot`}
                            />
                          </View>
                          <View style={{ flex: 1, minWidth: 0, gap: 2 }}>
                            <View
                              style={{
                                width: "100%",
                                minWidth: 0,
                                flexDirection: "row",
                                alignItems: "center",
                                gap: SPACE_2,
                              }}
                            >
                              <Text
                                testID={`notification-item-${item().id}-title`}
                                style={{
                                  flex: 1,
                                  minWidth: 0,
                                  fontSize: BODY,
                                  fontWeight: item().unread ? "600" : "500",
                                  color: p().ink,
                                  numberOfLines: 1,
                                  textOverflow: "ellipsis",
                                }}
                              >
                                {item().title}
                              </Text>
                              <Text
                                testID={`notification-item-${item().id}-time`}
                                style={{
                                  flexShrink: 0,
                                  fontSize: META,
                                  color: p().mutedInk,
                                  fontVariant: ["tabular-nums"],
                                }}
                              >
                                {item().time}
                              </Text>
                            </View>
                            <Text
                              testID={`notification-item-${item().id}-message`}
                              style={{
                                width: "100%",
                                minWidth: 0,
                                fontSize: META,
                                color: p().bodyInk,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {item().message}
                            </Text>
                          </View>
                        </View>
                      </SubtleCell>
                    </View>
                  )}
                </Each>
              </View>
            </Scroll>
          }
        >
          <View
            testID="notification-center-empty"
            style={{
              width: "100%",
              minWidth: 0,
              paddingHorizontal: SPACE_4,
              paddingVertical: SPACE_6,
              alignItems: "center",
            }}
          >
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              暂无新通知
            </Text>
          </View>
        </If>
      </Popover>
    </>
  );
}
