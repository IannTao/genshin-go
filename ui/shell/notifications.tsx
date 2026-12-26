//! Global non-blocking notification bar owned by the workbench shell.

import { Text, View, signal } from "nsh";
import { AlertBanner, IconButton } from "../design/components";
import { ICON_DISMISS } from "../design/icons";
import { SPACE_2, SPACE_3 } from "../design/spacing";
import { META } from "../design/typography";
import { p, type Tone } from "../design/tokens";

export interface ShellNotice {
  id: number;
  tone: Tone;
  title?: string;
  message: string;
}

const notices = signal<ShellNotice[]>([]);
let nextId = 1;

/** Shows one global notice in the shell notification bar. */
export function notify(notice: Omit<ShellNotice, "id">): number {
  const id = nextId;
  nextId += 1;
  notices.update((list) => [...list, { ...notice, id }]);
  return id;
}

/** Dismisses one notice by id. */
export function dismissNotice(id: number) {
  notices.update((list) => list.filter((notice) => notice.id !== id));
}

/** Clears every notice (used by tests and session reset). */
export function clearNotices() {
  notices.set([]);
}

/** Reads the current notices (tracked). */
export function currentNotices() {
  return notices();
}

/** Global shell notification slot; renders nothing while there are no notices. */
export function GlobalNotificationBar() {
  return (
    <If when={notices().length > 0}>
      <View
        testID="launcher-notifications"
        role="alert"
        style={{
          flexShrink: 0,
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingTop: SPACE_2,
          backgroundColor: p().paper,
        }}
      >
        <Each of={notices()} key={(notice) => notice.id}>
          {(notice) => (
            <View style={{ flexDirection: "row", alignItems: "flex-start", gap: SPACE_2 }}>
              <View style={{ flex: 1, minWidth: 0 }}>
                <AlertBanner
                  tone={notice().tone}
                  title={notice().title}
                  message={notice().message}
                />
              </View>
              <IconButton
                icon={ICON_DISMISS}
                label="关闭通知"
                onPress={() => dismissNotice(notice().id)}
              />
            </View>
          )}
        </Each>
      </View>
    </If>
  );
}

/** Plain text summary used when a future page needs the notification count. */
export function NotificationCount() {
  return (
    <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
      {notices().length}
    </Text>
  );
}

// Reusable topbar notification center API for page receipts and panel reveal.
export {
  clearSessionNotifications,
  closeNotificationCenter,
  currentSessionNotifications,
  markAllNotificationsRead,
  markNotificationRead,
  notificationCenterOpen,
  openNotificationCenter,
  pushNotification,
  resetNotificationCenter,
  toggleNotificationCenter,
  unreadNotificationCount,
} from "./notification-center";
export type {
  SessionNotification,
  SessionNotificationInput,
} from "./notification-center";
