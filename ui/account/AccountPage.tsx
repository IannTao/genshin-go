//! TSX account management page: scheme B 1440px single-column profile flow,
//! MiYouShe QR authorization, UID data spaces, primogem overview and mirrored
//! community/game sign-in cards over the native account bridge.

import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Clipboard, Image, Scroll, Text, View, effect, signal, windowSize } from "nsh";
import {
  NativeAccount,
  type AccountSnapshot,
  type DataMetricSnapshot,
  type HeroSnapshot,
  type UidSpaceSnapshot,
} from "genshin-go/native";
import type { PageKey } from "../shell/navigation";
import {
  AlertBanner,
  Avatar,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  ContentDialog,
  DataTable,
  DisclosureSection,
  Hairline,
  ICON_SMALL,
  Icon,
  IconButton,
  InlineField,
  LoadingNote,
  NoticeBanner,
  PageHeader,
  PillBadge,
  Popover,
  PropertyRow,
  SelectableButton,
  SignInStatusCell,
  StepIndicator,
  StatusChip,
  SubtleCell,
  TextInput,
  ToggleSwitch,
  pushToast,
  type DataTableColumn,
  type SignInStatusCellState,
  type StatusChipStatus,
} from "../design/components";
import {
  ICON_CALENDAR,
  ICON_CHECK,
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_RIGHT,
  ICON_CHEVRON_UP,
  ICON_COMPASS,
  ICON_COPY,
  ICON_EYE,
  ICON_EYE_OFF,
  ICON_HEART,
  ICON_LAYERS,
  ICON_STAR,
  ICON_TROPHY,
} from "../design/icons";
import {
  CONTENT_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_SIX_COLUMN_WIDTH,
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
import { BODY, CARD_HEADING, CONTROL, DETAIL_TITLE, META } from "../design/typography";
import { pushNotification } from "../shell/notifications";

interface AccountActions {
  run: (action: Promise<AccountSnapshot>) => void;
  apply: (next: AccountSnapshot) => void;
  deleteHistory: (uid: string) => void;
  deleteUidSpace: (uid: string) => void;
}

type SnapshotAccessor = () => AccountSnapshot;

interface SignInDayRow {
  date: string;
  status: string;
  reward: string;
  month: string;
  state: string;
  today: boolean;
  testId: string;
}

const SCAN_STEPS = [
  { label: "扫码" },
  { label: "手机确认" },
  { label: "验证 UID" },
] as const;

function qrUri(svg: string): string {
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

function copyClipboardUid(fullUid: string): Promise<"written" | "failed" | "requested"> {
  if (fullUid === "" || fullUid === "—") {
    return Promise.resolve("failed");
  }
  return Clipboard.writeText(fullUid);
}

function validateLocalUid(value: string): boolean {
  return /^[1-9]\d{8,9}$/.test(value);
}

function chipStatus(value: string): StatusChipStatus {
  switch (value) {
    case "accent":
    case "positive":
      return "done";
    case "warning":
      return "warning";
    case "danger":
    case "negative":
      return "danger";
    default:
      return "pending";
  }
}

function dayState(value: string): SignInStatusCellState {
  switch (value) {
    case "complete":
    case "pending":
    case "failed":
      return value;
    default:
      return "unchecked";
  }
}

function dayChipStatus(value: string): StatusChipStatus {
  switch (value) {
    case "complete":
      return "done";
    case "failed":
      return "danger";
    default:
      return "pending";
  }
}

function notificationToneFromNotice(tone: string): Tone {
  switch (tone) {
    case "accent":
    case "positive":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
    case "negative":
      return "danger";
    default:
      return "neutral";
  }
}

function notifyReceipt(input: {
  tone: Tone;
  title: string;
  message: string;
  source: string;
  testID: string;
}) {
  pushNotification({
    tone: input.tone,
    title: input.title,
    message: input.message,
    source: input.source,
    testID: input.testID,
  });
}

function scanStep(kind: string): number {
  switch (kind) {
    case "scanned":
      return 1;
    case "verifying":
      return 2;
    default:
      return 0;
  }
}

function scanTitle(snap: AccountSnapshot): string {
  const target = snap.scan.targetAccountId;
  return target ? `续期米游社授权：${target}` : "扫码绑定米哈游账号";
}

function StatsRow(props: {
  hero: HeroSnapshot;
  narrow: () => boolean;
  wide: () => boolean;
}) {
  const columns = () =>
    props.narrow() ? 2 : props.wide() ? 6 : 3;
  return (
    <View
      testID="account-stats-row"
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: `repeat(${columns()}, minmax(0, 1fr))`,
        alignItems: "stretch",
        gap: SPACE_2,
      }}
    >
      <StatCell
        icon={ICON_COMPASS}
        label="冒险等阶"
        value={props.hero.adventureRank}
        testID="account-stat-adventure-rank"
      />
      <StatCell
        icon={ICON_CALENDAR}
        label="活跃天数"
        value={props.hero.activeDays}
        testID="account-stat-active-days"
      />
      <StatCell
        icon={ICON_TROPHY}
        label="成就总数"
        value={props.hero.achievements}
        testID="account-stat-achievements"
      />
      <StatCell
        icon={ICON_HEART}
        label="好感满级角色"
        value={props.hero.friendship}
        testID="account-stat-friendship"
      />
      <StatCell
        icon={ICON_LAYERS}
        label="深境螺旋"
        value={props.hero.abyss}
        testID="account-stat-abyss"
      />
      <StatCell
        icon={ICON_STAR}
        label="幻想真境剧诗"
        value={props.hero.theater}
        testID="account-stat-theater"
      />
    </View>
  );
}

function StatCell(props: { icon: string; label: string; value: string; testID: string }) {
  return (
    <SubtleCell
      testID={`${props.testID}-cell`}
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "stretch",
        padding: SPACE_3,
        gap: SPACE_2,
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <Icon markup={props.icon} color={p().mutedInk} size={ICON_SMALL} />
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {props.label}
        </Text>
      </View>
      <View testID={props.testID} style={{ minWidth: 0 }}>
        <Text
          style={{
            fontSize: CARD_HEADING,
            fontWeight: "600",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.value}
        </Text>
      </View>
    </SubtleCell>
  );
}

function HeroIdentity(props: {
  hero: HeroSnapshot;
  masked: () => boolean;
  copied: () => boolean;
  onToggleMasked: () => void;
  onCopyUid: () => void;
}) {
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
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View testID="account-active-uid" style={{ minWidth: 0, flexShrink: 1 }}>
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`UID ${props.masked() ? props.hero.uidMasked : props.hero.uidFull}`}
            </Text>
          </View>
          <IconButton
            testID="account-uid-mask-toggle"
            icon={props.masked() ? ICON_EYE_OFF : ICON_EYE}
            label={props.masked() ? "显示完整 UID" : "隐藏完整 UID"}
            tooltip={props.masked() ? "显示完整 UID" : "隐藏完整 UID"}
            size={28}
            onPress={props.onToggleMasked}
          />
          <IconButton
            testID="account-uid-copy"
            icon={props.copied() ? ICON_CHECK : ICON_COPY}
            label={props.copied() ? "已复制 UID" : "复制 UID"}
            tooltip={props.copied() ? "已复制 UID" : "复制 UID"}
            variant="outline"
            size={28}
            disabled={props.hero.uidFull === "" || props.hero.uidFull === "—"}
            onPress={props.onCopyUid}
          />
        </View>
      </View>
    </View>
  );
}

function AuthorizationCard(props: {
  snap: SnapshotAccessor;
  actions: AccountActions;
  split: () => boolean;
}) {
  const removalOpen = signal(false);
  const accountId = () => props.snap().authorization.accountId;
  const needsRenewal = () => props.snap().authorization.needsRenewal;
  const managing = () => props.snap().authorization.managing;
  return (
    <View
      testID="account-authorization-card"
      style={{
        width: props.split() ? 376 : "100%",
        minWidth: 0,
        flexShrink: 0,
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
          gap: SPACE_2,
        }}
      >
        <CardHeading>米游社授权</CardHeading>
        <View style={{ flex: 1, minWidth: 0 }} />
        <If when={accountId()}>
          <StatusChip
            testID="account-authorization-status"
            textTestID="account-authorization-status-text"
            label={props.snap().authorization.statusLabel}
            status={needsRenewal() ? "warning" : "done"}
          />
        </If>
      </View>
      <If
        when={accountId()}
        else={
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3, alignItems: "flex-start" }}>
            <Text style={{ fontSize: BODY, color: p().bodyInk }}>尚未保存米哈游账号</Text>
            <If when={props.snap().scan.kind === "idle"}>
              <Button
                testID="account-auth-scan"
                label="扫码绑定"
                variant="primary"
                onPress={() => props.actions.run(NativeAccount.startScan())}
              />
            </If>
          </View>
        }
      >
        {(id) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "stretch" }}>
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "500",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`米哈游账号：${id()}`}
            </Text>
            <If
              when={needsRenewal()}
              else={
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_2, alignItems: "flex-start" }}>
                  <Button
                    testID="account-manage-toggle"
                    label="更多管理"
                    variant="secondary"
                    expanded={managing()}
                    trailingIcon={managing() ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN}
                    disabled={!props.snap().authorization.canManage}
                    onPress={() => props.actions.run(NativeAccount.toggleManagement())}
                  />
                  <If when={managing()}>
                    <View
                      testID="account-authorization-manage-row"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        gap: SPACE_2,
                        alignItems: "stretch",
                      }}
                    >
                      <Hairline />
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
                          testID="account-check-authorization"
                          label="检查授权"
                          variant="outline"
                          loading={props.snap().authorization.checking}
                          disabled={props.snap().authorization.checking}
                          onPress={() =>
                            props.actions.run(NativeAccount.checkAuthorization(id()))
                          }
                        />
                        <If when={props.snap().authorization.canRescan}>
                          <Button
                            testID="account-rescan"
                            label={`重新扫码：${id()}`}
                            variant="secondary"
                            onPress={() => props.actions.run(NativeAccount.startScan())}
                          />
                        </If>
                        <Button
                          testID="account-remove-account"
                          label="移除米哈游账号"
                          variant="dangerQuiet"
                          onPress={() => removalOpen.set(true)}
                        />
                      </View>
                    </View>
                  </If>
                </View>
              }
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
                  testID="account-check-authorization"
                  label="检查授权"
                  variant="outline"
                  loading={props.snap().authorization.checking}
                  disabled={props.snap().authorization.checking}
                  onPress={() => props.actions.run(NativeAccount.checkAuthorization(id()))}
                />
                <Button
                  testID="account-remove-account"
                  label="移除米哈游账号"
                  variant="dangerQuiet"
                  onPress={() => removalOpen.set(true)}
                />
              </View>
            </If>
            <ConfirmDialog
              testID="account-removal-dialog"
              cancelTestID="account-removal-cancel"
              confirmTestID="account-removal-confirm"
              open={removalOpen()}
              title={`移除米哈游账号 ${id()}？`}
              description={`移除后，米哈游账号 ${id()} 的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地已拥有角色记录会保留。`}
              confirmLabel="移除米哈游账号"
              destructive
              onCancel={() => removalOpen.set(false)}
              onConfirm={() => {
                removalOpen.set(false);
                props.actions.run(NativeAccount.removeAccount());
              }}
            />
          </View>
        )}
      </If>
    </View>
  );
}

function ProfileTopCard(props: {
  snap: SnapshotAccessor;
  actions: AccountActions;
  narrow: () => boolean;
  wide: () => boolean;
  split: () => boolean;
}) {
  const uidMasked = signal(false);
  const copied = signal(false);
  let resetTimer: ReturnType<typeof setTimeout> | null = null;
  const copyUid = (hero: HeroSnapshot) => {
    copyClipboardUid(hero.uidFull)
      .then((result) => {
        if (result === "failed") {
          pushToast({
            tone: "danger",
            title: "复制 UID 失败",
            message: "无法写入剪贴板",
            testID: "account-uid-copy-toast",
          });
          return;
        }
        copied.set(true);
        if (resetTimer != null) clearTimeout(resetTimer);
        resetTimer = setTimeout(() => {
          copied.set(false);
          resetTimer = null;
        }, 1500);
        pushToast({
          tone: "accent",
          title: "已复制 UID",
          message: "剪贴板已更新",
          timeoutMs: 1500,
          testID: "account-uid-copy-toast",
        });
      })
      .catch(() => {
        pushToast({
          tone: "danger",
          title: "复制 UID 失败",
          message: "无法写入剪贴板",
          testID: "account-uid-copy-toast",
        });
      });
  };
  effect(() => () => {
    if (resetTimer != null) {
      clearTimeout(resetTimer);
      resetTimer = null;
    }
  });
  return (
    <If when={props.snap().overview.hero}>
      {(hero) => (
        <Card
          testID="account-hero-card"
          style={{
            width: "100%",
            minWidth: 0,
            padding: SPACE_4,
            gap: 0,
            alignItems: "stretch",
          }}
        >
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: props.split() ? "row" : "column",
              alignItems: "stretch",
              gap: SPACE_4,
            }}
          >
            <View
              testID="account-hero-left"
              style={{
                flex: props.split() ? 1 : undefined,
                width: props.split() ? undefined : "100%",
                minWidth: 0,
                gap: SPACE_3,
                alignItems: "stretch",
              }}
            >
              <HeroIdentity
                hero={hero()}
                masked={uidMasked}
                copied={copied}
                onToggleMasked={() => uidMasked.update((value) => !value)}
                onCopyUid={() => copyUid(hero())}
              />
              <If when={hero().showStats}>
                <Hairline />
                <StatsRow hero={hero()} narrow={props.narrow} wide={props.wide} />
              </If>
            </View>
            <If when={props.split()}>
              <Hairline vertical style={{ alignSelf: "stretch", height: "auto" }} />
            </If>
            <If when={!props.split()}>
              <Hairline />
            </If>
            <AuthorizationCard
              snap={props.snap}
              actions={props.actions}
              split={props.split}
            />
          </View>
        </Card>
      )}
    </If>
  );
}

function DataMetricCard(props: {
  metric: DataMetricSnapshot;
  onNavigate: (page: PageKey) => void;
}) {
  const actionable = () =>
    Boolean(props.metric.actionTarget && props.metric.actionLabel);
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
        <View testID={props.metric.valueTestId} style={{ minWidth: 0 }}>
          <Text
            style={{
              fontSize: CARD_HEADING,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.metric.value}
          </Text>
        </View>
        <If when={props.metric.delta !== ""}>
          <View testID={props.metric.deltaTestId} style={{ minWidth: 0 }}>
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
        </If>
      </View>
    </View>
  );
  const cellStyle: StyleProp<ViewStyle> = {
    width: "100%",
    minWidth: 0,
    alignItems: "stretch",
    padding: SPACE_3,
    gap: SPACE_2,
  };
  if (actionable()) {
    const target = props.metric.actionTarget as PageKey;
    return (
      <SubtleCell
        testID={props.metric.cardTestId}
        accessibilityLabel={props.metric.actionLabel ?? props.metric.title}
        onPress={() => props.onNavigate(target)}
        style={cellStyle}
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
          <View style={{ flex: 1, minWidth: 0 }}>{body}</View>
          <Icon markup={ICON_CHEVRON_RIGHT} color={p().mutedInk} size={ICON_SMALL} />
        </View>
      </SubtleCell>
    );
  }
  return (
    <SubtleCell testID={props.metric.cardTestId} style={cellStyle}>
      {body}
    </SubtleCell>
  );
}

function DataOverview(props: {
  data: {
    snapshotLabel: string;
    metrics: DataMetricSnapshot[];
  };
  columns: () => number;
  onNavigate: (page: PageKey) => void;
}) {
  return (
    <Card
      testID="account-data-overview"
      style={{
        width: "100%",
        minWidth: 0,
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
          gap: SPACE_2,
        }}
      >
        <CardHeading>数据概览</CardHeading>
        <View style={{ flex: 1, minWidth: 0 }} />
        <Text
          testID="account-source-summary"
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.data.snapshotLabel}
        </Text>
      </View>
      <View
        testID="account-data-overview-grid"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: `repeat(${props.columns()}, minmax(0, 1fr))`,
          gap: SPACE_2,
        }}
      >
        <Each of={props.data.metrics} key={(metric) => metric.cardTestId}>
          {(metric) => (
            <DataMetricCard metric={metric()} onNavigate={props.onNavigate} />
          )}
        </Each>
      </View>
    </Card>
  );
}

function UidCreateForm(props: {
  draft: () => string;
  onDraft: (value: string) => void;
  submitVariant: "primary" | "secondary";
  onSubmit: () => void;
}) {
  const valid = () => validateLocalUid(props.draft());
  const invalid = () => props.draft().length > 0 && !valid();
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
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
        <InlineField
          label="新建本地 UID"
          testID="game-uid-field"
          labelTestID="game-uid-label"
          style={{ flex: 1, minWidth: 240 }}
        >
          <TextInput
            testID="game-uid"
            accessibilityLabel="新建本地 UID"
            placeholder="9–10 位数字 UID"
            value={props.draft()}
            onChange={({ value }) => props.onDraft(value)}
            onClear={() => props.onDraft("")}
            clearTestID="game-uid-clear"
            invalid={invalid()}
            style={{ flex: 1, minWidth: 0 }}
          />
        </InlineField>
        <Button
          testID="account-create-uid"
          label="新建"
          variant={props.submitVariant}
          disabled={!valid()}
          onPress={props.onSubmit}
          style={{ flexShrink: 0 }}
        />
      </View>
      <If when={invalid()}>
        <Text
          testID="game-uid-error"
          style={{ fontSize: META, color: p().dangerInk }}
        >
          请输入 9 或 10 位有效游戏 UID
        </Text>
      </If>
    </View>
  );
}

function UidSpacesPopover(props: {
  snap: SnapshotAccessor;
  actions: AccountActions;
  anchor: () => ViewRef | null;
  draft: () => string;
  onDraft: (value: string) => void;
  onSubmit: () => void;
  onClearHistory: (uid: string) => void;
  onRemoveSpace: (uid: string) => void;
}) {
  return (
    <Popover
      open={props.snap().spaces.open && props.snap().header.showUidSwitcher}
      onOpenChange={(open) => {
        if (!open) props.actions.run(NativeAccount.closeUidPanel());
      }}
      anchor={props.anchor()}
      label="管理 UID 空间"
      testID="account-spaces-panel"
      placement="bottom"
      align="end"
      offset={4}
      width={452}
      padding={SPACE_3}
      style={{ gap: SPACE_3 }}
    >
      <Scroll
        testID="account-uid-space-rows"
        style={{ width: "100%", minWidth: 0, maxHeight: 280 }}
        contentStyle={{ gap: SPACE_2 }}
      >
        <Each of={props.snap().spaces.uids} key={(space) => space.uid}>
          {(space) => (
            <UidSpaceRow
              space={space()}
              onSelect={() => props.actions.run(NativeAccount.selectUid(space().uid))}
              onClearHistory={() => props.onClearHistory(space().uid)}
              onRemove={() => props.onRemoveSpace(space().uid)}
            />
          )}
        </Each>
      </Scroll>
      <Hairline />
      <UidCreateForm
        draft={props.draft}
        onDraft={props.onDraft}
        submitVariant="primary"
        onSubmit={props.onSubmit}
      />
    </Popover>
  );
}

function UidSpaceRow(props: {
  space: UidSpaceSnapshot;
  onSelect: () => void;
  onClearHistory: () => void;
  onRemove: () => void;
}) {
  return (
    <View
      testID={`account-uid-row-${props.space.uid}`}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
      }}
    >
      <SelectableButton
        testID={props.space.testId}
        label={`UID ${props.space.uid}`}
        meta={props.space.summary}
        selected={props.space.active}
        fullWidth
        align="start"
        accessibilityLabel={props.space.label}
        style={{ flex: 1, minWidth: 0 }}
        onPress={props.onSelect}
      />
      <Button
        testID={props.space.clearHistoryTestId}
        label="清历史"
        variant="dangerQuiet"
        accessibilityLabel={`清除 UID ${props.space.uid} 的历史记录`}
        onPress={props.onClearHistory}
        style={{ paddingHorizontal: SPACE_2, paddingVertical: SPACE_1 }}
      />
      <Button
        testID={props.space.removeTestId}
        label="移除"
        variant="dangerQuiet"
        accessibilityLabel={`移除 UID ${props.space.uid} 的数据空间`}
        onPress={props.onRemove}
        style={{ paddingHorizontal: SPACE_2, paddingVertical: SPACE_1 }}
      />
    </View>
  );
}

function EmptyBindCard(props: {
  snapshot: SnapshotAccessor;
  actions: AccountActions;
  draft: () => string;
  onDraft: (value: string) => void;
  onSubmit: () => void;
  createOpen: () => boolean;
  onToggleCreate: () => void;
}) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "center",
        paddingTop: SPACE_3,
      }}
    >
      <Card
        testID="account-overview-empty"
        style={{
          width: 760,
          maxWidth: "100%",
          minWidth: 0,
          padding: SPACE_6,
          gap: SPACE_4,
          alignItems: "center",
        }}
      >
        <Text
          role="header"
          accessibilityLevel={2}
          style={{
            fontSize: DETAIL_TITLE,
            fontWeight: "600",
            color: p().ink,
            textAlign: "center",
          }}
        >
          尚未保存米哈游账号
        </Text>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "center",
            gap: SPACE_3,
          }}
        >
          <If when={props.snapshot().scan.kind === "idle"}>
            <Button
              testID="account-empty-scan"
              label="扫码绑定"
              variant="primary"
              onPress={() => props.actions.run(NativeAccount.startScan())}
            />
          </If>
          <Button
            testID="account-empty-create"
            label="仅创建本地 UID 空间"
            variant="secondary"
            expanded={props.createOpen()}
            onPress={props.onToggleCreate}
          />
        </View>
        <If when={props.createOpen()}>
          <View style={{ width: "100%", maxWidth: 420, minWidth: 0, paddingTop: SPACE_2 }}>
            <UidCreateForm
              draft={props.draft}
              onDraft={props.onDraft}
              submitVariant="secondary"
              onSubmit={props.onSubmit}
            />
          </View>
        </If>
      </Card>
    </View>
  );
}

function tableRowKey(row: SignInDayRow): string {
  return `${row.date}:${row.status}:${row.reward}:${row.month}:${row.state}:${row.today}`;
}

const SIGN_IN_COLUMNS: readonly DataTableColumn<SignInDayRow>[] = [  {
    key: "date",
    label: "日期",
    flex: 1.25,
    minWidth: 144,
    render: (row) => (
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_1,
          minWidth: 0,
        }}
      >
        <Text
          style={{
            fontSize: BODY,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {row.date}
        </Text>
        <If when={row.today}>
          <PillBadge label="今日" tone="neutral" />
        </If>
      </View>
    ),
  },
  {
    key: "status",
    label: "签到状态",
    flex: 1,
    minWidth: 112,
    render: (row) => (
      <StatusChip
        label={row.status}
        status={dayChipStatus(row.state)}
        testID={`${row.testId}-status`}
      />
    ),
  },
  {
    key: "reward",
    label: "当日奖励",
    flex: 1.35,
    minWidth: 120,
    value: (row) => row.reward,
  },
  {
    key: "month",
    label: "累计",
    flex: 1,
    minWidth: 108,
    value: (row) => row.month,
  },
];

function SignInCardView(props: {
  testID: string;
  sectionTestID?: string;
  titleTestID: string;
  statusTestID: string;
  title: string;
  meta: string;
  statusLabel: string;
  statusTone: string;
  rewardLabel: string;
  rewardValueTestID: string;
  totalLabel: string;
  totalValueTestID: string;
  autoLabel: string;
  autoSwitchOn: boolean;
  autoSwitchEnabled: boolean;
  autoSwitchTestID: string;
  autoSwitchLabel: string;
  onToggleAuto: () => void;
  manualLabel?: string | null;
  manualTestID: string;
  onManual: () => void;
  days: readonly SignInDayRow[];
  cellTestIDPrefix: string;
  disclosureTestID: string;
  disclosureToggleTestID: string;
  disclosureContentTestID: string;
  calendarTestID?: string | null;
  historyTestID?: string | null;
  tableTestID: string;
  rowTestID: (row: SignInDayRow) => string;
  defaultSelectedDate: () => string | null;
}) {
  const selectedDay = signal("");
  const tableOpen = signal(false);
  const selectedKey = () => {
    const date = selectedDay() !== "" ? selectedDay() : props.defaultSelectedDate();
    const row = props.days.find((item) => item.date === date);
    return row ? tableRowKey(row) : null;
  };
  const isSelected = (row: SignInDayRow) =>
    selectedDay() === row.date || (selectedDay() === "" && row.today);
  const selectDay = (date: string) => {
    selectedDay.set(date);
    tableOpen.set(true);
  };
  return (
    <Card
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <View
        testID={props.sectionTestID}
        style={{ width: "100%", minWidth: 0, gap: SPACE_3, alignItems: "stretch" }}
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
          <CardHeading testID={props.titleTestID}>{props.title}</CardHeading>
          <Text style={{ fontSize: META, color: p().mutedInk }}>{props.meta}</Text>
          <View style={{ flex: 1, minWidth: 0 }} />
          <StatusChip
            testID={props.statusTestID}
            label={props.statusLabel}
            status={chipStatus(props.statusTone)}
          />
        </View>
        <PropertyRow
          testID={`${props.testID}-reward-row`}
          label="今日奖励"
          value={props.rewardLabel}
          valueTestID={props.rewardValueTestID}
        />
        <PropertyRow
          testID={`${props.testID}-total-row`}
          label="签到累计"
          value={props.totalLabel}
          valueTestID={props.totalValueTestID}
        />
        <View
          testID={`${props.testID}-auto-row`}
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Text style={{ fontSize: CONTROL, color: p().ink }}>{props.autoSwitchLabel}</Text>
          <ToggleSwitch
            testID={props.autoSwitchTestID}
            label={props.autoSwitchLabel}
            checked={props.autoSwitchOn}
            disabled={!props.autoSwitchEnabled}
            onChange={props.onToggleAuto}
          />
          <Text style={{ fontSize: META, color: p().mutedInk }}>{props.autoLabel}</Text>
          <View style={{ flex: 1, minWidth: 0 }} />
          <If when={props.manualLabel}>
            {(label) => (
              <Button
                testID={props.manualTestID}
                label={label()}
                variant="secondary"
                onPress={props.onManual}
                style={{
                  minHeight: 32,
                  paddingHorizontal: SPACE_3,
                  paddingVertical: SPACE_1,
                }}
              />
            )}
          </If>
        </View>
        <Hairline />
        <View
          testID={`${props.cellTestIDPrefix}-days`}
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: "repeat(7, minmax(0, 1fr))",
            gap: SPACE_2,
          }}
        >
          <Each of={props.days} key={(row) => `${row.date}:${row.state}:${row.status}:${row.today}`}>
            {(row) => (
              <SignInStatusCell
                testID={`${props.cellTestIDPrefix}-cell-${row().date}`}
                date={row().date}
                status={row().status}
                state={dayState(row().state)}
                today={row().today}
                selected={isSelected(row())}
                onPress={() => selectDay(row().date)}
              />
            )}
          </Each>
        </View>
        <DisclosureSection
          testID={props.disclosureTestID}
          toggleTestID={props.disclosureToggleTestID}
          contentTestID={props.disclosureContentTestID}
          title="近 7 日明细"
          summary="7 日"
          open={tableOpen()}
          onToggle={() => tableOpen.update((value) => !value)}
        >
          <View
            testID={props.calendarTestID ?? props.historyTestID ?? undefined}
            style={{ width: "100%", minWidth: 0 }}
          >
            <DataTable
              testID={props.tableTestID}
              label={`${props.title}近 7 日明细`}
              columns={SIGN_IN_COLUMNS}
              rows={props.days}
              rowKey={tableRowKey}
              rowTestID={props.rowTestID}
              selectedKey={selectedKey()}
              onRowPress={(row) => selectedDay.set(row.date)}
            />
          </View>
        </DisclosureSection>
      </View>
    </Card>
  );
}

function CommunitySection(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  return (
    <If when={props.snap().community.visible}>
      <SignInCardView
        testID="community-sign-in-today"
        titleTestID="community-sign-in-title"
        statusTestID="community-sign-in-status"
        title="社区签到"
        meta="米游社社区 · 米游币奖励"
        statusLabel={props.snap().community.statusLabel}
        statusTone={props.snap().community.statusTone}
        rewardLabel={props.snap().community.rewardLabel}
        rewardValueTestID="community-sign-in-reward-value"
        totalLabel={props.snap().community.totalLabel}
        totalValueTestID="community-sign-in-total-value"
        autoLabel={props.snap().community.autoLabel}
        autoSwitchOn={props.snap().community.autoSwitchOn}
        autoSwitchEnabled={props.snap().community.autoSwitchEnabled}
        autoSwitchTestID="community-sign-in-auto-switch"
        autoSwitchLabel="自动社区签到"
        onToggleAuto={() =>
          props.actions.run(NativeAccount.toggleCommunitySignInAuto())
        }
        manualLabel={props.snap().community.actionLabel}
        manualTestID="community-sign-in-action"
        onManual={() =>
          props.actions.run(NativeAccount.requestManualCommunitySignIn())
        }
        days={props.snap().community.days}
        cellTestIDPrefix="community-sign-in"
        disclosureTestID="community-sign-in-disclosure"
        disclosureToggleTestID="community-sign-in-calendar-toggle"
        disclosureContentTestID="community-sign-in-calendar-content"
        calendarTestID="community-sign-in-calendar"
        tableTestID="community-sign-in-table"
        rowTestID={(row) => row.testId}
        defaultSelectedDate={() =>
          props.snap().community.days.find((day) => day.today)?.date ?? null
        }
      />
    </If>
  );
}

function GameSignInSection(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  return (
    <If when={props.snap().game.visible}>
      <SignInCardView
        testID="game-sign-in-card"
        sectionTestID="game-sign-in-section"
        titleTestID="game-sign-in-title"
        statusTestID="game-sign-in-status"
        title="游戏签到"
        meta="原神 · 天空岛（国服官服）"
        statusLabel={props.snap().game.statusLabel}
        statusTone={props.snap().game.statusTone}
        rewardLabel={props.snap().game.rewardValue}
        rewardValueTestID="game-sign-in-reward-value"
        totalLabel={props.snap().game.monthValue}
        totalValueTestID="game-sign-in-total-value"
        autoLabel={props.snap().game.autoLabel}
        autoSwitchOn={props.snap().game.autoSwitchOn}
        autoSwitchEnabled={props.snap().game.autoSwitchEnabled}
        autoSwitchTestID="game-sign-in-auto-switch"
        autoSwitchLabel="自动游戏签到"
        onToggleAuto={() => props.actions.run(NativeAccount.toggleGameSignInAuto())}
        manualLabel={props.snap().game.actionLabel}
        manualTestID="game-sign-in-action"
        onManual={() =>
          props.actions.run(NativeAccount.requestManualGameSignIn())
        }
        days={props.snap().game.days}
        cellTestIDPrefix="game-sign-in"
        disclosureTestID="game-sign-in-disclosure"
        disclosureToggleTestID="game-sign-in-history-toggle"
        disclosureContentTestID="game-sign-in-history-content"
        historyTestID="game-sign-in-history"
        tableTestID="game-sign-in-table"
        rowTestID={(row) => row.testId}
        defaultSelectedDate={() =>
          props.snap().game.days.find((day) => day.today)?.date ?? null
        }
      />
    </If>
  );
}

function ScanDialog(props: { snap: SnapshotAccessor; actions: AccountActions }) {
  const kind = () => props.snap().scan.kind;
  const retrying = () => kind() === "retry";
  return (
    <ContentDialog
      open={kind() !== "idle"}
      title={scanTitle(props.snap())}
      testID="account-scan-dialog"
      closeTestID="account-scan-close"
      closeLabel="关闭"
      width={440}
      onClose={() => props.actions.run(NativeAccount.cancelScan())}
    >
      <StepIndicator
        testID="account-scan-steps"
        steps={SCAN_STEPS}
        current={scanStep(kind())}
        variant="stops"
        label="扫码授权步骤"
      />
      <If when={!retrying()}>
        <NoticeBanner notice={props.snap().message} testID="account-scan-message" />
      </If>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          alignItems: "center",
          gap: SPACE_3,
        }}
      >
        <View
          testID="account-scan-qr-frame"
          style={{
            width: 280,
            height: 280,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: p().border,
            overflow: "hidden",
            position: "relative",
            alignItems: "center",
            justifyContent: "center",
            backgroundColor: p().card,
          }}
        >
          <If
            when={props.snap().scan.qrSvg}
            else={
              <LoadingNote
                testID="account-scan-loading"
                label={
                  kind() === "verifying"
                    ? "正在验证 UID…"
                    : retrying()
                      ? ""
                      : "正在获取二维码…"
                }
              />
            }
          >
            {(svg) => (
              <Image
                testID="authorization-qr"
                accessibilityLabel="米游社授权二维码"
                src={qrUri(svg())}
                style={{
                  width: 280,
                  height: 280,
                  borderRadius: RADIUS_CONTROL,
                }}
              />
            )}
          </If>
          <If when={retrying()}>
            <View
              testID="account-scan-expired-overlay"
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                width: 280,
                height: 280,
                padding: SPACE_4,
                gap: SPACE_3,
                alignItems: "center",
                justifyContent: "center",
                backgroundColor: p().card,
              }}
            >
              <If
                when={props.snap().scan.qrError}
                else={
                  <Text
                    style={{
                      fontSize: BODY,
                      color: p().bodyInk,
                      textAlign: "center",
                    }}
                  >
                    {props.snap().message?.message ?? ""}
                  </Text>
                }
              >
                {(error) => <AlertBanner tone="danger" message={error()} />}
              </If>
              <Button
                testID="account-scan-refresh"
                label="刷新二维码"
                variant="secondary"
                onPress={() => props.actions.run(NativeAccount.startScan())}
              />
            </View>
          </If>
        </View>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          justifyContent: "flex-end",
          gap: SPACE_2,
        }}
      >
        <Button
          testID="account-scan-cancel"
          label="取消扫码"
          variant="outline"
          onPress={() => props.actions.run(NativeAccount.cancelScan())}
        />
      </View>
    </ContentDialog>
  );
}

/** TSX account management page mounted inside the workbench shell. */
export function AccountPage(props: { collapsed: boolean; onNavigate: (page: PageKey) => void }) {
  const snapshot = signal<AccountSnapshot | null>(null);
  const uidAnchor = signal<ViewRef | null>(null);
  const emptyCreateOpen = signal(false);
  const uidDraft = signal("");
  const pendingClear = signal<string | null>(null);
  const pendingRemove = signal<string | null>(null);
  let last = {
    initialized: false,
    message: null as string | null,
    messageTone: "",
    refresh: null as string | null,
    refreshTone: "",
    spaces: null as string | null,
    spacesTone: "",
    communityNotice: null as string | null,
    communityNoticeTone: "",
    gameSaveError: null as string | null,
    gameSaveErrorTone: "",
    communityLabel: "",
    gameLabel: "",
    communityTone: "",
    gameTone: "",
    scanKind: "idle",
  };
  const apply = (next: AccountSnapshot) => {
    snapshot.set(next);
    const previous = last;
    const current = {
      initialized: true,
      message: next.message?.message ?? null,
      messageTone: next.message?.tone ?? "",
      refresh: next.overview.refreshNotice?.message ?? null,
      refreshTone: next.overview.refreshNotice?.tone ?? "",
      spaces: next.spaces.message?.message ?? null,
      spacesTone: next.spaces.message?.tone ?? "",
      communityNotice: next.community.notice?.message ?? null,
      communityNoticeTone: next.community.notice?.tone ?? "",
      gameSaveError: next.game.saveError?.message ?? null,
      gameSaveErrorTone: next.game.saveError?.tone ?? "",
      communityLabel: next.community.visible ? next.community.statusLabel : "",
      gameLabel: next.game.visible ? next.game.statusLabel : "",
      communityTone: next.community.statusTone,
      gameTone: next.game.statusTone,
      scanKind: next.scan.kind,
    };
    last = current;
    if (!previous.initialized) return;
    const notifyNotice = (
      title: string,
      tone: string,
      message: string | null,
      source: string,
      testID: string,
    ) => {
      if (!message) return;
      if (message.startsWith("正在")) return;
      notifyReceipt({
        tone: notificationToneFromNotice(tone),
        title,
        message,
        source,
        testID,
      });
    };
    if (next.scan.kind === "idle") {
      if (current.message !== previous.message) {
        notifyNotice("账号管理", current.messageTone, current.message, "account-auth", "notification-account-message");
      }
    }
    if (current.refresh !== previous.refresh) {
      notifyNotice("米游社资料", current.refreshTone, current.refresh, "account-refresh", "notification-account-refresh");
    }
    if (current.spaces !== previous.spaces) {
      notifyNotice("UID 空间", current.spacesTone, current.spaces, "account-space", "notification-account-space");
    }
    if (current.communityNotice !== previous.communityNotice) {
      notifyNotice("社区签到", current.communityNoticeTone, current.communityNotice, "account-community", "notification-account-community-notice");
    }
    if (current.gameSaveError !== previous.gameSaveError) {
      notifyNotice("游戏签到", current.gameSaveErrorTone, current.gameSaveError, "account-game", "notification-account-game-notice");
    }
    if (
      current.communityLabel !== previous.communityLabel &&
      current.communityTone !== "neutral" &&
      current.communityLabel !== ""
    ) {
      notifyReceipt({
        tone: notificationToneFromNotice(current.communityTone),
        title: "社区签到",
        message: current.communityLabel,
        source: "account-community",
        testID: "notification-account-community",
      });
    }
    if (
      current.gameLabel !== previous.gameLabel &&
      current.gameTone !== "neutral" &&
      current.gameLabel !== ""
    ) {
      notifyReceipt({
        tone: notificationToneFromNotice(current.gameTone),
        title: "游戏签到",
        message: current.gameLabel,
        source: "account-game",
        testID: "notification-account-game",
      });
    }
  };
  const run = (action: Promise<AccountSnapshot>) => {
    action.then(apply).catch(() => {});
  };
  const actions: AccountActions = {
    run,
    apply,
    deleteHistory: (uid) => {
      run(NativeAccount.deleteHistory(uid));
    },
    deleteUidSpace: (uid) => {
      run(NativeAccount.deleteUidSpace(uid));
    },
  };
  const submitUid = () => {
    const value = uidDraft().trim();
    if (!validateLocalUid(value)) return;
    NativeAccount.createUid(value)
      .then((next) => {
        apply(next);
        if (
          next.spaces.message?.tone === "accent" &&
          next.spaces.message.message.startsWith("已打开 UID")
        ) {
          uidDraft.set("");
          emptyCreateOpen.set(false);
        }
      })
      .catch(() => {});
  };
  const closeSpacesForConfirm = () => {
    NativeAccount.closeUidPanel()
      .then(apply)
      .catch(() => {});
  };
  effect(() => {
    let active = true;
    let token: number | null = null;
    let delivered = false;
    NativeAccount.subscribe((next) => {
      delivered = true;
      if (active) apply(next);
    })
      .then((subscription) => {
        if (!active) {
          NativeAccount.unsubscribe(subscription.token);
          return;
        }
        token = subscription.token;
        if (!delivered) apply(subscription.snapshot);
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
      <If
        when={snapshot()}
        else={
          <Scroll
            testID="account-loading-scroll"
            style={{ flex: 1, minHeight: 0, minWidth: 0 }}
            contentStyle={{ alignItems: "center" }}
          >
            <View
              testID="account-loading"
              style={{
                width: "100%",
                maxWidth: CONTENT_MAX_WIDTH,
                minWidth: 0,
                padding: SPACE_7,
                gap: SPACE_3,
              }}
            >
              <PageHeader title="账号管理" />
              <LoadingNote testID="account-loading-note" label="正在读取账号数据…" />
            </View>
          </Scroll>
        }
      >
        {(snap) => {
          const contentWidth = () =>
            windowSize().width -
            (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
            1;
          const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
          const wide = () => contentWidth() >= OVERVIEW_SIX_COLUMN_WIDTH;
          const splitTop = () => contentWidth() >= 960;
          const signInColumns = () =>
            contentWidth() >= 960 &&
            snap().community.visible &&
            snap().game.visible;
          const overviewColumns = () =>
            narrow() ? 2 : wide() ? 6 : 3;
          const closeSpaces = () => {
            run(NativeAccount.closeUidPanel());
          };
          const beginClearHistory = (uid: string) => {
            closeSpaces();
            pendingClear.set(uid);
          };
          const beginRemoveSpace = (uid: string) => {
            closeSpaces();
            pendingRemove.set(uid);
          };
          return (
            <>
              <Scroll
                testID="launcher-account-scroll"
                style={{ flex: 1, minHeight: 0, minWidth: 0 }}
                contentStyle={{ alignItems: "center" }}
              >
                <View
                  testID="launcher-page-shell"
                  style={{
                    width: "100%",
                    maxWidth: CONTENT_MAX_WIDTH,
                    minWidth: 0,
                    padding: narrow() ? SPACE_3 : SPACE_7,
                    gap: SPACE_4,
                  }}
                >
                  <PageHeader
                    title="账号管理"
                    meta={snap().header.lastSyncLabel ?? undefined}
                    metaTestID="account-last-sync"
                    actions={
                      <View
                        testID="account-header-actions"
                        style={{
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "center",
                          gap: SPACE_2,
                        }}
                      >
                        <If when={snap().header.showUidSwitcher}>
                          <Button
                            testID="account-uid-switcher-toggle"
                            label={snap().header.uidSwitcherLabel}
                            tooltip={snap().header.uidSwitcherTooltip}
                            variant="secondary"
                            expanded={snap().spaces.open}
                            trailingIcon={
                              snap().spaces.open ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN
                            }
                            controlRef={(node) => uidAnchor.set(node)}
                            onPress={() => actions.run(NativeAccount.toggleUidPanel())}
                          />
                        </If>
                        <If when={snap().header.primaryAction}>
                          {(action) => (
                            <Button
                              testID="account-refresh-profile"
                              label={action().label}
                              variant="secondary"
                              disabled={!action().enabled}
                              onPress={() =>
                                actions.run(NativeAccount.refreshProfile())
                              }
                            />
                          )}
                        </If>
                      </View>
                    }
                  />
                  <If
                    when={
                      snap().authorization.accountId !== null &&
                      snap().authorization.needsRenewal
                    }
                  >
                    <AlertBanner
                      testID="account-renewal-banner"
                      tone="warning"
                      message="米游社授权已过期，请重新扫码续期。"
                      actionLabel="重新扫码续期"
                      actionVariant="primary"
                      actionTestID="account-renewal-action"
                      onAction={() => actions.run(NativeAccount.startScan())}
                    />
                  </If>
                  <If
                    when={snap().overview.empty}
                    else={
                      <View
                        testID="account-profile-flow"
                        style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
                      >
                        <ProfileTopCard
                          snap={snap}
                          actions={actions}
                          narrow={narrow}
                          wide={wide}
                          split={splitTop}
                        />
                        <If when={snap().overview.dataOverview}>
                          {(data) => (
                            <DataOverview
                              data={data()}
                              columns={overviewColumns}
                              onNavigate={props.onNavigate}
                            />
                          )}
                        </If>
                        <View
                          testID="account-sign-in-columns"
                          style={{
                            width: "100%",
                            minWidth: 0,
                            display: "grid",
                            gridTemplateColumns: signInColumns()
                              ? "repeat(2, minmax(0, 1fr))"
                              : "minmax(0, 1fr)",
                            alignItems: "stretch",
                            gap: SPACE_4,
                          }}
                        >
                          <CommunitySection snap={snap} actions={actions} />
                          <GameSignInSection snap={snap} actions={actions} />
                        </View>
                        <ScanDialog snap={snap} actions={actions} />
                      </View>
                    }
                  >
                    <View
                      style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
                    >
                      <EmptyBindCard
                        snapshot={snap}
                        actions={actions}
                        draft={uidDraft}
                        onDraft={(value) => uidDraft.set(value)}
                        onSubmit={submitUid}
                        createOpen={() => emptyCreateOpen()}
                        onToggleCreate={() =>
                          emptyCreateOpen.update((open) => !open)
                        }
                      />
                      <ScanDialog snap={snap} actions={actions} />
                    </View>
                  </If>
                  <UidSpacesPopover
                    snap={snap}
                    actions={actions}
                    anchor={() => uidAnchor()}
                    draft={uidDraft}
                    onDraft={(value) => uidDraft.set(value)}
                    onSubmit={submitUid}
                    onClearHistory={beginClearHistory}
                    onRemoveSpace={beginRemoveSpace}
                  />
                </View>
              </Scroll>
              <ConfirmDialog
                testID="profile-history-delete-dialog"
                cancelTestID="profile-history-delete-cancel"
                confirmTestID="profile-history-delete-confirm"
                open={pendingClear() !== null}
                title={`删除 UID ${pendingClear() ?? ""} 的历史记录？`}
                description={`将清除 UID ${pendingClear() ?? ""} 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。`}
                confirmLabel="删除历史记录"
                destructive
                onCancel={() => pendingClear.set(null)}
                onConfirm={() => {
                  const target = pendingClear();
                  pendingClear.set(null);
                  if (target) actions.deleteHistory(target);
                }}
              />
              <ConfirmDialog
                testID="account-uid-space-delete-dialog"
                cancelTestID="account-uid-space-delete-cancel"
                confirmTestID="account-uid-space-delete-confirm"
                open={pendingRemove() !== null}
                title={`移除 UID ${pendingRemove() ?? ""} 的数据空间？`}
                description={`将永久删除 UID ${pendingRemove() ?? ""} 的数据空间及其中在本机保存的已拥有角色、祈愿记录、背包快照、成就、养成计划与圣遗物预设，且无法恢复。其他 UID 的数据空间和米游社授权会保留。${
                  pendingRemove() !== null &&
                  pendingRemove() === snap().spaces.historyUid
                    ? "当前游戏 UID 将切换到剩余 UID 或清空选择。"
                    : ""
                }`}
                confirmLabel="移除 UID 数据空间"
                destructive
                onCancel={() => pendingRemove.set(null)}
                onConfirm={() => {
                  const target = pendingRemove();
                  pendingRemove.set(null);
                  if (target) actions.deleteUidSpace(target);
                }}
              />
            </>
          );
        }}
      </If>
    </View>
  );
}
