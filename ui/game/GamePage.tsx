//! TSX Game Management page over the native Home/Game bridge.

import type { Signal } from "nsh";
import { Scroll, Text, View, signal, windowSize } from "nsh";
import { Button as BaseButton, Input } from "nsh/base";
import { NativeHomeGame, type HomeGameSnapshot } from "genshin-go/native";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  DisclosureSection,
  PillBadge,
  ProgressBar,
} from "../design/components";
import {
  CONTENT_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_5,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL, EYEBROW, META, PAGE_TITLE } from "../design/typography";
import { createHomeGameController } from "../home-game/store";

export interface GamePageProps {
  active: () => boolean;
  collapsed: boolean;
}

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function toAlertTone(tone: string): Tone {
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

function NoticeBanner(props: {
  testID?: string;
  notice: { tone: string; message: string } | null | undefined;
}) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={toAlertTone(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
  );
}

function WeightedButton(props: {
  baseID: string;
  label: string;
  primary: boolean;
  onPress: () => void;
}) {
  return (
    <Button
      testID={`${props.baseID}-${props.primary ? "primary" : "secondary"}`}
      label={props.label}
      variant={props.primary ? "primary" : "secondary"}
      onPress={props.onPress}
    />
  );
}

function ElevationControls(props: {
  baseID: string;
  kind: "update" | "repair" | "preload";
  primary: boolean;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  return (
    <View
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <WeightedButton
        baseID={props.baseID}
        label="以管理员身份重启启动器"
        primary={props.primary}
        onPress={() => props.apply(NativeHomeGame.restartElevated())}
      />
      <Button
        label="取消"
        variant="secondary"
        onPress={() =>
          props.apply(NativeHomeGame.cancelPendingElevation(props.kind))
        }
      />
    </View>
  );
}

function CandidateButton(props: {
  path: string;
  selected: boolean;
  onPress: () => void;
}) {
  return (
    <BaseButton
      accessibilityLabel={`选择：${props.path}`}
      accessibilityState={{ selected: props.selected }}
      selected={props.selected}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 36,
        flexDirection: "row",
        alignItems: "center",
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: props.selected ? p().navActiveBg : p().border,
        backgroundColor: props.selected ? p().navActiveBg : p().card,
      }}
      hoverStyle={{ backgroundColor: p().controlHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text
        style={{
          fontSize: CONTROL,
          color: props.selected ? p().navActiveInk : p().mutedInk,
          fontWeight: props.selected ? "600" : "400",
        }}
      >
        {`选择：${props.path}`}
      </Text>
    </BaseButton>
  );
}

function PlaytimeMetric(props: {
  testID: string;
  label: string;
  value: string;
  accent?: boolean;
}) {
  return (
    <View
      testID={props.testID}
      style={{ flex: 1, minWidth: 112, gap: 2 }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        testID={`${props.testID}-value`}
        style={{
          fontSize: CONTROL,
          fontWeight: "600",
          color: props.accent ? p().accent : p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

function PlaytimeCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  detailsOpen: Signal<boolean>;
  clearOpen: Signal<boolean>;
  collapsed: boolean;
}) {
  const play = () => props.snap().playtime;
  const stacked = () => windowSize().width < 900;
  return (
    <Card testID="playtime-section" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_3,
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_2 }}>
          <CardHeading>游玩时间</CardHeading>
          <PillBadge
            testID="playtime-badge"
            textTestID="playtime-badge-text"
            label={play().badgeLabel}
            tone={play().running ? "accent" : "neutral"}
          />
        </View>
      </View>
      <Text style={{ fontSize: BODY, color: p().mutedInk }}>
        自动记录本机游戏运行时长（自动扣除系统休眠），独立于 UID 数据空间。
      </Text>
      <NoticeBanner testID="playtime-error" notice={play().error} />
      <If when={!play().empty}>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "flex-start",
            gap: SPACE_4,
          }}
        >
          <PlaytimeMetric
            testID="playtime-metric-total"
            label="累计总时长"
            value={play().totalLabel}
          />
          <PlaytimeMetric
            testID="playtime-metric-today"
            label="今日时长"
            value={play().todayLabel}
            accent
          />
          <PlaytimeMetric
            testID="playtime-metric-week"
            label="近 7 天时长"
            value={play().weekLabel}
          />
          <PlaytimeMetric
            testID="playtime-metric-month"
            label="本月时长"
            value={play().monthLabel}
          />
          <PlaytimeMetric
            testID="playtime-metric-count"
            label="累计游玩次数"
            value={play().countLabel}
          />
        </View>
      </If>
      <If when={play().empty}>
        <View
          testID="playtime-empty"
          style={{
            width: "100%",
            minWidth: 0,
            paddingVertical: SPACE_5,
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
            暂无游玩记录
          </Text>
          <Text testID="playtime-empty-text" style={{ fontSize: BODY, color: p().mutedInk }}>
            启动《原神》（含外部直接启动）后将自动记录时长，不足 10 秒的瞬时退出不计入历史。
          </Text>
        </View>
      </If>
      <If when={!play().empty}>
        <DisclosureSection
          toggleTestID="playtime-details-toggle"
          contentTestID="playtime-details-content"
          title="近 7 日统计与游玩记录"
          open={props.detailsOpen()}
          onToggle={() => props.detailsOpen.set(!props.detailsOpen())}
        >
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: stacked() ? "column" : "row",
              flexWrap: "wrap",
              alignItems: "flex-start",
              gap: SPACE_3,
            }}
          >
            <View
              testID="playtime-days"
              style={{
                flex: stacked() ? undefined : 1,
                width: stacked() ? "100%" : undefined,
                minWidth: 0,
                gap: SPACE_2,
              }}
            >
              <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
                近 7 天每日时长（按本地自然日）
              </Text>
              <Each of={play().days} key="index">
                {(day, index) => (
                  <View
                    testID={`playtime-day-${index()}`}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <Text
                      testID={`playtime-day-${index()}-label`}
                      style={{
                        width: 84,
                        flexShrink: 0,
                        fontSize: META,
                        color: day().today ? p().accent : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {day().label}
                    </Text>
                    <View style={{ flex: 1, minWidth: 0 }}>
                      <ProgressBar value={day().fraction} />
                    </View>
                    <View
                      style={{
                        width: 88,
                        flexShrink: 0,
                        flexDirection: "row",
                        justifyContent: "flex-end",
                      }}
                    >
                      <Text
                        testID={`playtime-day-${index()}-duration`}
                        style={{
                          fontSize: META,
                          color: day().hasTime ? p().accent : p().mutedInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {day().duration}
                      </Text>
                    </View>
                  </View>
                )}
              </Each>
            </View>
            <View
              testID="playtime-sessions"
              style={{
                flex: stacked() ? undefined : 1,
                width: stacked() ? "100%" : undefined,
                minWidth: 0,
                gap: SPACE_2,
              }}
            >
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
                  近期游玩会话（最近 20 条）
                </Text>
                <View style={{ flex: 1, minWidth: 0 }} />
                <Text
                  style={{ fontSize: EYEBROW, fontWeight: "600", color: p().mutedInk }}
                >
                  过滤 &lt; 10 秒瞬时退出 · 每 60 秒自动保存
                </Text>
              </View>
              <Scroll
                testID="playtime-sessions-scroll"
                horizontal
                style={{ width: "100%", minWidth: 0 }}
              >
                <View
                  testID="playtime-sessions-table"
                  style={{ width: "100%", minWidth: 420, gap: 0 }}
                >
                  <View
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_3,
                    }}
                  >
                    <Text
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: EYEBROW,
                        fontWeight: "600",
                        color: p().mutedInk,
                      }}
                    >
                      开始时间
                    </Text>
                    <Text
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: EYEBROW,
                        fontWeight: "600",
                        color: p().mutedInk,
                      }}
                    >
                      结束时间
                    </Text>
                    <Text
                      style={{
                        width: 140,
                        flexShrink: 0,
                        fontSize: EYEBROW,
                        fontWeight: "600",
                        color: p().mutedInk,
                      }}
                    >
                      持续时长
                    </Text>
                  </View>
                  <Each of={play().sessions} key={(row) => row.key}>
                    {(row, index) => (
                      <View
                        testID={`playtime-session-${index()}`}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_3,
                          paddingVertical: SPACE_1,
                        }}
                      >
                        <Text
                          testID={`playtime-session-${index()}-start`}
                          style={{
                            flex: 1,
                            minWidth: 0,
                            fontSize: BODY,
                            color: row().running ? p().accent : p().ink,
                            fontWeight: row().running ? "700" : "400",
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {row().startLabel}
                        </Text>
                        <Text
                          testID={`playtime-session-${index()}-end`}
                          style={{
                            flex: 1,
                            minWidth: 0,
                            fontSize: BODY,
                            color: row().running ? p().accent : p().mutedInk,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {row().endLabel}
                        </Text>
                        <View
                          style={{
                            width: 140,
                            flexShrink: 0,
                            flexDirection: "row",
                            justifyContent: "flex-end",
                          }}
                        >
                          <Text
                            testID={`playtime-session-${index()}-duration`}
                            style={{
                              fontSize: BODY,
                              color: row().running ? p().accent : p().ink,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {row().durationLabel}
                          </Text>
                        </View>
                      </View>
                    )}
                  </Each>
                </View>
              </Scroll>
            </View>
          </View>
          <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID="playtime-clear"
              label="清空游玩记录"
              variant="secondary"
              disabled={play().empty}
              onPress={() => {
                if (!play().empty) props.clearOpen.set(true);
              }}
            />
          </View>
        </DisclosureSection>
      </If>
      <ConfirmDialog
        testID="playtime-clear-dialog"
        cancelTestID="playtime-clear-cancel"
        confirmTestID="playtime-clear-confirm"
        open={props.clearOpen()}
        title="确认清空全部游玩记录？"
        description="将永久删除本机保存的所有游玩时长、每日统计与会话明细；若当前正在游戏中，本次计时将从当前时刻重新累计。此操作不影响各游戏 UID 的数据或米游社授权。"
        confirmLabel="清空"
        destructive
        onCancel={() => props.clearOpen.set(false)}
        onConfirm={() => {
          props.clearOpen.set(false);
          props.apply(NativeHomeGame.clearPlaytime());
        }}
      />
    </Card>
  );
}

function FreshInstallSection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const fresh = () => props.snap().install.fresh;
  const primaryAction = () => props.snap().install.primaryAction;
  return (
    <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <CardHeading>下载国服官服</CardHeading>
        <PillBadge label={fresh().phaseLabel} tone="neutral" />
      </View>
      <Text
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: BODY,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {fresh().destination === "" ? "尚未选择安装位置" : fresh().destination}
      </Text>
      <ProgressBar value={fresh().progressRatio} />
      <Text style={{ fontSize: META, color: p().mutedInk }}>
        仅国服官服 · 退出游戏后才应用更新
      </Text>
      <If when={fresh().phaseInterrupted}>
        <AlertBanner tone="danger" message={fresh().phaseMessageGame} />
      </If>
      <If when={!fresh().phaseInterrupted && fresh().phaseMessageGame !== ""}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {fresh().phaseMessageGame}
        </Text>
      </If>
      <If when={fresh().showProgress}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {fresh().progressLabel}
        </Text>
      </If>
      <If when={fresh().showPause}>
        <Button
          label="暂停下载"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.pauseInstall())}
        />
      </If>
      <If when={fresh().showContinue}>
        <Button
          label="继续下载"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.startInstall())}
        />
      </If>
      <NoticeBanner notice={fresh().notice} />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <If when={fresh().canPick}>
          <WeightedButton
            baseID="game-install-pick"
            label="选择安装位置"
            primary={primaryAction() === "pickInstall"}
            onPress={() => props.apply(NativeHomeGame.pickInstall())}
          />
        </If>
        <If when={fresh().showStart}>
          <WeightedButton
            baseID="game-install-primary"
            label="开始下载"
            primary={primaryAction() === "install"}
            onPress={() => props.apply(NativeHomeGame.startInstall())}
          />
        </If>
      </View>
    </View>
  );
}

function UpdateSection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const update = () => props.snap().install.update;
  const primaryAction = () => props.snap().install.primaryAction;
  return (
    <View
      testID="game-update-task-card"
      style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            flex: 1,
            minWidth: 200,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <CardHeading>增量更新</CardHeading>
          <PillBadge
            testID="game-update-badge"
            textTestID="game-update-badge-text"
            label={update().phaseLabel}
            tone="neutral"
          />
        </View>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <If when={update().showCheck}>
            <WeightedButton
              baseID="game-update-primary"
              label="检查并更新"
              primary={primaryAction() === "update"}
              onPress={() => props.apply(NativeHomeGame.startUpdate())}
            />
          </If>
          <If when={update().showContinue}>
            <WeightedButton
              baseID="game-update-primary"
              label={update().continueLabel}
              primary={primaryAction() === "update"}
              onPress={() => props.apply(NativeHomeGame.startUpdate())}
            />
          </If>
          <If when={update().needsElevation}>
            <ElevationControls
              baseID="game-update-elevation"
              kind="update"
              primary={primaryAction() === "update"}
              apply={props.apply}
            />
          </If>
          <If when={update().showPause}>
            <Button
              label="暂停更新"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.pauseUpdate())}
            />
          </If>
        </View>
      </View>
      <NoticeBanner notice={update().notice} />
      <If when={update().showProgress}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {update().progressLabel}
        </Text>
      </If>
      <If when={update().offerFull}>
        <Text style={{ fontSize: CONTROL, color: p().ink }}>
          增量更新不可用，可使用上方全量下载重新安装最新版本（需选择新的安装位置）
        </Text>
      </If>
    </View>
  );
}

function VerifySection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  issuesOpen: Signal<boolean>;
}) {
  const verify = () => props.snap().install.verify;
  const primaryAction = () => props.snap().install.primaryAction;
  return (
    <View
      testID="game-verify-task-card"
      style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
          校验并修复游戏文件
        </Text>
        <If when={verify().badgeVisible}>
          <PillBadge
            testID="game-verify-badge"
            textTestID="game-verify-badge-text"
            label={verify().phaseLabel}
            tone="neutral"
          />
        </If>
      </View>
      <NoticeBanner notice={verify().notice} />
      <If when={verify().scanProgressVisible}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {verify().scanProgressLabel}
        </Text>
      </If>
      <If when={verify().repairProgressVisible}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {verify().repairProgressLabel}
        </Text>
      </If>
      <If when={verify().report && !verify().report!.clean}>
        <View style={{ width: "100%", minWidth: 0 }}>
          <DisclosureSection
            toggleTestID="game-verify-issues-toggle"
            contentTestID="game-verify-issues-content"
            title={verify().report!.summary}
            summary="查看问题文件明细"
            open={props.issuesOpen()}
            onToggle={() => props.issuesOpen.set(!props.issuesOpen())}
          >
            <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_1 }}>
              <Each of={verify().report!.issues} key="index">
                {(issue) => (
                  <Text
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {issue().text}
                  </Text>
                )}
              </Each>
              <If when={verify().report!.remainder > 0}>
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`其余 ${verify().report!.remainder} 个问题文件未显示，可直接修复`}
                </Text>
              </If>
            </View>
          </DisclosureSection>
        </View>
      </If>
      <If when={verify().cleanVisible}>
        <Text
          style={{
            fontSize: BODY,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {verify().cleanText}
        </Text>
      </If>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <If when={verify().needsElevation}>
          <ElevationControls
            baseID="game-verify-primary"
            kind="repair"
            primary={primaryAction() === "verify"}
            apply={props.apply}
          />
        </If>
        <If when={verify().showStart}>
          <WeightedButton
            baseID="game-verify-primary"
            label="开始校验"
            primary={primaryAction() === "verify"}
            onPress={() => props.apply(NativeHomeGame.startVerify())}
          />
        </If>
        <If when={verify().showScanningControls}>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <Button
              label="暂停校验"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.pauseVerify())}
            />
            <Button
              label="取消校验"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.cancelVerify())}
            />
          </View>
        </If>
        <If when={verify().showRepair}>
          <WeightedButton
            baseID="game-verify-primary"
            label={verify().repairLabel}
            primary={primaryAction() === "verify"}
            onPress={() => props.apply(NativeHomeGame.startRepair())}
          />
        </If>
        <If when={verify().showResume}>
          <WeightedButton
            baseID="game-verify-primary"
            label={verify().resumeLabel}
            primary={primaryAction() === "verify"}
            onPress={() => props.apply(NativeHomeGame.startRepair())}
          />
        </If>
        <If when={verify().showRepairControls}>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <If when={verify().showPauseRepair}>
              <Button
                label="暂停修复"
                variant="secondary"
                onPress={() => props.apply(NativeHomeGame.pauseRepair())}
              />
            </If>
            <Button
              label="取消修复"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.cancelRepair())}
            />
          </View>
        </If>
      </View>
    </View>
  );
}

function PreloadSection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  clearOpen: Signal<boolean>;
}) {
  const preload = () => props.snap().install.preload;
  const clearing = () => props.snap().install.preloadClearing;
  const primaryAction = () => props.snap().install.primaryAction;
  return (
    <View
      testID="game-preload-task-card"
      style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
          预下载更新
        </Text>
        <If when={preload().badgeVisible}>
          <PillBadge
            testID="game-preload-badge"
            textTestID="game-preload-badge-text"
            label={preload().phaseLabel}
            tone="neutral"
          />
        </If>
      </View>
      <If when={preload().versionsLabel !== ""}>
        <Text
          style={{
            fontSize: BODY,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {preload().versionsLabel}
        </Text>
      </If>
      <NoticeBanner notice={preload().notice} />
      <If when={preload().showProgress}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {preload().progressLabel}
        </Text>
      </If>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <If when={preload().canCheck}>
          <WeightedButton
            baseID="game-preload-primary"
            label="检查预下载"
            primary={primaryAction() === "preload"}
            onPress={() => props.apply(NativeHomeGame.startPreloadCheck())}
          />
        </If>
        <If when={preload().canStartDownload}>
          <WeightedButton
            baseID="game-preload-primary"
            label="开始预下载"
            primary={primaryAction() === "preload"}
            onPress={() => props.apply(NativeHomeGame.startPreloadDownload())}
          />
        </If>
        <If when={preload().canInstall}>
          <WeightedButton
            baseID="game-preload-primary"
            label="安装更新"
            primary={primaryAction() === "preload"}
            onPress={() => props.apply(NativeHomeGame.startPreloadInstall())}
          />
        </If>
        <If when={preload().canContinue}>
          <WeightedButton
            baseID="game-preload-primary"
            label={preload().continueLabel}
            primary={primaryAction() === "preload"}
            onPress={() => props.apply(NativeHomeGame.startPreloadContinue())}
          />
        </If>
        <If when={preload().needsElevation}>
          <ElevationControls
            baseID="game-preload-elevation"
            kind="preload"
            primary={primaryAction() === "preload"}
            apply={props.apply}
          />
        </If>
        <If when={preload().showPause}>
          <Button
            label="暂停预下载"
            variant="secondary"
            onPress={() => props.apply(NativeHomeGame.pausePreload())}
          />
        </If>
        <If when={preload().canClear}>
          <Button
            testID="game-preload-clear"
            label="清理预下载"
            variant="secondary"
            disabled={clearing()}
            onPress={() => props.clearOpen.set(true)}
          />
        </If>
        <If when={clearing()}>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>正在清理预下载…</Text>
        </If>
      </View>
      <ConfirmDialog
        testID="game-preload-clear-dialog"
        cancelTestID="game-preload-clear-cancel"
        confirmTestID="game-preload-clear-confirm"
        open={props.clearOpen()}
        title="清理预下载暂存？"
        description="会删除已下载或暂停中的预下载资源，之后需要重新检查并下载；不会删除已安装的游戏文件。"
        confirmLabel="清理预下载"
        destructive
        onCancel={() => props.clearOpen.set(false)}
        onConfirm={() => {
          props.clearOpen.set(false);
          props.apply(NativeHomeGame.confirmClearPreload());
        }}
      />
    </View>
  );
}

function DirectoryCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  manualDir: Signal<string>;
}) {
  const dir = () => props.snap().installation;
  return (
    <Card testID="game-directory-card" style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <CardHeading>游戏目录</CardHeading>
      <Text
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: CONTROL,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {dir().savedText}
      </Text>
      <NoticeBanner notice={dir().message} />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <Button
          label="更换目录"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.toggleDirectoryEditing())}
        />
      </View>
      <If when={dir().editing}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_3 }}>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              label="重新查找"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.rediscoverDirectories())}
            />
          </View>
          <If when={dir().directories.length > 0}>
            <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
              <If when={dir().directories.length === 1}>
                <Text style={{ width: "100%", minWidth: 0, fontSize: CONTROL, color: p().ink }}>
                  {dir().directories[0]}
                </Text>
              </If>
              <If when={dir().directories.length > 1}>
                <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
                  <Each of={dir().directories} key={(path) => path}>
                    {(path) => (
                      <CandidateButton
                        path={path()}
                        selected={dir().candidate === path()}
                        onPress={() => props.apply(NativeHomeGame.selectCandidate(path()))}
                      />
                    )}
                  </Each>
                </View>
              </If>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                <Button
                  label="确认保存目录"
                  variant="primary"
                  disabled={!dir().canConfirmCandidate}
                  onPress={() => props.apply(NativeHomeGame.confirmCandidate())}
                />
              </View>
            </View>
          </If>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              label="选择游戏目录"
              variant="secondary"
              disabled={dir().picking}
              onPress={() => props.apply(NativeHomeGame.pickGameDirectory())}
            />
          </View>
          <Input
            testID="game-directory"
            accessibilityLabel="游戏目录"
            placeholder="游戏目录（含 YuanShen.exe）"
            value={props.manualDir()}
            onChange={({ value }) => props.manualDir.set(value)}
            style={{
              width: 520,
              maxWidth: "100%",
              height: 36,
              paddingHorizontal: SPACE_3,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().card,
              color: p().ink,
              fontSize: CONTROL,
              placeholderColor: p().mutedInk,
            }}
            focusStyle={{ borderColor: p().focusRing }}
          />
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              label="使用此目录"
              variant="secondary"
              onPress={() => props.apply(NativeHomeGame.useDirectory(props.manualDir()))}
            />
          </View>
        </View>
      </If>
    </Card>
  );
}

function InstallTaskCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  freshOpen: Signal<boolean>;
  issuesOpen: Signal<boolean>;
  clearPreloadOpen: Signal<boolean>;
}) {
  const install = () => props.snap().install;
  return (
    <Card
      testID="game-install-task-card"
      style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}
    >
      <If when={install().freshInline}>
        <FreshInstallSection snap={props.snap} apply={props.apply} />
      </If>
      <If when={install().update.show}>
        <UpdateSection snap={props.snap} apply={props.apply} />
      </If>
      <If when={install().verify.show || install().preload.show}>
        <View
          testID="game-maintenance-secondary"
          style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_3 }}
        >
          <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "flex-start",
              gap: SPACE_3,
            }}
          >
            <View style={{ flex: 1, minWidth: 220 }}>
              <If when={install().verify.show}>
                <VerifySection
                  snap={props.snap}
                  apply={props.apply}
                  issuesOpen={props.issuesOpen}
                />
              </If>
            </View>
            <View style={{ flex: 1, minWidth: 220 }}>
              <If when={install().preload.show}>
                <PreloadSection
                  snap={props.snap}
                  apply={props.apply}
                  clearOpen={props.clearPreloadOpen}
                />
              </If>
            </View>
          </View>
        </View>
      </If>
      <If when={install().freshDisclosure}>
        <View style={{ width: "100%", minWidth: 0 }}>
          <DisclosureSection
            toggleTestID="game-install-fresh-toggle"
            contentTestID="game-install-fresh-content"
            title="全新下载安装"
            summary="选择新目录下载国服官服"
            open={props.freshOpen()}
            onToggle={() => props.freshOpen.set(!props.freshOpen())}
          >
            <FreshInstallSection snap={props.snap} apply={props.apply} />
          </DisclosureSection>
        </View>
      </If>
    </Card>
  );
}

function GameBody(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  collapsed: boolean;
  detailsOpen: Signal<boolean>;
  clearOpen: Signal<boolean>;
  issuesOpen: Signal<boolean>;
  freshOpen: Signal<boolean>;
  clearPreloadOpen: Signal<boolean>;
  manualDir: Signal<string>;
}) {
  const snap = props.snap;
  return (
    <View testID="launcher-game" style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}>
      <If when={snap().playtime.supported}>
        <PlaytimeCard
          snap={snap}
          apply={props.apply}
          detailsOpen={props.detailsOpen}
          clearOpen={props.clearOpen}
          collapsed={props.collapsed}
        />
      </If>
      <If when={snap().install.available}>
        <InstallTaskCard
          snap={snap}
          apply={props.apply}
          freshOpen={props.freshOpen}
          issuesOpen={props.issuesOpen}
          clearPreloadOpen={props.clearPreloadOpen}
        />
      </If>
      <DirectoryCard snap={snap} apply={props.apply} manualDir={props.manualDir} />
    </View>
  );
}

/** TSX Game Management page. */
export function GamePage(props: GamePageProps) {
  const controller = createHomeGameController(props.active);
  const detailsOpen = signal(false);
  const clearOpen = signal(false);
  const issuesOpen = signal(false);
  const freshOpen = signal(false);
  const clearPreloadOpen = signal(false);
  const manualDir = signal("");
  const contentWidth = () =>
    Math.min(
      windowSize().width -
        (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
        1,
      CONTENT_MAX_WIDTH,
    );
  const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
  return (
    <Scroll
      testID="launcher-game-scroll"
      style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}
      contentStyle={{ alignItems: "center" }}
    >
      <View
        testID="launcher-page-shell"
        style={{
          width: "100%",
          maxWidth: CONTENT_MAX_WIDTH,
          minWidth: 0,
          padding: narrow() ? SPACE_3 : SPACE_7,
          gap: SPACE_3,
        }}
      >
        <View
          testID="launcher-page-title"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "flex-start",
            gap: SPACE_3,
          }}
        >
          <View style={{ flex: 1, minWidth: 0 }}>
            <Text style={{ fontSize: PAGE_TITLE, color: p().ink }}>游戏管理</Text>
          </View>
        </View>
        <GameBody
          snap={controller.snapshot}
          apply={controller.apply}
          collapsed={props.collapsed}
          detailsOpen={detailsOpen}
          clearOpen={clearOpen}
          issuesOpen={issuesOpen}
          freshOpen={freshOpen}
          clearPreloadOpen={clearPreloadOpen}
          manualDir={manualDir}
        />
      </View>
    </Scroll>
  );
}
