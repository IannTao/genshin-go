//! TSX Home page: pure-text launch bar, background task summary, real-time
//! daily note + sign-in main row, three-column bottom status band and topbar
//! notification center linkage.

import { Scroll, Text, View, signal, windowSize, type ViewRef } from "nsh";
import { NativeHomeGame, type HomeGameSnapshot } from "genshin-go/native";
import {
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  HintTooltip,
  Icon,
  ICON_SMALL,
  NoticeBanner,
  PageHeader,
  PillBadge,
  ProgressBar,
  PropertyRow,
  QuietLink,
  SelectableButton,
  StatusChip,
  StatusDot,
  SubtleCell,
  ToggleSwitch,
  pushToast,
  type BadgeTone,
} from "../design/components";
import {
  ICON_CHEVRON_RIGHT,
  ICON_FOLDER,
  ICON_PLAY,
} from "../design/icons";
import {
  CONTENT_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_5,
  SPACE_7,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { openNotificationCenter } from "../shell/notifications";
import { createHomeGameController } from "../home-game/store";
import { DailyNoteCard, DailyNoteDetailDialog } from "./daily-note";

export interface HomePageProps {
  active: () => boolean;
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
}

function toBadgeTone(tone: string): BadgeTone {
  switch (tone) {
    case "accent":
      return "accent";
    case "positive":
      return "positive";
    case "warning":
      return "warning";
    case "danger":
    case "negative":
      return "danger";
    default:
      return "neutral";
  }
}

function savedPathText(savedText: string): string {
  const validPrefix = "默认目录：";
  const invalidPrefix = "已失效的默认目录：";
  if (savedText.startsWith(validPrefix)) {
    return savedText.slice(validPrefix.length);
  }
  if (savedText.startsWith(invalidPrefix)) {
    return savedText.slice(invalidPrefix.length);
  }
  return "";
}

function isPendingSignInValue(value: string): boolean {
  return (
    value.includes("待处理") ||
    value.includes("待签到") ||
    value.includes("待确认") ||
    value.includes("未领取")
  );
}

function signInRowColor(
  failed: boolean,
  value: string,
  action: string | null | undefined,
): string {
  if (failed) return p().dangerInk;
  if (action != null || isPendingSignInValue(value)) return p().navActiveInk;
  return p().ink;
}

interface HomeTaskSummary {
  title: string;
  badge: string;
  message: string;
  progress: string;
  progressRatio: number;
  danger: boolean;
}

function homeTaskSummary(snap: HomeGameSnapshot): HomeTaskSummary | null {
  const install = snap.install;
  if (!install.available) return null;
  const ratio = Number.isFinite(install.progressRatio) ? install.progressRatio : 0;
  const fresh = install.fresh;
  if (fresh.homeVisible) {
    return {
      title: "下载国服官服",
      badge: fresh.phaseLabel,
      message: fresh.phaseMessageHome,
      progress: fresh.showProgress ? fresh.progressLabel : "",
      progressRatio: ratio,
      danger: fresh.phaseInterrupted || fresh.notice?.tone === "danger",
    };
  }
  const update = install.update;
  if (update.homeVisible) {
    return {
      title: "增量更新",
      badge: update.phaseLabel,
      message:
        update.progressLabel !== ""
          ? update.progressLabel
          : (update.notice?.message ?? ""),
      progress: "",
      progressRatio: ratio,
      danger: update.needsElevation || update.notice?.tone === "danger",
    };
  }
  const verify = install.verify;
  if (verify.homeVisible) {
    return {
      title: "校验并修复游戏文件",
      badge: verify.badgeVisible ? verify.phaseLabel : "",
      message: verify.scanProgressVisible
        ? verify.scanProgressLabel
        : verify.repairProgressVisible
          ? verify.repairProgressLabel
          : (verify.notice?.message ?? ""),
      progress: "",
      progressRatio: ratio,
      danger: verify.needsElevation || verify.notice?.tone === "danger",
    };
  }
  const preload = install.preload;
  if (preload.homeVisible) {
    return {
      title: "预下载更新",
      badge: preload.badgeVisible ? preload.phaseLabel : "",
      message:
        preload.progressLabel !== ""
          ? preload.progressLabel
          : (preload.notice?.message ?? ""),
      progress: "",
      progressRatio: ratio,
      danger: preload.needsElevation || preload.notice?.tone === "danger",
    };
  }
  return null;
}

function HomeTaskSummaryCard(props: {
  snap: () => HomeGameSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const summary = () => homeTaskSummary(props.snap());
  return (
    <If when={summary()}>
      {(task) => (
        <Card
          testID="home-task-summary"
          style={{
            width: "100%",
            minWidth: 0,
            paddingHorizontal: SPACE_4,
            paddingVertical: SPACE_3,
            gap: SPACE_2,
            alignItems: "stretch",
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
            <StatusDot
              testID="home-task-summary-dot"
              tone={task().danger ? "danger" : "accent"}
              size={8}
            />
            <CardHeading testID="home-task-summary-title">{task().title}</CardHeading>
            <If when={task().badge !== ""}>
              <PillBadge
                testID="home-task-summary-badge"
                textTestID="home-task-summary-badge-text"
                label={task().badge}
                tone={task().danger ? "danger" : "accent"}
              />
            </If>
            <If when={task().message !== ""}>
              <Text
                testID="home-task-summary-message"
                style={{
                  flex: 1,
                  minWidth: 180,
                  fontSize: BODY,
                  color: task().danger ? p().dangerInk : p().bodyInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {task().message}
              </Text>
            </If>
            <QuietLink
              testID="home-task-summary-game"
              label="前往游戏管理"
              onPress={() => props.onNavigate("game")}
            />
          </View>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_3,
            }}
          >
            <View style={{ flex: 1, minWidth: 0 }}>
              <ProgressBar
                testID="home-task-summary-progress-bar"
                value={task().progressRatio}
                tone={task().danger ? "danger" : "accent"}
                thin
                label={`${task().title}进度`}
              />
            </View>
            <If when={task().progress !== ""}>
              <Text
                testID="home-task-summary-progress"
                style={{
                  flexShrink: 1,
                  minWidth: 0,
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {task().progress}
              </Text>
            </If>
          </View>
        </Card>
      )}
    </If>
  );
}

function LaunchBar(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
  narrow: boolean;
}) {
  const ins = () => props.snap().installation;
  const launch = () => props.snap().launch;
  const capture = () => props.snap().capture;
  const play = () => props.snap().playtime;
  const path = () => savedPathText(ins().savedText);
  const hasPath = () => path() !== "";
  const directoryReady = () => launch().ready;
  const emptyHome = () => ins().emptyHome;
  const liveCapture = () => {
    const phase = capture().phase;
    return phase === "preparing" || phase === "launching" || phase === "synchronizing";
  };
  const launchLabel = () => {
    if (launch().launching && capture().phase === "synchronizing") {
      return "运行中 · 同步中";
    }
    if (launch().launching) return "准备启动中…";
    if (capture().phase === "preparing") return "准备启动中…";
    if (capture().phase === "synchronizing") return "运行中 · 同步中";
    return launch().label;
  };
  const captureChipLabel = () =>
    capture().phase === "synchronizing" ? "同步进行中 · 查看通知" : "内置抓包准备中 · 查看";
  const hasCandidates = () => !directoryReady() && ins().directories.length > 0;
  const showRecovery = () =>
    !directoryReady() && (hasCandidates() || ins().message != null);
  const requestLaunch = () => {
    if (!directoryReady() || launch().launching) return;
    props.apply(NativeHomeGame.requestLaunch());
    pushToast({
      tone: "accent",
      title: "已开始启动与内置抓包",
      message: "进度已收纳至通知中心",
      timeoutMs: 4200,
      testID: "home-launch-toast",
      actionLabel: "展开查看",
      actionTestID: "home-launch-toast-open",
      onAction: openNotificationCenter,
    });
  };
  return (
    <Card
      testID="home-launch-bar"
      style={{
        width: "100%",
        minWidth: 0,
        paddingHorizontal: props.narrow ? SPACE_4 : SPACE_5,
        paddingVertical: props.narrow ? SPACE_4 : SPACE_5,
        gap: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_4,
        }}
      >
        <View
          testID="home-launch-info"
          style={{ flex: 1, minWidth: 260, minHeight: 0, gap: SPACE_2 }}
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
            <Text
              style={{
                fontSize: CARD_HEADING,
                fontWeight: "600",
                color: p().ink,
              }}
            >
              Windows · 国服官服
            </Text>
            <If when={play().running}>
              <PillBadge
                testID="home-launch-status"
                textTestID="home-launch-status-text"
                label="游戏运行中"
                tone="accent"
              />
            </If>
            <If when={!play().running && directoryReady()}>
              <StatusChip
                testID="home-launch-status"
                textTestID="home-launch-status-text"
                label="已就绪"
                status="done"
              />
            </If>
            <If when={!play().running && !directoryReady()}>
              <StatusChip
                testID="home-launch-status"
                textTestID="home-launch-status-text"
                label={emptyHome() || !hasPath() ? "未配置目录" : "目录已失效"}
                status="danger"
              />
            </If>
          </View>
          <View
            testID="home-launch-directory"
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <Icon markup={ICON_FOLDER} color={p().mutedInk} size={ICON_SMALL} />
            <Text
              testID="home-launch-directory-value"
              tooltip={
                <HintTooltip
                  label={hasPath() ? path() : ins().savedText}
                  placement="bottom"
                  maxWidth={560}
                  tabular
                />
              }
              style={{
                flexShrink: 1,
                minWidth: 0,
                maxWidth: 560,
                fontSize: META,
                color:
                  hasPath() && !directoryReady() ? p().dangerInk : p().mutedInk,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {hasPath() ? path() : "尚未选择默认目录"}
            </Text>
            <If when={hasPath()}>
              <QuietLink
                testID="home-directory-change"
                label="更改"
                size="inline"
                onPress={() => props.onNavigate("game")}
              />
            </If>
          </View>
        </View>
        <View
          testID="home-launch-actions"
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
            flexShrink: 0,
          }}
        >
          <If when={liveCapture()}>
            <Button
              testID="home-capture-status-chip"
              variant="secondary"
              accessibilityLabel={captureChipLabel()}
              onPress={openNotificationCenter}
            >
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <StatusDot tone="accent" size={8} />
                <Text
                  style={{
                    fontSize: BODY,
                    fontWeight: "500",
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {captureChipLabel()}
                </Text>
              </View>
            </Button>
          </If>
          <If when={directoryReady()}>
            <Button
              testID="launcher-ordinary-launch"
              label={launchLabel()}
              icon={ICON_PLAY}
              variant="primary"
              disabled={launch().launching}
              onPress={requestLaunch}
            />
            <Button
              testID="home-manage-game"
              label="管理游戏"
              variant="secondary"
              onPress={() => props.onNavigate("game")}
            />
          </If>
          <If when={!directoryReady() && emptyHome()}>
            <Button
              testID="home-empty-pick"
              label="选择已有游戏"
              variant="primary"
              disabled={ins().picking}
              onPress={() => props.apply(NativeHomeGame.pickGameDirectory())}
            />
            <Button
              testID="home-empty-install"
              label="前往下载安装"
              variant="secondary"
              onPress={() => props.onNavigate("game")}
            />
          </If>
          <If when={!directoryReady() && !emptyHome()}>
            <Button
              testID="home-manage-game"
              label="管理游戏"
              variant="secondary"
              onPress={() => props.onNavigate("game")}
            />
          </If>
        </View>
      </View>
      <If when={showRecovery()}>
        <>
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
            <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
            <If when={ins().message != null}>
              <NoticeBanner notice={ins().message} testID="home-directory-notice" />
            </If>
            <If when={hasCandidates()}>
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  alignItems: "flex-start",
                  gap: SPACE_2,
                }}
              >
                <If when={ins().directories.length === 1}>
                  <Text
                    testID="launcher-home-candidate-path"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      fontSize: CONTROL,
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {ins().directories[0]}
                  </Text>
                </If>
                <If when={ins().directories.length > 1}>
                  <View
                    style={{
                      width: "100%",
                      minWidth: 0,
                      alignItems: "flex-start",
                      gap: SPACE_2,
                    }}
                  >
                    <Each of={ins().directories} key={(value) => value}>
                      {(candidate) => (
                        <SelectableButton
                          label={`选择：${candidate()}`}
                          selected={ins().candidate === candidate()}
                          fullWidth
                          align="start"
                          onPress={() =>
                            props.apply(
                              NativeHomeGame.selectCandidate(candidate()),
                            )
                          }
                        />
                      )}
                    </Each>
                  </View>
                </If>
                <Button
                  label="确认保存目录"
                  variant="primary"
                  disabled={!ins().canConfirmCandidate}
                  onPress={() => props.apply(NativeHomeGame.confirmCandidate())}
                />
              </View>
            </If>
          </View>
        </>
      </If>
    </Card>
  );
}

function PlaytimeCard(props: { snap: () => HomeGameSnapshot; onNavigate: (page: PageKey) => void }) {
  const play = () => props.snap().playtime;
  return (
    <Card
      testID="home-playtime-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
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
          <CardHeading testID="home-playtime-title">游玩时间</CardHeading>
          <View style={{ flex: 1, minWidth: 0 }} />
          <If when={play().running}>
            <StatusDot testID="home-playtime-dot" tone="accent" size={8} />
          </If>
          <PillBadge
            testID="home-playtime-badge"
            textTestID="home-playtime-badge-text"
            label={play().running ? "运行中" : "未运行"}
            tone={play().running ? "accent" : "neutral"}
          />
        </View>
        <If when={play().error != null}>
          <NoticeBanner notice={play().error} testID="home-playtime-error" />
        </If>
        <View
          testID="home-playtime-metrics"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
            gap: SPACE_2,
          }}
        >
          <SubtleCell
            testID="home-playtime-total"
            label="累计"
            labelTestID="home-playtime-total-label"
            value={play().totalLabel || "—"}
            valueTestID="home-playtime-total-value"
            style={{ width: "100%", minWidth: 0 }}
          />
          <SubtleCell
            testID="home-playtime-today"
            label="今日"
            labelTestID="home-playtime-today-label"
            value={play().todayLabel || "—"}
            valueTestID="home-playtime-today-value"
            style={{ width: "100%", minWidth: 0 }}
          />
          <SubtleCell
            testID="home-playtime-week"
            label="近 7 日"
            labelTestID="home-playtime-week-label"
            value={play().weekLabel || "—"}
            valueTestID="home-playtime-week-value"
            style={{ width: "100%", minWidth: 0 }}
          />
        </View>
      </View>
      <QuietLink
        testID="home-playtime-summary"
        label="查看游玩历史"
        onPress={() => props.onNavigate("game")}
      />
    </Card>
  );
}

function SignInCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const signIn = () => props.snap().signIn;
  const communityAction = () =>
    signIn().accountBound ? (signIn().communityActionLabel ?? null) : null;
  const gameAction = () =>
    signIn().accountBound ? (signIn().gameActionLabel ?? null) : null;
  return (
    <Card
      testID="home-signin-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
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
          <CardHeading testID="home-signin-title">每日签到</CardHeading>
          <View style={{ flex: 1, minWidth: 0 }} />
          <PillBadge
            testID="home-signin-badge"
            textTestID="home-signin-badge-text"
            label={signIn().badgeLabel}
            tone={toBadgeTone(signIn().badgeTone)}
          />
        </View>
        <If
          when={signIn().accountBound}
          else={
            <SubtleCell
              testID="home-signin-unbound"
              style={{
                width: "100%",
                minWidth: 0,
                alignItems: "stretch",
                padding: SPACE_3,
                gap: SPACE_2,
              }}
            >
              <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
                <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                  尚未绑定米哈游账号
                </Text>
                <Button
                  testID="home-signin-bind"
                  label="前往扫码绑定"
                  variant="outline"
                  onPress={() => props.onNavigate("account")}
                />
              </View>
            </SubtleCell>
          }
        >
          <SubtleCell
            testID="home-signin-bound-details"
            style={{
              width: "100%",
              minWidth: 0,
              alignItems: "stretch",
              padding: SPACE_3,
              gap: SPACE_2,
            }}
          >
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <PropertyRow
                variant="compact"
                testID="home-signin-community"
                label="社区签到"
                valueTestID="home-signin-community-value"
                value={signIn().communityValue}
                color={signInRowColor(
                  signIn().communityFailed,
                  signIn().communityValue,
                  signIn().communityActionLabel,
                )}
              />
              <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
              <PropertyRow
                variant="compact"
                testID="home-signin-game"
                label="游戏签到"
                valueTestID="home-signin-game-value"
                value={signIn().gameValue}
                color={signInRowColor(
                  signIn().gameFailed,
                  signIn().gameValue,
                  signIn().gameActionLabel,
                )}
              />
            </View>
          </SubtleCell>
        </If>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <If when={signIn().accountBound}>
          <QuietLink
            testID="home-signin-open"
            label="前往账号管理"
            onPress={() => props.onNavigate("account")}
          />
        </If>
        <View style={{ flex: 1, minWidth: 0 }} />
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <If when={communityAction()}>
            {(label) => (
              <Button
                testID="home-signin-community-quick"
                label={label()}
                variant="secondary"
                onPress={() => props.apply(NativeHomeGame.retryCommunitySignIn())}
              />
            )}
          </If>
          <If when={gameAction()}>
            {(label) => (
              <Button
                testID="home-signin-game-quick"
                label={label()}
                variant="secondary"
                onPress={() => props.apply(NativeHomeGame.requestManualGameSignIn())}
              />
            )}
          </If>
        </View>
      </View>
    </Card>
  );
}

function SpaceTile(props: {
  testID: string;
  countTestID: string;
  label: string;
  value: string;
  onPress: () => void;
}) {
  return (
    <SubtleCell
      testID={props.testID}
      accessibilityLabel={props.label}
      onPress={props.onPress}
      style={{ width: "100%", minWidth: 0, alignItems: "stretch" }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
          <Text
            testID={props.countTestID}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.value}
          </Text>
        </View>
        <Icon markup={ICON_CHEVRON_RIGHT} color={p().mutedInk} size={ICON_SMALL} />
      </View>
    </SubtleCell>
  );
}

function CurrentSpaceCard(props: {
  snap: () => HomeGameSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const space = () => props.snap().currentSpace;
  return (
    <Card
      testID="home-current-space-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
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
          <CardHeading testID="home-current-space-title">
            {space().hasUid ? space().uidLabel : "当前数据空间"}
          </CardHeading>
          <View style={{ flex: 1, minWidth: 0 }} />
          <PillBadge
            testID="home-current-space-badge"
            textTestID="home-current-space-badge-text"
            label={space().spacesLabel}
            tone="neutral"
          />
        </View>
        <If
          when={space().hasUid}
          else={
            <SubtleCell
              testID="home-current-space-empty"
              style={{
                width: "100%",
                minWidth: 0,
                alignItems: "stretch",
                padding: SPACE_3,
                gap: SPACE_2,
              }}
            >
              <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
                <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                  尚未选择游戏 UID
                </Text>
                <Button
                  testID="home-space-select-uid"
                  label="创建或选择 UID"
                  variant="outline"
                  onPress={() => props.onNavigate("account")}
                />
              </View>
            </SubtleCell>
          }
        >
          <View
            testID="home-space-grid"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              gap: SPACE_2,
            }}
          >
            <SpaceTile
              testID="home-space-tile-profile"
              countTestID="home-space-profile-count"
              label="已拥有角色"
              value={space().characterCount}
              onPress={() => props.onNavigate("profile")}
            />
            <SpaceTile
              testID="home-space-tile-wishes"
              countTestID="home-space-wishes-count"
              label="祈愿分析"
              value={space().wishCount}
              onPress={() => props.onNavigate("wishes")}
            />
            <SpaceTile
              testID="home-space-tile-inventory"
              countTestID="home-space-inventory-count"
              label="背包仓库"
              value={space().inventoryCount}
              onPress={() => props.onNavigate("inventory")}
            />
            <SpaceTile
              testID="home-space-tile-achievements"
              countTestID="home-space-achievements-count"
              label="成就管理"
              value={space().achievementCount}
              onPress={() => props.onNavigate("achievements")}
            />
          </View>
        </If>
      </View>
      <QuietLink
        testID="home-current-profile"
        label="切换或管理 UID"
        onPress={() => props.onNavigate("account")}
      />
    </Card>
  );
}

function PresetCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const preset = () => props.snap().preset;
  const reason = () => {
    if (preset().autoWearError) return preset().autoWearError;
    if (!preset().writable && preset().readOnlyHint) return preset().readOnlyHint;
    return null;
  };
  return (
    <Card
      testID="home-preset-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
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
          <CardHeading testID="home-preset-title">圣遗物预设与代理</CardHeading>
          <View style={{ flex: 1, minWidth: 0 }} />
          <View
            tooltip={
              <HintTooltip
                label={preset().detail}
                placement="bottom"
                maxWidth={360}
              />
            }
          >
            <PillBadge
              testID="home-preset-badge"
              textTestID="home-preset-badge-text"
              label={preset().label}
              tone={toBadgeTone(preset().tone)}
            />
          </View>
        </View>
        <SubtleCell
          testID="home-preset-details"
          style={{
            width: "100%",
            minWidth: 0,
            alignItems: "stretch",
            padding: SPACE_3,
            gap: SPACE_2,
          }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <If when={preset().autoWearSupported}>
              <View
                testID="home-preset-auto-wear-row"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_3,
                }}
              >
                <Text
                  style={{
                    flex: 1,
                    minWidth: 120,
                    fontSize: CONTROL,
                    color: preset().writable ? p().ink : p().mutedInk,
                  }}
                >
                  全局自动穿戴
                </Text>
                <Text
                  testID="home-preset-auto-wear-state"
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    flexShrink: 0,
                  }}
                >
                  {preset().autoWearState}
                </Text>
                <ToggleSwitch
                  testID="home-preset-auto-wear"
                  label="全局自动穿戴"
                  checked={preset().autoWearEnabled}
                  disabled={!preset().autoWearSwitchEnabled}
                  onChange={() => props.apply(NativeHomeGame.toggleAutoWear())}
                />
              </View>
            </If>
            <If when={preset().autoWearResult}>
              {(result) => (
                <Text
                  testID="home-preset-auto-result"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    fontSize: META,
                    color: p().bodyInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  最近：{result()}
                </Text>
              )}
            </If>
            <If when={reason() != null}>
              <>
                <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
                <Text
                  testID={
                    preset().autoWearError
                      ? "home-preset-auto-error"
                      : "home-preset-readonly"
                  }
                  style={{
                    width: "100%",
                    minWidth: 0,
                    fontSize: META,
                    color: preset().autoWearError ? p().dangerInk : p().mutedInk,
                  }}
                >
                  {reason() ?? ""}
                </Text>
              </>
            </If>
          </View>
        </SubtleCell>
      </View>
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
        <QuietLink
          testID="home-preset-open"
          label="管理角色预设"
          onPress={() => props.onNavigate("profile")}
        />
        <If when={!preset().writable}>
          <QuietLink
            testID="home-preset-open-plugins"
            label="前往插件管理"
            onPress={() => props.onNavigate("plugins")}
          />
        </If>
      </View>
    </Card>
  );
}

function HomeBody(props: {
  snap: () => HomeGameSnapshot;
  collapsed: boolean;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
  onOpenDetail: () => void;
  moreRef: (node: ViewRef | null) => void;
}) {
  const snap = props.snap;
  const contentWidth = () =>
    Math.min(
      windowSize().width -
        (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
        1,
      CONTENT_MAX_WIDTH,
    );
  const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
  const twoColumn = () => contentWidth() >= OVERVIEW_TWO_COLUMN_WIDTH;
  const refreshNote = () => props.apply(NativeHomeGame.refreshDailyNote());
  const dailyNote = () => snap().dailyNote;
  return (
    <View testID="launcher-home" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <LaunchBar
        snap={snap}
        apply={props.apply}
        onNavigate={props.onNavigate}
        narrow={narrow()}
      />
      <HomeTaskSummaryCard snap={snap} onNavigate={props.onNavigate} />
      <View
        testID="launcher-home-daily-focus"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: twoColumn()
            ? "minmax(0, 60fr) minmax(0, 40fr)"
            : "minmax(0, 1fr)",
          gap: SPACE_3,
          alignItems: "stretch",
        }}
      >
        <DailyNoteCard
          note={dailyNote}
          refresh={refreshNote}
          onMore={props.onOpenDetail}
          moreRef={props.moreRef}
          onNavigate={props.onNavigate}
          compact={narrow()}
        />
        <SignInCard
          snap={snap}
          apply={props.apply}
          onNavigate={props.onNavigate}
        />
      </View>
      <View
        testID="launcher-home-bottom"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: twoColumn()
            ? "repeat(3, minmax(0, 1fr))"
            : "minmax(0, 1fr)",
          gap: SPACE_3,
          alignItems: "stretch",
        }}
      >
        <PlaytimeCard snap={snap} onNavigate={props.onNavigate} />
        <CurrentSpaceCard snap={snap} onNavigate={props.onNavigate} />
        <PresetCard
          snap={snap}
          apply={props.apply}
          onNavigate={props.onNavigate}
        />
      </View>
      <ConfirmDialog
        testID="home-auto-wear-confirm-dialog"
        cancelTestID="home-auto-wear-confirm-cancel"
        confirmTestID="home-auto-wear-confirm-accept"
        open={snap().preset.autoWearConfirming}
        title="开启全局自动穿戴？"
        description="开启后，启动器会在登录后及场景或队伍变化时自动写入游戏内装备；可能移动其他角色正在使用的圣遗物，也可能仅部分成功。仅在启动器与游戏同时运行且游戏内代理可用时生效。"
        confirmLabel="开启"
        destructive={false}
        onCancel={() => props.apply(NativeHomeGame.cancelAutoWear())}
        onConfirm={() => props.apply(NativeHomeGame.confirmAutoWear())}
      />
    </View>
  );
}

/** TSX Home page. */
export function HomePage(props: HomePageProps) {
  const controller = createHomeGameController(props.active);
  const detailOpen = signal(false);
  const moreAnchor = signal<ViewRef | null>(null);
  const closeDetail = () => {
    detailOpen.set(false);
    setTimeout(() => moreAnchor()?.focus(), 0);
  };
  const contentWidth = () =>
    Math.min(
      windowSize().width -
        (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
        1,
      CONTENT_MAX_WIDTH,
    );
  const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
  return (
    <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
      <Scroll
        testID="launcher-home-scroll"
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
          <PageHeader
            title="首页"
            actions={
              <Button
                testID="home-library"
                label="游戏资料库"
                variant="secondary"
                onPress={() => props.onNavigate("encyclopedia")}
              />
            }
          />
          <HomeBody
            snap={controller.snapshot}
            collapsed={props.collapsed}
            apply={controller.apply}
            onNavigate={props.onNavigate}
            onOpenDetail={() => detailOpen.set(true)}
            moreRef={(node) => moreAnchor.set(node)}
          />
        </View>
      </Scroll>
      <DailyNoteDetailDialog
        open={() => detailOpen()}
        note={() => controller.snapshot().dailyNote}
        onRefresh={() => controller.apply(NativeHomeGame.refreshDailyNote())}
        onClose={closeDetail}
      />
    </View>
  );
}
