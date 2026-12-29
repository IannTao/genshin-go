//! Home real-time daily note card, cached icon slots and detail content dialog.

import type { ViewRef } from "nsh";
import { Image, Text, View, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { NativeHomeGame, type HomeDailyNoteSnapshot } from "genshin-go/native";
import {
  Avatar,
  Button,
  Card,
  CardHeading,
  ContentDialog,
  Hairline,
  Icon,
  ICON_SMALL,
  IconButton,
  NoticeBanner,
  PillBadge,
  ProgressBar,
  SubtleCell,
  focusRing,
  type BadgeTone,
} from "../design/components";
import {
  ICON_CHECK_CIRCLE,
  ICON_CHEVRON_RIGHT,
  ICON_COMPASS,
  ICON_GEM,
  ICON_HOME,
  ICON_REFRESH,
  ICON_STAR,
  ICON_SWORD,
  ICON_TROPHY,
  ICON_LAYERS,
} from "../design/icons";
import {
  HAIRLINE,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";
import type { PageKey } from "../shell/navigation";

const iconPathCache = new Map<string, string | null>();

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

async function requestDailyNoteIcon(request: unknown): Promise<string | null> {
  const value = await (NativeHomeGame.dailyNoteIcon(request) as Promise<unknown>);
  if (typeof value === "string") return value;
  if (value && typeof value === "object") {
    const record = value as { status?: unknown; path?: unknown };
    if (record.status === "ready" && typeof record.path === "string") {
      return record.path;
    }
  }
  return null;
}

function slotIconKey(slot: string): string {
  return `slot|${slot}`;
}

function avatarIconKey(url: string): string {
  return `avatar|${url}`;
}

/** Cached official item icon slot for one daily note metric row. */
function DailyNoteSlotIcon(props: {
  slot: "resin" | "expedition" | "home_coin" | "commission" | "lixing";
  testID: string;
  fallback: string;
  boxed?: boolean;
  warning?: boolean;
}) {
  const key = slotIconKey(props.slot);
  const cached = signal<string | null>(iconPathCache.get(key) ?? null);
  effect(() => {
    const existing = iconPathCache.get(key);
    if (existing !== undefined) {
      cached.set(existing);
      return;
    }
    let active = true;
    requestDailyNoteIcon({ kind: "slot", slot: props.slot })
      .then((path) => {
        iconPathCache.set(key, path);
        if (active) cached.set(path);
      })
      .catch(() => {
        iconPathCache.set(key, null);
        if (active) cached.set(null);
      });
    return () => {
      active = false;
    };
  });
  const boxed = () => props.boxed === true;
  const warning = () => props.warning === true;
  const box = () => (boxed() ? 28 : 24);
  const icon = () => (boxed() ? ICON_SMALL : undefined);
  return (
    <View
      testID={props.testID}
      accessibilityLabel={`${props.slot} 图标`}
      style={{
        width: box(),
        height: box(),
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: RADIUS_CONTROL,
        backgroundColor: boxed()
          ? warning()
            ? p().warningBadgeBg
            : p().navActiveBg
          : "transparent",
      }}
    >
      <If
        when={cached()}
        else={
          <View testID={`${props.testID}-fallback`}>
            <Icon
              markup={props.fallback}
              color={warning() ? p().warningBadgeInk : p().mutedInk}
              size={icon() ?? ICON_SMALL}
            />
          </View>
        }
      >
        {(src) => (
          <Image
            testID={`${props.testID}-image`}
            src={src()}
            style={{
              width: box(),
              height: box(),
              borderRadius: RADIUS_CONTROL,
            }}
          />
        )}
      </If>
    </View>
  );
}

function DailyNoteAvatar(props: { index: number; url: string | null | undefined }) {
  const url = () => props.url ?? "";
  const cached = signal<string | null>(
    props.url ? iconPathCache.get(avatarIconKey(props.url)) ?? null : null,
  );
  effect(() => {
    const current = url();
    if (!current) {
      cached.set(null);
      return;
    }
    const key = avatarIconKey(current);
    const existing = iconPathCache.get(key);
    if (existing !== undefined) {
      cached.set(existing);
      return;
    }
    let active = true;
    requestDailyNoteIcon({ kind: "expedition_avatar", url: current })
      .then((path) => {
        iconPathCache.set(key, path);
        if (active) cached.set(path);
      })
      .catch(() => {
        iconPathCache.set(key, null);
        if (active) cached.set(null);
      });
    return () => {
      active = false;
    };
  });
  return (
    <View testID={`home-note-detail-avatar-${props.index}`}>
      <Avatar
        size={24}
        src={cached()}
        testID={`home-note-detail-avatar-${props.index}-image`}
        accessibilityLabel={`派遣角色 ${props.index + 1} 头像`}
      />
    </View>
  );
}

function DailyNoteRow(props: {
  testID: string;
  slot: "expedition" | "home_coin" | "commission";
  label: string;
  value: () => string;
  tone: () => string;
  warning: () => boolean;
  fallback: string;
}) {
  const valueColor = () => {
    if (props.warning()) return p().warningBadgeInk;
    if (props.tone() === "danger" || props.tone() === "negative") return p().dangerInk;
    return p().ink;
  };
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 44,
        paddingVertical: SPACE_2,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_3,
      }}
    >
      <View
        style={{
          minWidth: 0,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <DailyNoteSlotIcon
          slot={props.slot}
          testID={`home-note-icon-${props.slot}`}
          fallback={props.fallback}
        />
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "500",
            color: p().ink,
          }}
        >
          {props.label}
        </Text>
      </View>
      <View
        style={{
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "flex-end",
          gap: SPACE_2,
        }}
      >
        <If when={props.tone() === "positive"}>
          <Icon
            markup={ICON_CHECK_CIRCLE}
            color={p().positiveBadgeInk}
            size={ICON_SMALL}
          />
        </If>
        <Text
          testID={`${props.testID}-value`}
          style={{
            fontSize: CONTROL,
            fontWeight: "600",
            color: valueColor(),
            fontVariant: ["tabular-nums"],
            textAlign: "right",
          }}
        >
          {props.value()}
        </Text>
      </View>
    </View>
  );
}

function LixingRow(props: { note: () => HomeDailyNoteSnapshot }) {
  const lixing = () => props.note().lixing;
  const item = (label: string, value: () => string, key: string) => (
    <View
      testID={`home-note-lixing-${key}`}
      style={{
        flexDirection: "row",
        alignItems: "baseline",
        gap: SPACE_1,
      }}
    >
      <Text
        testID={`home-note-lixing-${key}-label`}
        style={{
          fontSize: META,
          fontWeight: "400",
          color: p().mutedInk,
        }}
      >
        {label}
      </Text>
      <Text
        testID={`home-note-lixing-${key}-value`}
        style={{
          fontSize: CONTROL,
          fontWeight: "600",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {value()}
      </Text>
    </View>
  );
  return (
    <View
      testID="home-note-lixing"
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 44,
        paddingVertical: SPACE_2,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_3,
      }}
    >
      <View
        style={{
          minWidth: 0,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <DailyNoteSlotIcon
          slot="lixing"
          testID="home-note-icon-lixing"
          fallback={slotFallback("lixing")}
        />
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "500",
            color: p().ink,
          }}
        >
          砺行修远
        </Text>
      </View>
      <View
        testID="home-note-lixing-values"
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_3,
          flexShrink: 0,
        }}
      >
        {item("本期进度", () => lixing().periodText, "period")}
        <View
          style={{
            width: HAIRLINE,
            height: 14,
            backgroundColor: p().border,
          }}
        />
        {item("本周进度", () => lixing().weekText, "week")}
      </View>
    </View>
  );
}

function DetailBox(props: {
  testID: string;
  title: string;
  icon: string;
  value: string;
  valueColor?: string;
  sub: string;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().subtleCellBg,
      }}
    >
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Icon markup={props.icon} color={p().mutedInk} size={ICON_SMALL} />
        <Text style={{ fontSize: META, color: p().mutedInk, flexShrink: 1 }}>
          {props.title}
        </Text>
      </View>
      <Text
        testID={`${props.testID}-value`}
        style={{
          fontSize: CARD_HEADING,
          fontWeight: "600",
          color: props.valueColor ?? p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
      <Text
        testID={`${props.testID}-sub`}
        style={{
          fontSize: META,
          color: p().bodyInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.sub}
      </Text>
    </View>
  );
}

/** Real-time daily note detail content dialog. */
export function DailyNoteDetailDialog(props: {
  open: () => boolean;
  note: () => HomeDailyNoteSnapshot;
  onRefresh: () => void;
  onClose: () => void;
}) {
  const note = () => props.note();
  const detail = () => note().detail;
  const expeditionCount = () =>
    `${note().expedition.current ?? "—"}/${note().expedition.max ?? "—"}`;
  return (
    <ContentDialog
      open={props.open()}
      title="实时便签详情"
      width={560}
      testID="home-note-detail-dialog"
      cardTestID="home-note-detail-card"
      closeTestID="home-note-detail-dismiss"
      onClose={props.onClose}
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
        <PillBadge
          testID="home-note-detail-badge"
          textTestID="home-note-detail-badge-text"
          label={note().badgeLabel}
          tone={toBadgeTone(note().badgeTone)}
        />
      </View>
      <View
        testID="home-note-detail-overview"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
          gap: SPACE_2,
          alignItems: "stretch",
        }}
      >
        <DetailBox
          testID="home-note-detail-boss"
          title="值得铭记的强敌（周本减半）"
          icon={ICON_SWORD}
          value={detail().weeklyBossText}
          sub={detail().weeklyBossSub}
        />
        <DetailBox
          testID="home-note-detail-transformer"
          title="参量质变仪"
          icon={ICON_LAYERS}
          value={detail().transformerText}
          valueColor={
            detail().transformerReady ? p().positiveBadgeInk : p().ink
          }
          sub={detail().transformerSub}
        />
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          gap: SPACE_2,
        }}
      >
        <View
          testID="home-note-detail-expedition-summary"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_2,
          }}
        >
          <Text
            style={{
              fontSize: BODY,
              fontWeight: "600",
              color: p().ink,
            }}
          >
            探索派遣明细
          </Text>
          <Text
            testID="home-note-detail-expedition-count"
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {expeditionCount()}
          </Text>
        </View>
        <View
          testID="home-note-detail-expeditions"
          style={{
            width: "100%",
            minWidth: 0,
            paddingHorizontal: SPACE_3,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().subtleCellBg,
            gap: 0,
          }}
        >
          <If
            when={detail().expeditions.length > 0}
            else={
              <Text
                testID="home-note-detail-expeditions-empty"
                style={{
                  paddingVertical: SPACE_3,
                  fontSize: BODY,
                  color: p().mutedInk,
                }}
              >
                —
              </Text>
            }
          >
            <Each
              of={detail().expeditions}
              key={(item) => item.index}
            >
              {(item) => (
                <View style={{ width: "100%", minWidth: 0 }}>
                  <View
                    testID={`home-note-detail-expedition-${item().index}`}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      minHeight: 40,
                      paddingVertical: SPACE_2,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_3,
                    }}
                  >
                    <DailyNoteAvatar
                      index={item().index}
                      url={item().avatarUrl}
                    />
                    <Text
                      testID={`home-note-detail-expedition-name-${item().index}`}
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: BODY,
                        fontWeight: "500",
                        color: p().ink,
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {item().name}
                    </Text>
                    <PillBadge
                      testID={`home-note-detail-expedition-status-${item().index}`}
                      textTestID={`home-note-detail-expedition-status-text-${item().index}`}
                      label={item().statusText}
                      tone={item().finished ? "positive" : "neutral"}
                    />
                    <Text
                      testID={`home-note-detail-expedition-remain-${item().index}`}
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        flexShrink: 0,
                      }}
                    >
                      {item().remainText}
                    </Text>
                  </View>
                  <If
                    when={item().index + 1 < detail().expeditions.length}
                  >
                    <Hairline />
                  </If>
                </View>
              )}
            </Each>
          </If>
        </View>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "flex-end",
          gap: SPACE_2,
        }}
      >
        <Button
          testID="home-note-detail-refresh"
          label="立即刷新"
          icon={ICON_REFRESH}
          variant="secondary"
          disabled={note().refreshing}
          onPress={props.onRefresh}
        />
        <Button
          testID="home-note-detail-close"
          label="关闭"
          variant="primary"
          onPress={props.onClose}
        />
      </View>
    </ContentDialog>
  );
}

function slotFallback(slot: "resin" | "expedition" | "home_coin" | "commission" | "lixing"): string {
  switch (slot) {
    case "resin":
      return ICON_GEM;
    case "expedition":
      return ICON_COMPASS;
    case "home_coin":
      return ICON_HOME;
    case "commission":
      return ICON_STAR;
    default:
      return ICON_TROPHY;
  }
}

function DailyNoteMoreLink(props: {
  onPress: () => void;
  controlRef?: (node: ViewRef | null) => void;
}) {
  const hovered = signal(false);
  return (
    <BaseButton
      ref={props.controlRef}
      testID="home-note-more"
      role="link"
      accessibilityLabel="查看更多"
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        alignSelf: "flex-start",
        flexShrink: 0,
        minHeight: 28,
        paddingHorizontal: SPACE_1,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{ backgroundColor: p().navActiveBg }}
      activeStyle={{ backgroundColor: p().navActiveBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text
        style={{
          fontSize: META,
          fontWeight: "500",
          color: hovered() ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        查看更多
      </Text>
      <Icon
        markup={ICON_CHEVRON_RIGHT}
        color={hovered() ? p().navActiveInk : p().mutedInk}
        size={ICON_SMALL}
      />
    </BaseButton>
  );
}

/** Home real-time daily note card (plan 1 ratio layout). */
export function DailyNoteCard(props: {
  note: () => HomeDailyNoteSnapshot;
  refresh: () => void;
  onMore: () => void;
  moreRef?: (node: ViewRef | null) => void;
  onNavigate: (page: PageKey) => void;
  compact: boolean;
}) {
  const note = () => props.note();
  const unbound = () => note().state === "unbound";
  const staleOpacity = () => (note().stale ? 0.86 : 1);
  const resin = () => note().resin;
  const bodyColumns = () =>
    props.compact ? "minmax(0, 1fr)" : "244px minmax(0, 1fr)";
  return (
    <Card
      testID="home-daily-note-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <View
        testID="home-note-header"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <CardHeading testID="home-note-title">实时便签</CardHeading>
        <PillBadge
          testID="home-note-badge"
          textTestID="home-note-badge-text"
          label={note().badgeLabel}
          tone={toBadgeTone(note().badgeTone)}
        />
        <View style={{ flex: 1, minWidth: 0 }} />
        <If when={!unbound()}>
          <IconButton
            testID="home-note-refresh"
            icon={ICON_REFRESH}
            label="刷新实时便签"
            compact
            disabled={note().refreshing}
            onPress={props.refresh}
          />
          <DailyNoteMoreLink
            onPress={props.onMore}
            controlRef={props.moreRef}
          />
        </If>
      </View>
      <If
        when={unbound()}
        else={
          <>
            <If when={note().degradedNotice != null}>
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  gap: SPACE_2,
                }}
              >
                <NoticeBanner
                  notice={note().degradedNotice}
                  testID="home-note-degraded"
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
                  <If when={note().canRetry}>
                    <Button
                      testID="home-note-retry"
                      label="重试刷新"
                      variant="secondary"
                      disabled={note().refreshing}
                      onPress={props.refresh}
                    />
                  </If>
                  <If when={note().canRenew}>
                    <Button
                      testID="home-note-renew"
                      label={note().renewLabel || "前往续期"}
                      variant="secondary"
                      onPress={() => props.onNavigate("account")}
                    />
                  </If>
                </View>
              </View>
            </If>
            <View
              testID="home-note-body"
              style={{
                width: "100%",
                minWidth: 0,
                flex: 1,
                display: "grid",
                gridTemplateColumns: bodyColumns(),
                gap: SPACE_3,
                alignItems: "stretch",
              }}
            >
              <View
                testID="home-note-resin"
                style={{
                  minWidth: 0,
                  padding: SPACE_4,
                  gap: SPACE_3,
                  borderRadius: RADIUS_CONTROL,
                  backgroundColor: resin().warning
                    ? p().warningBg
                    : p().subtleCellBg,
                  justifyContent: "space-between",
                  opacity: staleOpacity(),
                }}
              >
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <DailyNoteSlotIcon
                    slot="resin"
                    testID="home-note-icon-resin"
                    fallback={slotFallback("resin")}
                    boxed
                    warning={resin().warning}
                  />
                  <Text
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "500",
                      color: p().ink,
                    }}
                  >
                    原粹树脂
                  </Text>
                </View>
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "baseline",
                    gap: SPACE_1,
                  }}
                >
                  <Text
                    testID="home-note-resin-value"
                    style={{
                      fontSize: PAGE_TITLE,
                      fontWeight: "600",
                      color: resin().warning ? p().dangerInk : p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {resin().current != null ? `${resin().current}` : "—"}
                  </Text>
                  <Text
                    testID="home-note-resin-max"
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "400",
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    /{resin().max != null ? `${resin().max}` : "—"}
                  </Text>
                </View>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    gap: SPACE_2,
                  }}
                >
                  <ProgressBar
                    testID="home-note-resin-progress"
                    value={resin().progress}
                    tone={resin().warning ? "danger" : "accent"}
                    thin
                    label="原粹树脂进度"
                  />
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
                    <Text
                      testID="home-note-resin-eta"
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: META,
                        fontWeight: resin().warning ? "500" : "400",
                        color: resin().warning
                          ? p().warningInk
                          : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {resin().eta}
                    </Text>
                    <Text
                      testID="home-note-resin-eta-short"
                      style={{
                        fontSize: META,
                        fontWeight: resin().warning ? "500" : "400",
                        color: resin().warning
                          ? p().warningInk
                          : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        flexShrink: 0,
                      }}
                    >
                      {resin().etaShort}
                    </Text>
                  </View>
                </View>
              </View>
              <View
                testID="home-note-list"
                style={{
                  minWidth: 0,
                  paddingHorizontal: SPACE_4,
                  paddingVertical: SPACE_1,
                  borderRadius: RADIUS_CONTROL,
                  backgroundColor: p().subtleCellBg,
                  justifyContent: "space-between",
                  opacity: staleOpacity(),
                }}
              >
                <DailyNoteRow
                  testID="home-note-expedition"
                  slot="expedition"
                  label="探索派遣"
                  value={() => note().expedition.valueText}
                  tone={() => note().expedition.tone}
                  warning={() => note().expedition.warning}
                  fallback={slotFallback("expedition")}
                />
                <Hairline />
                <DailyNoteRow
                  testID="home-note-home-coin"
                  slot="home_coin"
                  label="洞天财瓮"
                  value={() => note().homeCoin.valueText}
                  tone={() => note().homeCoin.tone}
                  warning={() => note().homeCoin.warning}
                  fallback={slotFallback("home_coin")}
                />
                <Hairline />
                <DailyNoteRow
                  testID="home-note-commission"
                  slot="commission"
                  label="每日委托奖励"
                  value={() => note().commission.valueText}
                  tone={() => note().commission.tone}
                  warning={() => note().commission.warning}
                  fallback={slotFallback("commission")}
                />
                <Hairline />
                <LixingRow note={note} />
              </View>
            </View>
          </>
        }
      >
        <SubtleCell
          testID="home-note-unbound"
          style={{
            width: "100%",
            minWidth: 0,
            alignItems: "stretch",
            padding: SPACE_4,
            gap: SPACE_3,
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
              gap: SPACE_3,
            }}
          >
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "500",
                color: p().ink,
              }}
            >
              尚未绑定米哈游账号
            </Text>
            <Button
              testID="home-note-bind"
              label="前往扫码绑定"
              variant="primary"
              onPress={() => props.onNavigate("account")}
            />
          </View>
        </SubtleCell>
      </If>
    </Card>
  );
}
