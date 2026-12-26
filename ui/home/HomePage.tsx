//! TSX Home page over the native Home/Game bridge.

import { Image, Scroll, Text, View, reduceMotion, windowSize } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { NativeHomeGame, type HomeGameSnapshot } from "genshin-go/native";
import {
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  IconButton,
  NoticeBanner,
  PageHeader,
  PillBadge,
  PropertyRow,
  QuietLink,
  SelectableButton,
  StatusDot,
  ToggleSwitch,
  focusRing,
  type BadgeTone,
} from "../design/components";
import { ICON_INFO } from "../design/icons";
import {
  CONTENT_MAX_WIDTH,
  HERO_MAX_HEIGHT,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
  TIGHT_CONTENT_WIDTH,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { createHomeGameController } from "../home-game/store";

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
      return "danger";
    default:
      return "neutral";
  }
}

function CardHeader(props: {
  title: string;
  titleID: string;
  badge: string;
  badgeID: string;
  badgeTextID: string;
  tone: BadgeTone;
}) {
  return (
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
      <CardHeading testID={props.titleID}>{props.title}</CardHeading>
      <View style={{ flex: 1, minWidth: 0 }} />
      <PillBadge
        testID={props.badgeID}
        textTestID={props.badgeTextID}
        label={props.badge}
        tone={props.tone}
      />
    </View>
  );
}

function PlaytimeSummary(props: {
  snap: () => HomeGameSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const play = () => props.snap().playtime;
  const running = () => play().running;
  const textColor = () => (running() ? p().accent : p().mutedInk);
  return (
    <BaseButton
      testID="home-playtime-summary"
      accessibilityLabel="游玩时间"
      onPress={() => props.onNavigate("game")}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: running() ? p().accent : p().border,
        backgroundColor: running() ? p().navActiveBg : p().surface,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{ backgroundColor: running() ? p().navActiveBg : p().cardHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      {running() ? (
        <StatusDot testID="home-playtime-dot" tone="accent" size={8} />
      ) : null}
      <View testID="home-playtime-text" style={{ flex: 1, minWidth: 0 }}>
        <Text
          style={{
            fontSize: META,
            color: textColor(),
            fontWeight: running() ? "600" : "400",
            fontVariant: ["tabular-nums"],
          }}
        >
          {play().summarySecond
            ? `${play().summaryFirst}\u00A0· ${play().summarySecond}`
            : play().summaryFirst}
        </Text>
      </View>
    </BaseButton>
  );
}

interface HomeTaskSummary {
  title: string;
  badge: string;
  message: string;
  progress: string;
  danger: boolean;
}

function homeTaskSummary(snap: HomeGameSnapshot): HomeTaskSummary | null {
  const install = snap.install;
  if (!install.available) return null;
  const fresh = install.fresh;
  if (fresh.homeVisible) {
    return {
      title: "下载国服官服",
      badge: fresh.phaseLabel,
      message: fresh.phaseMessageHome,
      progress: fresh.showProgress ? fresh.progressLabel : "",
      danger: fresh.phaseInterrupted,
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
            <CardHeading testID="home-task-summary-title">{task().title}</CardHeading>
            <View style={{ flex: 1, minWidth: 0 }} />
            <If when={task().badge !== ""}>
              <PillBadge
                testID="home-task-summary-badge"
                textTestID="home-task-summary-badge-text"
                label={task().badge}
                tone={task().danger ? "danger" : "neutral"}
              />
            </If>
          </View>
          <If when={task().message !== ""}>
            <Text
              testID="home-task-summary-message"
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: CONTROL,
                color: task().danger ? p().dangerInk : p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {task().message}
            </Text>
          </If>
          <If when={task().progress !== ""}>
            <Text
              testID="home-task-summary-progress"
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: BODY,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {task().progress}
            </Text>
          </If>
          <QuietLink
            testID="home-task-summary-game"
            label="前往游戏管理"
            onPress={() => props.onNavigate("game")}
          />
        </Card>
      )}
    </If>
  );
}

function HomeActions(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const ins = () => props.snap().installation;
  const launch = () => props.snap().launch;
  const capture = () => props.snap().capture;
  const task = () => homeTaskSummary(props.snap());
  return (
    <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
      <If when={launch().ready}>
        <Button
          testID="launcher-ordinary-launch"
          label={launch().label}
          variant="primary"
          disabled={launch().launching}
          onPress={() => props.apply(NativeHomeGame.requestLaunch())}
          style={{ maxWidth: "100%" }}
        />
      </If>
      <If when={capture().message}>
        <NoticeBanner notice={capture().message} />
      </If>
      <If when={capture().phase === "preparing"}>
        <Button
          label="直接启动游戏"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.skipCapture())}
        />
      </If>
      <If when={capture().phase === "synchronizing"}>
        <Button
          label="取消本次同步"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.cancelSync())}
        />
      </If>
      <If when={!launch().ready && ins().directories.length > 0}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
          <If when={ins().directories.length === 1}>
            <Text
              testID="launcher-home-candidate-path"
              style={{ width: "100%", minWidth: 0, fontSize: CONTROL, color: p().ink }}
            >
              {ins().directories[0]}
            </Text>
          </If>
          <If when={ins().directories.length > 1}>
            <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
              <Each of={ins().directories} key={(path) => path}>
                {(path) => (
                  <SelectableButton
                    label={`选择：${path()}`}
                    selected={ins().candidate === path()}
                    fullWidth
                    align="start"
                    onPress={() => props.apply(NativeHomeGame.selectCandidate(path()))}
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
      <If when={ins().emptyHome && !task()}>
        <Button
          testID="home-empty-pick"
          label="选择已有游戏"
          variant="primary"
          disabled={ins().picking}
          onPress={() => props.apply(NativeHomeGame.pickGameDirectory())}
        />
      </If>
    </View>
  );
}

function SignInCard(props: {
  snap: () => HomeGameSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const signIn = () => props.snap().signIn;
  return (
    <Card
      testID="home-signin-card"
      style={{ flex: 1, minWidth: 220, gap: SPACE_2, alignItems: "stretch" }}
    >
      <CardHeader
        title="每日签到"
        titleID="home-signin-title"
        badge={signIn().badgeLabel}
        badgeID="home-signin-badge"
        badgeTextID="home-signin-badge-text"
        tone={toBadgeTone(signIn().badgeTone)}
      />
      <If when={signIn().accountBound}>
        <View
          testID="home-signin-bound-details"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
            gap: SPACE_2,
          }}
        >
          <PropertyRow
            variant="compact"
            layout="stacked"
            testID="home-signin-account"
            label="米哈游账号"
            valueTestID="home-signin-account-value"
            value={signIn().accountId}
            color={p().bodyInk}
          />
          <PropertyRow
            variant="compact"
            layout="stacked"
            testID="home-signin-role"
            label="游戏角色"
            valueTestID="home-signin-role-value"
            value={signIn().roleLabel}
            color={p().bodyInk}
          />
          <PropertyRow
            variant="compact"
            layout="stacked"
            testID="home-signin-community"
            label="社区签到"
            valueTestID="home-signin-community-value"
            value={signIn().communityValue}
            color={signIn().communityFailed ? p().dangerInk : p().bodyInk}
          />
          <PropertyRow
            variant="compact"
            layout="stacked"
            testID="home-signin-game"
            label="游戏签到"
            valueTestID="home-signin-game-value"
            value={signIn().gameValue}
            color={signIn().gameFailed ? p().dangerInk : p().bodyInk}
          />
        </View>
      </If>
      <View style={{ flex: 1, minHeight: SPACE_1 }} />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <QuietLink
          testID="home-signin-open"
          label="前往账号管理"
          onPress={() => props.onNavigate("account")}
        />
      </View>
    </Card>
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
      style={{ flex: 1, minWidth: 220, gap: SPACE_2, alignItems: "stretch" }}
    >
      <CardHeader
        title="当前数据空间"
        titleID="home-current-space-title"
        badge={space().spacesLabel}
        badgeID="home-current-space-badge"
        badgeTextID="home-current-space-badge-text"
        tone="neutral"
      />
      <PropertyRow
        variant="compact"
        layout="stacked"
        testID="home-current-uid"
        label="当前游戏 UID"
        valueTestID="home-current-uid-value"
        value={space().uidLabel}
        color={p().bodyInk}
      />
      <View style={{ flex: 1, minHeight: SPACE_1 }} />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <QuietLink
          testID="home-current-profile"
          label="管理游戏 UID"
          onPress={() => props.onNavigate("account")}
        />
        <QuietLink
          testID="home-current-library"
          label="打开游戏资料库"
          onPress={() => props.onNavigate("encyclopedia")}
        />
      </View>
    </Card>
  );
}

function PresetCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const preset = () => props.snap().preset;
  return (
    <Card testID="home-preset-card" style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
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
        <CardHeading testID="home-preset-title">圣遗物预设与游戏内代理</CardHeading>
        <View style={{ flex: 1, minWidth: 0 }} />
        <PillBadge
          testID="home-preset-badge"
          textTestID="home-preset-badge-text"
          label={preset().label}
          tone={toBadgeTone(preset().tone)}
        />
        <IconButton
          testID="home-preset-info"
          icon={ICON_INFO}
          label={`预设状态：${preset().detail}`}
          tooltip={preset().detail}
        />
      </View>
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
              fontSize: BODY,
              color: preset().writable ? p().ink : p().mutedInk,
            }}
          >
            全局自动穿戴
          </Text>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
              flexShrink: 0,
            }}
          >
            <ToggleSwitch
              testID="home-preset-auto-wear"
              label="全局自动穿戴"
              checked={preset().autoWearEnabled}
              disabled={!preset().autoWearSwitchEnabled}
              onChange={() => props.apply(NativeHomeGame.toggleAutoWear())}
            />
            <Text
              testID="home-preset-auto-wear-state"
              style={{ fontSize: META, color: p().mutedInk, flexShrink: 0 }}
            >
              {preset().autoWearState}
            </Text>
          </View>
        </View>
      </If>
      <If when={preset().autoWearResult}>
        {(result) => (
          <PropertyRow
            variant="compact"
            layout="stacked"
            testID="home-preset-auto-result"
            label="最近自动穿戴"
            valueTestID="home-preset-auto-result-value"
            value={result()}
            color={p().bodyInk}
          />
        )}
      </If>
      <If when={preset().autoWearError}>
        {(error) => (
          <View
            testID="home-preset-auto-error"
            style={{ width: "100%", minWidth: 0 }}
          >
            <Text style={{ width: "100%", minWidth: 0, fontSize: META, color: p().dangerInk }}>
              {error()}
            </Text>
          </View>
        )}
      </If>
      <If when={!preset().writable && preset().readOnlyHint}>
        {(hint) => (
          <View testID="home-preset-readonly">
            <Text style={{ fontSize: META, color: p().mutedInk }}>{hint()}</Text>
          </View>
        )}
      </If>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <QuietLink
          testID="home-preset-open"
          label="打开已拥有角色"
          onPress={() => props.onNavigate("profile")}
        />
        <If when={!preset().writable}>
          <QuietLink
            testID="home-preset-open-plugins"
            label="打开插件管理"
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
  landscape: string;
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
  const tight = () => contentWidth() < TIGHT_CONTENT_WIDTH;
  const copyWidth = () => Math.min(360, Math.max(236, contentWidth() * 0.42));
  const copyPadding = () => (tight() ? SPACE_2 : narrow() ? SPACE_4 : 32);
  const ins = () => snap().installation;
  return (
    <View testID="launcher-home" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <Card
        testID="launcher-home-hero"
        style={{
          width: "100%",
          maxHeight: narrow() ? undefined : HERO_MAX_HEIGHT,
          minWidth: 0,
          flexDirection: narrow() ? "column" : "row",
          overflow: "hidden",
          padding: 0,
          gap: 0,
          alignItems: "stretch",
        }}
      >
        <View
          testID="launcher-home-copy"
          style={{
            width: narrow() ? "100%" : copyWidth(),
            maxWidth: "100%",
            minWidth: 0,
            flexShrink: 0,
            minHeight: narrow() ? undefined : 180,
            padding: copyPadding(),
            gap: SPACE_3,
            justifyContent: "center",
            alignItems: "flex-start",
            overflow: "hidden",
          }}
        >
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>Windows · 国服官服</Text>
          <If when={!homeTaskSummary(snap())}>
            <NoticeBanner notice={ins().message} />
          </If>
          <HomeActions snap={snap} apply={props.apply} />
          <PlaytimeSummary snap={snap} onNavigate={props.onNavigate} />
        </View>
        <Image
          testID="launcher-home-landscape"
          src={props.landscape}
          style={{
            flex: narrow() ? undefined : 1,
            width: narrow() ? "100%" : undefined,
            height: narrow() ? 168 : undefined,
            minWidth: 0,
            flexShrink: 0,
            objectFit: "cover",
          }}
        />
      </Card>
      <HomeTaskSummaryCard snap={snap} onNavigate={props.onNavigate} />
      <View
        testID="launcher-home-cards"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_3,
        }}
      >
        <SignInCard snap={snap} onNavigate={props.onNavigate} />
        <CurrentSpaceCard snap={snap} onNavigate={props.onNavigate} />
      </View>
      <View
        testID="home-install-row"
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
          testID="home-install-directory-value"
          style={{
            flex: 1,
            minWidth: 160,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {ins().savedText}
        </Text>
      </View>
      <PresetCard snap={snap} apply={props.apply} onNavigate={props.onNavigate} />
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
  const landscape = NativeHomeGame.landscape() as string;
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
              label="管理游戏"
              variant="secondary"
              onPress={() => props.onNavigate("game")}
            />
          }
        />
        <HomeBody
          snap={controller.snapshot}
          collapsed={props.collapsed}
          apply={controller.apply}
          onNavigate={props.onNavigate}
          landscape={landscape}
        />
      </View>
    </Scroll>
  );
}
