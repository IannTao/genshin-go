//! TSX Home page over the native Home/Game bridge.

import { Image, Scroll, Text, View, reduceMotion, windowSize } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import { NativeHomeGame, type HomeGameSnapshot } from "genshin-go/native";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  PillBadge,
  StatusDot,
  ToggleSwitch,
  type BadgeTone,
} from "../design/components";
import { ICON_GAMEPAD, ICON_SETTINGS } from "../design/icons";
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
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { createHomeGameController } from "../home-game/store";

export interface HomePageProps {
  active: () => boolean;
  collapsed: boolean;
  onNavigate: (page: PageKey) => void;
}

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function toBadgeTone(tone: string): BadgeTone {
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

function NoticeBanner(props: { notice: { tone: string; message: string } | null | undefined }) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <AlertBanner tone={toAlertTone(notice().tone)} message={notice().message} />
      )}
    </If>
  );
}

function PropertyRow(props: {
  testID: string;
  label: string;
  valueID: string;
  value: string;
  color?: string;
}) {
  return (
    <View testID={props.testID} style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        testID={props.valueID}
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: BODY,
          color: props.color ?? p().bodyInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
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
      <View
        testID="home-playtime-text"
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <Text
          style={{
            fontSize: META,
            color: textColor(),
            fontWeight: running() ? "700" : "400",
            fontVariant: ["tabular-nums"],
          }}
        >
          {play().summaryFirst}
        </Text>
        <If when={play().summarySecond}>
          {(second) => (
            <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_1 }}>
              <Text style={{ fontSize: META, color: textColor() }}>·</Text>
              <Text
                style={{
                  fontSize: META,
                  color: textColor(),
                  fontWeight: running() ? "700" : "400",
                  fontVariant: ["tabular-nums"],
                }}
              >
                {second()}
              </Text>
            </View>
          )}
        </If>
      </View>
    </BaseButton>
  );
}

function HomeActions(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const ins = () => props.snap().installation;
  const launch = () => props.snap().launch;
  const capture = () => props.snap().capture;
  const fresh = () => props.snap().install.fresh;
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
                  <CandidateButton
                    path={path()}
                    selected={ins().candidate === path()}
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
      <If when={ins().emptyHome}>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Button
            label="选择已有游戏"
            variant="secondary"
            disabled={ins().picking}
            onPress={() => props.apply(NativeHomeGame.pickGameDirectory())}
          />
          <If when={ins().supportsInstall}>
            <Button
              label="下载安装"
              variant="secondary"
              onPress={() => {
                props.onNavigate("game");
                props.apply(NativeHomeGame.pickInstall());
              }}
            />
          </If>
        </View>
      </If>
      <If when={fresh().homeVisible}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "flex-start", gap: SPACE_2 }}>
          <If when={fresh().phaseInterrupted}>
            <AlertBanner tone="danger" message={fresh().phaseMessageHome} />
          </If>
          <If when={!fresh().phaseInterrupted}>
            <Text
              style={{
                fontSize: CONTROL,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {fresh().phaseMessageHome}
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
        </View>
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
    <Card testID="home-signin-card" style={{ flex: 1, minWidth: 220, gap: SPACE_2 }}>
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
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          <PropertyRow
            testID="home-signin-account"
            label="米哈游账号"
            valueID="home-signin-account-value"
            value={signIn().accountId}
          />
          <PropertyRow
            testID="home-signin-role"
            label="游戏角色"
            valueID="home-signin-role-value"
            value={signIn().roleLabel}
          />
          <PropertyRow
            testID="home-signin-community"
            label="社区签到"
            valueID="home-signin-community-value"
            value={signIn().communityValue}
            color={signIn().communityFailed ? p().dangerInk : p().bodyInk}
          />
          <PropertyRow
            testID="home-signin-game"
            label="游戏签到"
            valueID="home-signin-game-value"
            value={signIn().gameValue}
            color={signIn().gameFailed ? p().dangerInk : p().bodyInk}
          />
        </View>
      </If>
      <If when={!signIn().accountBound}>
        <Text
          testID="home-signin-unbound-hint"
          style={{ width: "100%", minWidth: 0, fontSize: BODY, color: p().mutedInk }}
        >
          绑定米哈游账号后可查看社区签到与游戏签到状态。
        </Text>
      </If>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <Button
          testID="home-signin-open"
          label="前往账号管理"
          variant="secondary"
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
    <Card testID="home-current-space-card" style={{ flex: 1, minWidth: 220, gap: SPACE_2 }}>
      <CardHeader
        title="当前数据空间"
        titleID="home-current-space-title"
        badge={space().spacesLabel}
        badgeID="home-current-space-badge"
        badgeTextID="home-current-space-badge-text"
        tone="neutral"
      />
      <PropertyRow
        testID="home-current-uid"
        label="当前游戏 UID"
        valueID="home-current-uid-value"
        value={space().uidLabel}
      />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <Button
          testID="home-current-profile"
          label="管理游戏 UID"
          variant="secondary"
          onPress={() => props.onNavigate("account")}
        />
        <Button
          testID="home-current-library"
          label="打开游戏资料库"
          variant="secondary"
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
        <View
          accessibilityHint={preset().detail}
          tooltip={
            <Tooltip
              delay={150}
              placement="top"
              style={{
                paddingHorizontal: SPACE_2,
                paddingVertical: SPACE_1,
                borderRadius: RADIUS_CONTROL,
                backgroundColor: p().tooltipBg,
              }}
            >
              <Text style={{ fontSize: META, color: p().tooltipInk }}>
                {preset().detail}
              </Text>
            </Tooltip>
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
      <If when={preset().autoWearSupported}>
        <View
          testID="home-preset-auto-wear-row"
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
              flex: 1,
              minWidth: 160,
              fontSize: BODY,
              color: preset().writable ? p().ink : p().mutedInk,
            }}
          >
            全局自动穿戴（默认关闭）
          </Text>
          <ToggleSwitch
            testID="home-preset-auto-wear"
            label="全局自动穿戴"
            checked={preset().autoWearEnabled}
            disabled={!preset().autoWearSwitchEnabled}
            onChange={() => props.apply(NativeHomeGame.toggleAutoWear())}
          />
          <Text
            testID="home-preset-auto-wear-state"
            style={{ fontSize: META, color: p().mutedInk }}
          >
            {preset().autoWearState}
          </Text>
        </View>
      </If>
      <If when={preset().autoWearResult}>
        {(result) => (
          <PropertyRow
            testID="home-preset-auto-result"
            label="最近自动穿戴"
            valueID="home-preset-auto-result-value"
            value={result()}
          />
        )}
      </If>
      <If when={preset().autoWearError}>
        {(error) => (
          <View
            testID="home-preset-auto-error"
            style={{ width: "100%", minWidth: 0 }}
          >
            <Text style={{ width: "100%", minWidth: 0, fontSize: META, color: p().mutedInk }}>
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
        <Button
          testID="home-preset-open"
          label="打开已拥有角色"
          variant="secondary"
          onPress={() => props.onNavigate("profile")}
        />
        <If when={!preset().writable}>
          <Button
            testID="home-preset-open-plugins"
            label="打开插件管理"
            variant="secondary"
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
      <View
        testID="launcher-home-hero"
        style={{
          width: "100%",
          maxHeight: HERO_MAX_HEIGHT,
          minWidth: 0,
          flexDirection: "row",
          borderRadius: RADIUS_CONTROL,
          overflow: "hidden",
          backgroundColor: p().card,
          borderWidth: 1,
          borderColor: p().border,
        }}
      >
        <View
          testID="launcher-home-copy"
          style={{
            width: copyWidth(),
            maxWidth: "100%",
            minWidth: 0,
            flexShrink: 0,
            minHeight: narrow() ? 220 : 280,
            padding: copyPadding(),
            gap: SPACE_3,
            justifyContent: "center",
            alignItems: "flex-start",
            overflow: "hidden",
          }}
        >
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>Windows · 国服官服</Text>
          <NoticeBanner notice={ins().message} />
          <PlaytimeSummary snap={snap} onNavigate={props.onNavigate} />
          <HomeActions snap={snap} apply={props.apply} onNavigate={props.onNavigate} />
        </View>
        <Image
          testID="launcher-home-landscape"
          src={props.landscape}
          style={{ flex: 1, minWidth: 0, objectFit: "cover" }}
        />
      </View>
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
        <Button
          testID="home-install-game"
          label="打开游戏管理"
          icon={ICON_GAMEPAD}
          variant="secondary"
          onPress={() => props.onNavigate("game")}
        />
        <Button
          testID="home-install-plugins"
          label="打开插件管理"
          icon={ICON_SETTINGS}
          variant="secondary"
          onPress={() => props.onNavigate("plugins")}
        />
      </View>
      <PresetCard snap={snap} apply={props.apply} onNavigate={props.onNavigate} />
      <ConfirmDialog
        testID="home-auto-wear-confirm-dialog"
        cancelTestID="home-auto-wear-confirm-cancel"
        confirmTestID="home-auto-wear-confirm-accept"
        open={snap().preset.autoWearConfirming}
        title="开启全局自动穿戴？"
        description="开启全局自动穿戴后，启动器会在实际登录 UID 可读以及场景或队伍变化时自动写入游戏内装备状态。该操作可能移动其他角色正在使用的圣遗物，也可能因实例缺失或指纹不符仅部分成功；并且仅在启动器与游戏同时运行且游戏内代理可用时生效。此确认独立于插件注入，确认后将按本机数据目录保存。"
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
            <Text style={{ fontSize: PAGE_TITLE, color: p().ink }}>首页</Text>
          </View>
          <Button
            label="管理游戏"
            variant="secondary"
            onPress={() => props.onNavigate("game")}
          />
        </View>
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
