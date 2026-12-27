//! TSX owned-character page: my characters, growth plans, artifact presets and wear.

import { Text, View } from "nsh";
import { effect, Scroll, cleanup, signal, windowSize } from "nsh";
import {
  AlertBanner,
  Button,
  EmptyState,
  PageHeader,
  PageTabs,
  PillBadge,
} from "../design/components";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_7,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { subscribeProfile, unsubscribeProfile } from "./bridge";
import { GrowthPanel } from "./GrowthPanel";
import { PresetsTab } from "./PresetsTab";
import { RosterPanel } from "./RosterPanel";
import { emptyProfileSnapshot, type ProfileSnapshot } from "./types";

type ProfileTab = "roster" | "growth" | "planner";

const PROFILE_TABS = [
  { value: "roster", label: "我的角色" },
  { value: "growth", label: "养成计划" },
  { value: "planner", label: "圣遗物预设与配装" },
] as const;

export interface ProfilePageProps {
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
  intent?: () => { tab: "roster" | "growth"; nonce: number } | null;
  onIntentConsumed?: () => void;
}

/** TSX owned-character page kept mounted while other pages are shown. */
export function ProfilePage(props: ProfilePageProps) {
  const snapshot = signal<ProfileSnapshot>(emptyProfileSnapshot());
  const tab = signal<ProfileTab>("roster");
  const growthFocus = signal<string | null>(null);
  const presetFocus = signal<string | null>(null);
  effect(() => {
    const next = props.intent?.() ?? null;
    if (!next) return;
    tab.set(next.tab);
    if (next.tab === "growth") growthFocus.set(null);
    props.onIntentConsumed?.();
  });
  const apply = (next: ProfileSnapshot) => snapshot.set(next);
  const run = (action: Promise<ProfileSnapshot>) => {
    action.then(apply).catch(() => {});
  };

  const subscription = subscribeProfile((next) => snapshot.set(next));
  snapshot.set(subscription.snapshot);
  cleanup(() => unsubscribeProfile(subscription.token));

  const activeUid = () => snapshot().activeUid;
  const narrow = () =>
    windowSize().width -
      (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
      1 <
    NARROW_CONTENT_WIDTH;
  const rosterStatus = () => snapshot().roster.status ?? null;
  const proxy = () => snapshot().proxy;
  const alert = () => {
    if (snapshot().loadError) {
      return {
        tone: "danger" as const,
        message: snapshot().loadError ?? "",
        actionLabel: undefined as string | undefined,
        testID: "profile-load-error",
        actionTestID: undefined as string | undefined,
      };
    }
    if (!activeUid() || proxy().writable) return null;
    return {
      tone: "warning" as const,
      message: proxy().readOnlyHint ?? proxy().detail,
      actionLabel: "前往首页",
      testID: "profile-proxy-alert",
      actionTestID: "profile-proxy-alert-action",
    };
  };

  const headerActions = (
    <View
      testID="profile-header-actions"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        justifyContent: "flex-end",
        gap: SPACE_2,
        minWidth: 0,
      }}
    >
      <If when={activeUid()}>
        {(uid) => (
          <PillBadge
            testID="profile-active-uid"
            label={`UID ${uid()}`}
            tone="neutral"
          />
        )}
      </If>
      <If when={rosterStatus()}>
        {(status) => (
          <View
            testID="profile-header-sync"
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
              flexWrap: "wrap",
              minWidth: 0,
            }}
          >
            <If
              when={status()?.known}
              else={
                <Text style={{ fontSize: META, color: p().mutedInk }}>
                  上次采集 未知
                </Text>
              }
            >
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                上次采集
              </Text>
              <Text
                style={{
                  fontSize: META,
                  color: p().bodyInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {status()?.display ?? ""}
              </Text>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {status()?.relative ?? ""}
              </Text>
            </If>
            <If when={status()?.staleLabel || null}>
              {(label) => <PillBadge label={label()} tone="warning" />}
            </If>
          </View>
        )}
      </If>
      <If when={activeUid()}>
        <PillBadge
          testID="profile-proxy-status"
          label={`代理 ${proxy().label}`}
          tone={proxy().writable ? "positive" : "warning"}
        />
      </If>
      <If when={activeUid()}>
        <Button
          testID="profile-header-resync"
          label="重新同步"
          variant="secondary"
          onPress={() => props.onNavigate("home")}
        />
      </If>
      <Button
        testID="profile-header-switch-uid"
        label="切换 UID"
        variant="outline"
        onPress={() => props.onNavigate("account")}
      />
    </View>
  );

  return (
    <View
      testID="launcher-profile"
      style={{
        flex: 1,
        minHeight: 0,
        minWidth: 0,
        backgroundColor: p().paper,
      }}
    >
      <Scroll
        testID="launcher-profile-scroll"
        style={{ flex: 1, minHeight: 0, minWidth: 0 }}
        contentStyle={{ alignItems: "center" }}
      >
        <View
          testID="launcher-page-shell"
          style={{
            width: "100%",
            maxWidth: CONTENT_WIDE_MAX_WIDTH,
            minWidth: 0,
            padding: narrow() ? SPACE_3 : SPACE_7,
            gap: SPACE_3,
          }}
        >
          <PageHeader
            title="已拥有角色"
            actions={headerActions}
          />
          <If when={alert()}>
            {(tone) => (
              <AlertBanner
                testID={tone().testID}
                tone={tone().tone}
                message={tone().message}
                actionLabel={tone().actionLabel}
                actionTestID={tone().actionTestID}
                onAction={
                  tone().actionLabel
                    ? () => props.onNavigate("home")
                    : undefined
                }
              />
            )}
          </If>
          <If
            when={activeUid()}
            else={
              <EmptyState
                testID="profile-empty-state"
                title="尚未选择游戏 UID"
                action={
                  <Button
                    testID="profile-empty-cta"
                    label="前往账号管理"
                    variant="primary"
                    onPress={() => props.onNavigate("account")}
                  />
                }
              />
            }
          >
            {() => (
              <View
                style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
              >
                <PageTabs
                  label="已拥有角色页签"
                  testIDPrefix="profile-tab"
                  value={tab()}
                  options={PROFILE_TABS}
                  onChange={(value) => tab.set(value as ProfileTab)}
                />
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: tab() === "roster" ? "flex" : "none",
                  }}
                >
                  <RosterPanel
                    snapshot={() => snapshot()}
                    apply={apply}
                    run={run}
                    onNavigate={props.onNavigate}
                    onOpenGrowth={(key) => {
                      growthFocus.set(key);
                      tab.set("growth");
                    }}
                    onOpenPresets={(identity) => {
                      presetFocus.set(identity);
                      tab.set("planner");
                    }}
                  />
                </View>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: tab() === "growth" ? "flex" : "none",
                  }}
                >
                  <GrowthPanel
                    snapshot={() => snapshot()}
                    onNavigate={props.onNavigate}
                    focusKey={() => growthFocus()}
                    onFocusConsumed={() => growthFocus.set(null)}
                  />
                </View>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: tab() === "planner" ? "flex" : "none",
                  }}
                >
                  <PresetsTab
                    snapshot={() => snapshot()}
                    apply={apply}
                    run={run}
                    onNavigate={props.onNavigate}
                    active={() => tab() === "planner"}
                    focusIdentity={() => presetFocus()}
                    onFocusConsumed={() => presetFocus.set(null)}
                  />
                </View>
              </View>
            )}
          </If>
        </View>
      </Scroll>
    </View>
  );
}
