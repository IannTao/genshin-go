//! TSX account management page: MiYouShe QR authorization, UID data spaces,
//! community sign-in and game sign-in calendars over the native account bridge.

import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Image, Scroll, Text, View, effect, signal, windowSize } from "nsh";
import { Button as BaseButton, Input, Tooltip } from "nsh/base";
import {
  NativeAccount,
  type AccountSnapshot,
  type DataMetricSnapshot,
  type HeroSnapshot,
  type NoticeSnapshot,
} from "genshin-go/native";
import type { PageKey } from "../shell/navigation";
import {
  AlertBanner,
  Avatar,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  Icon,
  IconButton,
  PillBadge,
  ToggleSwitch,
  type BadgeTone,
} from "../design/components";
import {
  ICON_CALENDAR,
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_RIGHT,
  ICON_COMPASS,
  ICON_EYE,
  ICON_EYE_OFF,
  ICON_HEART,
  ICON_LAYERS,
  ICON_STAR,
  ICON_TROPHY,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_6,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";

interface AccountActions {
  run: (action: Promise<AccountSnapshot>) => void;
  apply: (next: AccountSnapshot) => void;
  deleteHistory: (uid: string) => void;
}

type SnapshotAccessor = () => AccountSnapshot;

function noticeTone(tone: string): Tone {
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

function gameTone(tone: string): BadgeTone {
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

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function qrUri(svg: string): string {
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

function Hairline() {
  return <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />;
}

function NoticeBanner(props: { testID?: string; notice: NoticeSnapshot | null | undefined }) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={noticeTone(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
  );
}

function PropertyLine(props: { label: string; value: string; tabular?: boolean }) {
  return (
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
      <Text style={{ width: 96, flexShrink: 0, fontSize: BODY, color: p().mutedInk }}>
        {props.label}
      </Text>
      <View style={{ flex: 1, minWidth: 0 }}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: props.tabular === false ? undefined : ["tabular-nums"],
          }}
        >
          {props.value}
        </Text>
      </View>
    </View>
  );
}

function CompactStat(props: { icon: string; label: string; value: string; testID: string }) {
  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        minWidth: 0,
      }}
    >
      <Icon markup={props.icon} color={p().mutedInk} size={16} />
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <View testID={props.testID}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.value}
        </Text>
      </View>
    </View>
  );
}

function Disclosure(props: {
  testID: string;
  toggleTestID: string;
  contentTestID: string;
  title: string;
  summary: string;
  open: boolean;
  onToggle: () => void;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        overflow: "hidden",
      }}
    >
      <BaseButton
        testID={props.toggleTestID}
        role="button"
        accessibilityLabel={props.title}
        accessibilityState={{ expanded: props.open }}
        expanded={props.open}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          backgroundColor: p().card,
        }}
        hoverStyle={{ backgroundColor: p().navHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Icon
          markup={props.open ? ICON_CHEVRON_DOWN : ICON_CHEVRON_RIGHT}
          color={p().mutedInk}
          size={16}
        />
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
          {props.title}
        </Text>
        <Text style={{ fontSize: META, color: p().mutedInk }}>{props.summary}</Text>
      </BaseButton>
      <If when={props.open}>
        <View
          testID={props.contentTestID}
          style={{
            width: "100%",
            minWidth: 0,
            padding: SPACE_3,
            borderTopWidth: 1,
            borderColor: p().border,
          }}
        >
          {props.children}
        </View>
      </If>
    </View>
  );
}

function HeaderActions(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  return (
    <View
      testID="account-header-actions"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <Button
        testID="account-uid-switcher-toggle"
        label={props.snap().header.uidSwitcherLabel}
        tooltip={props.snap().header.uidSwitcherTooltip}
        variant="secondary"
        onPress={() => props.actions.run(NativeAccount.toggleUidPanel())}
      />
      <If when={props.snap().header.primaryAction}>
        {(action) => (
          <Button
            testID="account-primary-cta"
            label={action().label}
            variant="primary"
            disabled={!action().enabled}
            onPress={() => {
              if (action().kind === "refresh") {
                props.actions.run(NativeAccount.refreshProfile());
              } else {
                props.actions.run(NativeAccount.startScan());
              }
            }}
          />
        )}
      </If>
    </View>
  );
}

function HeroContent(props: { hero: HeroSnapshot; masked: boolean; onToggleMasked: () => void }) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_3,
      }}
    >
      <Avatar size={56} src={props.hero.avatarSrc} />
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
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
          <Text style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}>
            {props.hero.displayName}
          </Text>
          <If when={props.hero.regionName}>
            {(region) => <PillBadge label={region()} tone="neutral" />}
          </If>
        </View>
        <Text style={{ fontSize: META, color: p().mutedInk }}>{props.hero.relation}</Text>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View testID="account-active-uid">
            <Text
              style={{
                fontSize: META,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`UID ${props.masked ? props.hero.uidMasked : props.hero.uidFull}`}
            </Text>
          </View>
          <IconButton
            testID="account-uid-mask-toggle"
            icon={props.masked ? ICON_EYE_OFF : ICON_EYE}
            label={props.masked ? "显示完整 UID" : "隐藏完整 UID"}
            onPress={props.onToggleMasked}
          />
        </View>
      </View>
    </View>
  );
}

function StatsRow(props: { hero: HeroSnapshot }) {
  return (
    <View
      testID="account-stats-row"
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_3,
      }}
    >
      <CompactStat
        icon={ICON_COMPASS}
        label="冒险等阶"
        value={props.hero.adventureRank}
        testID="account-stat-adventure-rank"
      />
      <CompactStat
        icon={ICON_CALENDAR}
        label="活跃天数"
        value={props.hero.activeDays}
        testID="account-stat-active-days"
      />
      <CompactStat
        icon={ICON_TROPHY}
        label="成就总数"
        value={props.hero.achievements}
        testID="account-stat-achievements"
      />
      <CompactStat
        icon={ICON_HEART}
        label="好感满级角色"
        value={props.hero.friendship}
        testID="account-stat-friendship"
      />
      <CompactStat
        icon={ICON_LAYERS}
        label="深境螺旋"
        value={props.hero.abyss}
        testID="account-stat-abyss"
      />
      <CompactStat
        icon={ICON_STAR}
        label="幻想真境剧诗"
        value={props.hero.theater}
        testID="account-stat-theater"
      />
    </View>
  );
}

function AuthorizationCard(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  const removalOpen = signal(false);
  return (
    <If
      when={props.snap().authorization.accountId}
      else={
        <View
          testID="account-authorization-card"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "flex-start" }}
        >
          <CardHeading>米游社授权</CardHeading>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>尚未保存米哈游账号</Text>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            请点击上方「扫码添加米哈游账号」；授权后将自动检查社区签到与游戏签到，并同步米游社资料。
          </Text>
        </View>
      }
    >
      {(accountId) => (
        <View
          testID="account-authorization-card"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "flex-start" }}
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
                fontVariant: ["tabular-nums"],
              }}
            >
              {`米哈游账号：${accountId()}`}
            </Text>
            <PillBadge
              label={props.snap().authorization.statusLabel}
              tone={props.snap().authorization.needsRenewal ? "neutral" : "accent"}
            />
          </View>
          <Text
            style={{
              fontSize: BODY,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`已验证游戏 UID：${props.snap().authorization.verifiedUid ?? ""}`}
          </Text>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            自动签到策略：启动器打开、北京跨日与系统唤醒时检查社区签到与已开启的游戏签到。
          </Text>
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
            <If when={props.snap().authorization.canRescan}>
              <Button
                label={`重新扫码：${accountId()}`}
                variant="secondary"
                onPress={() => props.actions.run(NativeAccount.startScan())}
              />
            </If>
            <If when={props.snap().authorization.canManage}>
              <Button
                label="管理授权"
                variant="secondary"
                onPress={() => props.actions.run(NativeAccount.toggleManagement())}
              />
            </If>
          </View>
          <If when={props.snap().authorization.managing}>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                gap: SPACE_2,
                alignItems: "flex-start",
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
                <Button
                  label={`检查授权：${accountId()}`}
                  variant="secondary"
                  disabled={props.snap().authorization.checking}
                  onPress={() =>
                    props.actions.run(NativeAccount.checkAuthorization(accountId()))
                  }
                />
                <Button
                  label={`移除账号：${accountId()}`}
                  variant="secondary"
                  onPress={() => removalOpen.set(true)}
                />
              </View>
              <ConfirmDialog
                testID="account-removal-dialog"
                cancelTestID="account-removal-cancel"
                confirmTestID="account-removal-confirm"
                open={removalOpen()}
                title={`移除米哈游账号 ${accountId()}？`}
                description={`移除后，米哈游账号 ${accountId()} 的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地已拥有角色记录会保留。`}
                confirmLabel="移除米哈游账号"
                onCancel={() => removalOpen.set(false)}
                onConfirm={() => {
                  removalOpen.set(false);
                  props.actions.run(NativeAccount.removeAccount());
                }}
              />
            </View>
          </If>
        </View>
      )}
    </If>
  );
}

function DataMetricCard(props: {
  metric: DataMetricSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const body = (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.metric.title}</Text>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "baseline",
          gap: SPACE_2,
        }}
      >
        <View testID={props.metric.valueTestId}>
          <Text
            style={{
              fontSize: CONTROL,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.metric.value}
          </Text>
        </View>
        <View testID={props.metric.deltaTestId}>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.metric.delta}
          </Text>
        </View>
      </View>
    </View>
  );
  const style: ViewStyle = {
    flex: 1,
    minWidth: 168,
    minHeight: 0,
    paddingHorizontal: SPACE_2,
    paddingVertical: SPACE_1,
    borderRadius: RADIUS_CONTROL,
    alignItems: "flex-start",
  };
  if (props.metric.actionTarget && props.metric.actionLabel) {
    const target = props.metric.actionTarget;
    return (
      <BaseButton
        testID={props.metric.cardTestId}
        role="button"
        accessibilityLabel={props.metric.actionLabel}
        onPress={() => props.onNavigate(target as PageKey)}
        style={style}
        hoverStyle={{ backgroundColor: p().navHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        {body}
      </BaseButton>
    );
  }
  return (
    <View testID={props.metric.cardTestId} style={style}>
      {body}
    </View>
  );
}

function DataOverview(props: {
  sourceText: string;
  sourceTooltip: string;
  metrics: DataMetricSnapshot[];
  onNavigate: (page: PageKey) => void;
}) {
  return (
    <View
      testID="account-data-overview"
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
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
        <CardHeading>数据概览</CardHeading>
        <View style={{ flex: 1, minWidth: 0 }} />
        <View
          testID="account-source-summary"
          tooltip={
            <Tooltip
              delay={150}
              placement="bottom"
              style={{
                backgroundColor: p().tooltipBg,
                borderRadius: RADIUS_CONTROL,
                paddingHorizontal: SPACE_2,
                paddingVertical: SPACE_1,
                borderWidth: 1,
                borderColor: p().border,
              }}
            >
              <Text style={{ fontSize: META, color: p().tooltipInk }}>
                {props.sourceTooltip}
              </Text>
            </Tooltip>
          }
        >
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.sourceText}
          </Text>
        </View>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_3,
        }}
      >
        <Each of={props.metrics} key={(metric) => metric.cardTestId}>
          {(metric) => (
            <DataMetricCard metric={metric()} onNavigate={props.onNavigate} />
          )}
        </Each>
      </View>
    </View>
  );
}

function OverviewSection(props: {
  snap: SnapshotAccessor;
  actions: AccountActions;
  onNavigate: (page: PageKey) => void;
}) {
  const uidMasked = signal(false);
  return (
    <If
      when={!props.snap().overview.empty}
      else={
        <View
          testID="account-overview-empty"
          style={{
            width: "100%",
            minWidth: 0,
            gap: SPACE_2,
            padding: SPACE_4,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: p().border,
            backgroundColor: p().card,
            alignItems: "flex-start",
          }}
        >
          <CardHeading>尚未保存米哈游账号</CardHeading>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            {
              "扫码添加米哈游账号后，会自动创建绑定的游戏 UID 数据空间并同步资料；也可以打开 UID 管理先使用本地游戏数据空间。"
            }
          </Text>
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
            <If when={props.snap().scan.kind === "idle"}>
              <Button
                testID="account-primary-cta"
                label="扫码添加米哈游账号"
                variant="primary"
                onPress={() => props.actions.run(NativeAccount.startScan())}
              />
            </If>
            <Button
              label="打开 UID 管理"
              variant="secondary"
              onPress={() => props.actions.run(NativeAccount.openUidPanel())}
            />
          </View>
        </View>
      }
    >
      {() => (
        <View
          testID="account-overview-section"
          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
        >
          <If when={props.snap().overview.hero}>
            {(hero) => (
              <Card
                testID="account-hero-card"
                style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
              >
                <HeroContent
                  hero={hero()}
                  masked={uidMasked()}
                  onToggleMasked={() => uidMasked.update((value) => !value)}
                />
                <Hairline />
                <StatsRow hero={hero()} />
                <Hairline />
                <AuthorizationCard snap={props.snap} actions={props.actions} />
              </Card>
            )}
          </If>
          <NoticeBanner notice={props.snap().overview.refreshNotice} />
        </View>
      )}
    </If>
  );
}

function FeedbackSection(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  return (
    <If when={props.snap().scan.kind !== "idle" || props.snap().message !== null}>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "flex-start" }}>
        <If when={props.snap().scan.targetAccountId}>
          {(accountId) => (
            <Text
              style={{
                fontSize: CONTROL,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`正在续期米哈游账号：${accountId()}`}
            </Text>
          )}
        </If>
        <NoticeBanner notice={props.snap().message} />
        <If when={props.snap().scan.qrSvg}>
          {(svg) => (
            <Image
              testID="authorization-qr"
              accessibilityLabel="米游社授权二维码"
              src={qrUri(svg())}
              style={{
                width: 260,
                height: 260,
                borderRadius: RADIUS_CONTROL,
                backgroundColor: p().card,
              }}
            />
          )}
        </If>
        <If when={props.snap().scan.qrError}>
          {(error) => <AlertBanner tone="danger" message={error()} />}
        </If>
        <If when={props.snap().scan.kind === "retry"}>
          <Button
            label="刷新二维码"
            variant="secondary"
            onPress={() => props.actions.run(NativeAccount.startScan())}
          />
        </If>
        <If when={props.snap().scan.kind !== "idle"}>
          <Button
            label="取消扫码"
            variant="secondary"
            onPress={() => props.actions.run(NativeAccount.cancelScan())}
          />
        </If>
      </View>
    </If>
  );
}

function SpacesPanel(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  const uidDraft = signal("");
  const pendingDelete = signal<string | null>(null);
  const createUid = () => {
    NativeAccount.createUid(uidDraft())
      .then((next) => {
        props.actions.apply(next);
        if (
          next.spaces.message?.tone === "accent" &&
          next.spaces.message.message.startsWith("已打开 UID")
        ) {
          uidDraft.set("");
        }
      })
      .catch(() => {});
  };
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        display: props.snap().spaces.open ? "flex" : "none",
      }}
    >
      <Card
        testID="account-spaces-panel"
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <CardHeading>游戏 UID 数据空间</CardHeading>
        <Text style={{ fontSize: META, color: p().mutedInk }}>
          每个游戏 UID 拥有独立的已拥有角色记录、祈愿记录、背包快照、成就与养成计划。
        </Text>
        <View testID="account-active-uid-label">
          <Text
            style={{
              fontSize: CONTROL,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.snap().spaces.activeUidLabel}
          </Text>
        </View>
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
          <Each of={props.snap().spaces.uids} key={(space) => space.uid}>
            {(space) => (
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                  minWidth: 0,
                }}
              >
                <Button
                  testID={space().testId}
                  label={space().label}
                  variant="secondary"
                  onPress={() =>
                    props.actions.run(NativeAccount.selectUid(space().uid))
                  }
                />
                {space().bound ? <PillBadge label="已绑定" tone="accent" /> : null}
              </View>
            )}
          </Each>
        </View>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            gap: SPACE_2,
            alignItems: "flex-start",
          }}
        >
          <Input
            testID="game-uid"
            accessibilityLabel="游戏 UID"
            placeholder="输入要添加的游戏 UID"
            value={uidDraft()}
            onChange={({ value }) => uidDraft.set(value)}
            style={{
              width: 220,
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
          <Button
            testID="account-create-uid"
            label="创建 UID 数据空间"
            variant="secondary"
            onPress={createUid}
          />
        </View>
        <If when={props.snap().spaces.historyUid}>
          {(uid) => (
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
              <Button
                label="资料管理"
                variant="secondary"
                onPress={() =>
                  props.actions.run(NativeAccount.toggleHistoryManagement())
                }
              />
              <If when={props.snap().spaces.historyManaging}>
                <Button
                  label="删除历史记录"
                  variant="secondary"
                  onPress={() => {
                    props.actions.run(NativeAccount.clearSpacesMessage());
                    pendingDelete.set(uid());
                  }}
                />
              </If>
              <ConfirmDialog
                testID="profile-history-delete-dialog"
                cancelTestID="profile-history-delete-cancel"
                confirmTestID="profile-history-delete-confirm"
                open={pendingDelete() !== null}
                title={`删除 UID ${pendingDelete() ?? uid()} 的历史记录？`}
                description={`将清除 UID ${pendingDelete() ?? uid()} 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。`}
                confirmLabel="删除历史记录"
                onCancel={() => pendingDelete.set(null)}
                onConfirm={() => {
                  const target = pendingDelete();
                  pendingDelete.set(null);
                  if (target) props.actions.deleteHistory(target);
                }}
              />
            </View>
          )}
        </If>
        <NoticeBanner notice={props.snap().spaces.message} />
      </Card>
    </View>
  );
}

function CommunitySection(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  const calendarOpen = signal(false);
  return (
    <If when={props.snap().community.visible}>
      <View
        testID="community-sign-in-today"
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <Card style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "baseline",
              gap: SPACE_2,
            }}
          >
            <CardHeading>社区签到</CardHeading>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              米游社社区 · 米游币奖励
            </Text>
          </View>
          <View testID="community-sign-in-status">
            <Text
              style={{
                fontSize: CONTROL,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {props.snap().community.statusLabel}
            </Text>
          </View>
          <NoticeBanner
            testID="community-sign-in-notice"
            notice={props.snap().community.notice}
          />
          <PropertyLine label="今日奖励" value={props.snap().community.rewardLabel} />
          <PropertyLine label="时区" value="北京时间（UTC+08:00）" tabular={false} />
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
            <If when={props.snap().community.needsRenewal}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                请在页面上方点击「重新扫码续期」完成续期。
              </Text>
            </If>
            <If when={props.snap().community.retryLabel}>
              {(label) => (
                <Button
                  label={label()}
                  variant="secondary"
                  onPress={() => props.actions.run(NativeAccount.retryCommunitySignIn())}
                />
              )}
            </If>
          </View>
        </Card>
        <View testID="community-sign-in-history" style={{ width: "100%", minWidth: 0 }}>
          <Disclosure
            testID="community-sign-in-disclosure"
            toggleTestID="community-sign-in-calendar-toggle"
            contentTestID="community-sign-in-calendar-content"
            title="本月签到日历与奖励"
            summary="近七个北京日期 · UTC+08:00"
            open={calendarOpen()}
            onToggle={() => calendarOpen.update((open) => !open)}
          >
            <View
              testID="community-sign-in-calendar"
              style={{
                width: "100%",
                minWidth: 0,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                overflow: "hidden",
              }}
            >
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                  paddingHorizontal: SPACE_3,
                  paddingVertical: SPACE_2,
                  backgroundColor: p().tableHeader,
                }}
              >
                <Text
                  style={{
                    width: 144,
                    minWidth: 0,
                    flexShrink: 1,
                    fontSize: META,
                    fontWeight: "600",
                    color: p().mutedInk,
                  }}
                >
                  北京日期
                </Text>
                <Text
                  style={{
                    width: 88,
                    minWidth: 0,
                    flexShrink: 1,
                    fontSize: META,
                    fontWeight: "600",
                    color: p().mutedInk,
                  }}
                >
                  签到状态
                </Text>
                <Text
                  style={{
                    flex: 1,
                    minWidth: 0,
                    fontSize: META,
                    fontWeight: "600",
                    color: p().mutedInk,
                  }}
                >
                  当日奖励
                </Text>
              </View>
              <Hairline />
              <Each of={props.snap().community.days} key={(day) => day.date}>
                {(day, index) => (
                  <View style={{ width: "100%", minWidth: 0 }}>
                    {index() > 0 ? <Hairline /> : null}
                    <View
                      testID={day().testId}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_2,
                        paddingHorizontal: SPACE_3,
                        paddingVertical: SPACE_2,
                      }}
                    >
                      <View
                        style={{
                          width: 144,
                          minWidth: 0,
                          flexShrink: 1,
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_1,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: BODY,
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {day().date}
                        </Text>
                        {day().today ? <PillBadge label="今日" tone="neutral" /> : null}
                      </View>
                      <View style={{ width: 88, minWidth: 0, flexShrink: 1 }}>
                        <Text
                          style={{
                            fontSize: BODY,
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {day().status}
                        </Text>
                      </View>
                      <View style={{ flex: 1, minWidth: 0 }}>
                        <Text
                          style={{
                            fontSize: BODY,
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {day().reward}
                        </Text>
                      </View>
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Disclosure>
        </View>
      </View>
    </If>
  );
}

function GameSignInSection(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  const historyOpen = signal(false);
  return (
    <If when={props.snap().game.visible}>
      <Card
        testID="game-sign-in-card"
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <View
          testID="game-sign-in-section"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "stretch" }}
        >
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
            <View
              style={{
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "baseline",
                gap: SPACE_2,
              }}
            >
              <CardHeading>游戏签到</CardHeading>
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                原神 · 天空岛（国服官服）
              </Text>
            </View>
            <PillBadge
              testID="game-sign-in-status"
              label={props.snap().game.statusLabel}
              tone={gameTone(props.snap().game.statusTone)}
            />
          </View>
          <NoticeBanner
            testID="game-sign-in-save-error"
            notice={props.snap().game.saveError}
          />
          <PropertyLine
            label="游戏角色"
            value={`UID ${props.snap().game.characterUid}`}
          />
          <PropertyLine
            label="本月累计"
            value={props.snap().game.monthValue}
            tabular
          />
          <PropertyLine
            label="今日奖励"
            value={props.snap().game.rewardValue}
            tabular={false}
          />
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
            <Text style={{ fontSize: CONTROL, color: p().ink }}>自动游戏签到</Text>
            <ToggleSwitch
              testID="game-sign-in-auto-switch"
              label="自动游戏签到"
              checked={props.snap().game.autoSwitchOn}
              disabled={!props.snap().game.autoSwitchEnabled}
              onChange={() => props.actions.run(NativeAccount.toggleGameSignInAuto())}
            />
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {props.snap().game.autoLabel}
            </Text>
          </View>
          <If when={props.snap().game.actionLabel}>
            {(label) => (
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
                <Button
                  testID="game-sign-in-action"
                  label={label()}
                  variant="secondary"
                  onPress={() =>
                    props.actions.run(NativeAccount.requestManualGameSignIn())
                  }
                />
              </View>
            )}
          </If>
          <If when={props.snap().game.hint}>
            {(hint) => (
              <Text style={{ fontSize: META, color: p().mutedInk }}>{hint()}</Text>
            )}
          </If>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            与社区签到独立执行；本机保留近 7 个北京日期记录，漏签日期无法事后领取。
          </Text>
          <Disclosure
            testID="game-sign-in-disclosure"
            toggleTestID="game-sign-in-history-toggle"
            contentTestID="game-sign-in-history-content"
            title="近 7 日签到记录"
            summary="北京时间 UTC+08:00"
            open={historyOpen()}
            onToggle={() => historyOpen.update((open) => !open)}
          >
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                北京日期（UTC+08:00） · 签到状态 · 当日奖励 · 本月累计
              </Text>
              <View
                testID="game-sign-in-history"
                style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
              >
                <Each of={props.snap().game.rows} key="index">
                  {(row) => (
                    <Text
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {row()}
                    </Text>
                  )}
                </Each>
              </View>
            </View>
          </Disclosure>
        </View>
      </Card>
    </If>
  );
}

/** TSX account management page mounted inside the workbench shell. */
export function AccountPage(props: { collapsed: boolean; onNavigate: (page: PageKey) => void }) {
  const snapshot = signal<AccountSnapshot | null>(null);
  const apply = (next: AccountSnapshot) => snapshot.set(next);
  const run = (action: Promise<AccountSnapshot>) => {
    action.then(apply).catch(() => {});
  };
  const actions: AccountActions = {
    run,
    apply,
    deleteHistory: (uid) => {
      run(NativeAccount.deleteHistory(uid));
    },
  };
  effect(() => {
    let active = true;
    let token: number | null = null;
    let delivered = false;
    NativeAccount.subscribe((next) => {
      delivered = true;
      if (active) snapshot.set(next);
    })
      .then((subscription) => {
        if (!active) {
          NativeAccount.unsubscribe(subscription.token);
          return;
        }
        token = subscription.token;
        if (!delivered) snapshot.set(subscription.snapshot);
      })
      .catch(() => {});
    return () => {
      active = false;
      if (token !== null) {
        const current = token;
        token = null;
        NativeAccount.unsubscribe(current);
      }
    };
  });
  return (
    <View
      style={{
        flex: 1,
        minHeight: 0,
        minWidth: 0,
        backgroundColor: p().paper,
      }}
    >
      <If when={snapshot()}>
        {(snap) => {
          const narrow = () =>
            windowSize().width -
              (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
              1 <
            NARROW_CONTENT_WIDTH;
          return (
            <Scroll
              testID="launcher-account-scroll"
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
                    <Text
                      style={{
                        fontSize: PAGE_TITLE,
                        color: p().ink,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      账号管理
                    </Text>
                  </View>
                  <HeaderActions snap={snap} actions={actions} />
                </View>
                <OverviewSection snap={snap} actions={actions} onNavigate={props.onNavigate} />
                <FeedbackSection snap={snap} actions={actions} />
                <SpacesPanel snap={snap} actions={actions} />
                <CommunitySection snap={snap} actions={actions} />
                <GameSignInSection snap={snap} actions={actions} />
                <If when={snap().overview.dataOverview}>
                  {(data) => (
                    <DataOverview
                      sourceText={data().sourceText}
                      sourceTooltip={data().sourceTooltip}
                      metrics={data().metrics}
                      onNavigate={props.onNavigate}
                    />
                  )}
                </If>
              </View>
            </Scroll>
          );
        }}
      </If>
    </View>
  );
}
