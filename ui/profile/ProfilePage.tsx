//! TSX owned-character page: roster, growth plans, artifact presets and wear.

import {
  AlertBanner,
  Button,
  Card,
  EmptyState,
  PageHeader,
  SegmentedControl,
} from "../design/components";
import { Scroll, Text, View, cleanup, signal, windowSize } from "nsh";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_2,
  SPACE_3,
  SPACE_7,
} from "../design/spacing";
import { p } from "../design/tokens";
import { CONTROL } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { subscribeProfile, unsubscribeProfile } from "./bridge";
import { GrowthPanel } from "./GrowthPanel";
import { PlannerPanel } from "./PlannerPanel";
import { RosterPanel } from "./RosterPanel";
import { emptyProfileSnapshot, type ProfileSnapshot } from "./types";

type ProfileTab = "roster" | "growth" | "planner";

export interface ProfilePageProps {
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
}

/** TSX owned-character page kept mounted while other pages are shown. */
export function ProfilePage(props: ProfilePageProps) {
  const snapshot = signal<ProfileSnapshot>(emptyProfileSnapshot());
  const tab = signal<ProfileTab>("roster");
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
          <PageHeader title="已拥有角色" />
          <If when={snapshot().loadError}>
            {(error) => <AlertBanner tone="danger" message={error()} />}
          </If>
          <If
            when={activeUid()}
            else={
              <EmptyState
                testID="profile-empty-state"
                title="尚未选择游戏 UID"
                action={
                  <Button
                    label="前往账号管理"
                    variant="primary"
                    onPress={() => props.onNavigate("account")}
                  />
                }
              />
            }
          >
            {(uid) => (
              <View
                style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
              >
                <Card
                  testID="profile-uid-strip"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: SPACE_2,
                    paddingHorizontal: SPACE_3,
                    paddingVertical: SPACE_2,
                  }}
                >
                  <View testID="profile-active-uid">
                    <Text
                      style={{
                        fontSize: CONTROL,
                        color: p().ink,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {`当前游戏 UID：${uid()}`}
                    </Text>
                  </View>
                  <Button
                    label="切换游戏 UID"
                    variant="secondary"
                    onPress={() => props.onNavigate("account")}
                  />
                </Card>
                <SegmentedControl
                  label="已拥有角色页签"
                  testID="profile-tab"
                  value={tab()}
                  options={[
                    { value: "roster", label: "角色列表" },
                    { value: "growth", label: "养成计划" },
                    { value: "planner", label: "配装规划" },
                  ]}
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
                  />
                </View>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: tab() === "planner" ? "flex" : "none",
                  }}
                >
                  <PlannerPanel
                    snapshot={() => snapshot()}
                    apply={apply}
                    run={run}
                    onNavigate={props.onNavigate}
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
