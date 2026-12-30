//! TSX owned-character page: my characters, growth plans, artifact presets and wear.

import { View } from "nsh";
import { effect, Scroll, signal, windowSize } from "nsh";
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
import { ICON_REFRESH } from "../design/icons";
import type { PageKey } from "../shell/navigation";
import { useNativeStore } from "../shell/native-store";
import { profileStore } from "../shell/native-stores";
import { GrowthPanel } from "./GrowthPanel";
import { PresetsTab } from "./PresetsTab";
import { RosterPanel } from "./RosterPanel";
import { NativeProfile } from "genshin-go/native";
import { emptyProfileSnapshot } from "./types";
import type { ProfileSnapshot } from "genshin-go/native";

type ProfileTab = "roster" | "growth" | "planner";

export interface ProfilePageProps {
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
  active?: () => boolean;
  intent?: () => { tab: "roster" | "growth"; nonce: number } | null;
  onIntentConsumed?: () => void;
  selectCharacter?: (identity: string) => Promise<ProfileSnapshot>;
}

/** TSX owned-character page kept mounted while other pages are shown. */
export function ProfilePage(props: ProfilePageProps) {
  const fallbackSnapshot = emptyProfileSnapshot();
  const snapshot = () => profileStore.snapshot() ?? fallbackSnapshot;
  const tab = signal<ProfileTab>("roster");
  const growthFocus = signal<string | null>(null);
  const presetFocus = signal<string | null>(null);
  const pendingIdentity = signal<string | null>(null);
  let selectionToken = 0;
  effect(() => {
    const next = props.intent?.() ?? null;
    if (!next) return;
    tab.set(next.tab);
    if (next.tab === "growth") growthFocus.set(null);
    props.onIntentConsumed?.();
  });
  const apply = (next: ProfileSnapshot) => {
    profileStore.apply(next);
  };
  const run = (action: Promise<ProfileSnapshot>) => {
    selectionToken += 1;
    pendingIdentity.set(null);
    return action
      .then((next) => {
        apply(next);
        return true;
      })
      .catch(() => false);
  };
  const requestSelectCharacter = (identity: string) => {
    const token = ++selectionToken;
    pendingIdentity.set(identity);
    let action: Promise<ProfileSnapshot>;
    try {
      action = (props.selectCharacter ?? ((value: string) => NativeProfile.selectCharacter(value)))(identity);
    } catch {
      if (token === selectionToken) pendingIdentity.set(null);
      return Promise.resolve(false);
    }
    return action.then(
      (next) => {
        if (token !== selectionToken) return false;
        pendingIdentity.set(null);
        apply(next);
        return true;
      },
      () => {
        if (token === selectionToken) pendingIdentity.set(null);
        return false;
      },
    );
  };

  useNativeStore(profileStore);

  const activeUid = () => snapshot().activeUid;
  const pageActive = () => props.active?.() ?? true;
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

  const profileTabs = () => [
    {
      value: "roster",
      label: "我的角色",
      count: snapshot().roster.cards.length,
    },
    {
      value: "growth",
      label: "养成计划",
      count: snapshot().counts.growth,
    },
    {
      value: "planner",
      label: "圣遗物预设与配装",
      count: snapshot().counts.presets,
    },
  ];

  const headerStatus = (
    <View
      testID="profile-header-status"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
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
              else={<PillBadge label="上次采集 未知" tone="neutral" />}
            >
              {() => (
                <PillBadge
                  label={`已同步 · ${status()?.display ?? ""}${
                    status()?.staleLabel ? ` · ${status()?.staleLabel}` : ""
                  }`}
                  tone={status()?.stale ? "warning" : "positive"}
                />
              )}
            </If>
          </View>
        )}
      </If>
      <If when={activeUid()}>
        <PillBadge
          testID="profile-proxy-status"
          label={proxy().writable ? "代理已连接" : `代理 ${proxy().label}`}
          tone={proxy().writable ? "positive" : "warning"}
        />
      </If>
    </View>
  );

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
        <Button
          testID="profile-header-resync"
          label="重新同步"
          icon={ICON_REFRESH}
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
            metaControl={headerStatus}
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
                  options={profileTabs()}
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
                    active={() => pageActive() && tab() === "roster"}
                    pendingIdentity={() => pendingIdentity()}
                    selectCharacter={requestSelectCharacter}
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
                    active={() => pageActive() && tab() === "growth"}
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
                    active={() => pageActive() && tab() === "planner"}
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
