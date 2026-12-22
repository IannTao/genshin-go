//! TSX wishes page: pool overview, pity bars, virtualized record details,
//! UIGF archive import/export and cross-page encyclopedia links.

import type { JSX } from "nsh";
import { Image, List, Scroll, Text, View, computed, effect, signal } from "nsh";
import { Button as BaseButton, Input } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  Icon,
  ProgressBar,
  SegmentedControl,
} from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
  ICON_PACKAGE,
  ICON_SWORD,
  ICON_USER,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INDICATOR,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import {
  BODY,
  CARD_HEADING,
  CONTROL,
  EYEBROW,
  META,
  PAGE_TITLE,
} from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import {
  cancelImport,
  cancelWishSync,
  clearImport,
  confirmImport,
  detailWishes,
  exportDefault,
  exportWithPicker,
  getWishesSnapshot,
  loadWishIcon,
  openUigfStandard,
  pickImportFile,
  selectImportGroup,
  selectImportTarget,
  startImport,
  startWishSync,
  subscribeWishes,
  unsubscribeWishes,
} from "./bridge";
import type {
  BridgeNotice,
  DetailRow,
  ExportOutcome,
  ImportOutcome,
  LinkProjection,
  NoticeTone,
  PendingImport,
  PendingSelection,
  PickFileResponse,
  PityProjection,
  PoolCard,
  ProgressRecord,
  TierKey,
  WishesSnapshot,
  WishSyncOutcome,
  WishSyncProgress,
} from "./types";

const PROGRESS_MAX_HEIGHT = 240;
const EMPTY_PROGRESS_HEIGHT = 88;
const DETAIL_TABLE_MIN_WIDTH = 720;
const DETAIL_LIST_HEIGHT = 460;
const DETAIL_ITEM_MIN_WIDTH = 220;
const DETAIL_KIND_WIDTH = 72;
const DETAIL_RARITY_WIDTH = 72;
const DETAIL_WATERMARK_WIDTH = 104;
const DETAIL_TIME_WIDTH = 170;

type CardRarity = "five" | "four";

function noticeTone(tone: NoticeTone): Tone {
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

function tierColor(tier: TierKey): string {
  switch (tier) {
    case "mid":
      return p().meterMidFill;
    case "high":
      return p().meterHighFill;
    default:
      return p().meterGoodFill;
  }
}

function rarityInk(rarityKey: string): string {
  switch (rarityKey) {
    case "five":
      return p().rarityFiveInk;
    case "four":
      return p().rarityFourInk;
    case "three":
      return p().rarityThreeInk;
    default:
      return p().mutedInk;
  }
}

function raritySolidBg(rarityKey: string): string {
  switch (rarityKey) {
    case "five":
      return p().rarityFiveInk;
    case "four":
      return p().rarityFourInk;
    case "three":
      return p().rarityThreeInk;
    default:
      return p().rarityOtherInk;
  }
}

function kindIcon(kind: string): string {
  switch (kind) {
    case "character":
      return ICON_USER;
    case "weapon":
      return ICON_SWORD;
    default:
      return ICON_PACKAGE;
  }
}

function clampRatio(ratio: number): number {
  if (!Number.isFinite(ratio)) return 0;
  return Math.max(0, Math.min(1, ratio));
}

function percentWidth(ratio: number): `${number}%` {
  return `${Math.round(clampRatio(ratio) * 1000) / 10}%` as `${number}%`;
}

function DisclosureSection(props: {
  toggleTestID: string;
  contentTestID: string;
  title: string;
  summary?: string;
  open: () => boolean;
  onToggle: () => void;
  children?: JSX.Element;
}) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <BaseButton
        testID={props.toggleTestID}
        accessibilityLabel={props.title}
        expanded={props.open()}
        accessibilityState={{ expanded: props.open() }}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().surface,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
          {props.title}
        </Text>
        {props.summary ? (
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.summary}
          </Text>
        ) : null}
        <View style={{ flex: 1, minWidth: 0 }} />
        <Icon
          markup={props.open() ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN}
          color={p().mutedInk}
          size={16}
        />
      </BaseButton>
      <If when={props.open()}>
        <View
          testID={props.contentTestID}
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          {props.children}
        </View>
      </If>
    </View>
  );
}

function FilterChip(props: {
  label: string;
  testID: string;
  selected: boolean;
  onPress: () => void;
}) {
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={props.selected}
      accessibilityLabel={props.label}
      accessibilityState={{ selected: props.selected }}
      onPress={props.onPress}
      style={{
        minHeight: 28,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: props.selected ? p().navActiveBg : p().card,
        transitionProperty: "background-color",
        transitionDuration: 120,
      }}
      hoverStyle={{ backgroundColor: p().controlHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text
        style={{
          fontSize: BODY,
          fontWeight: props.selected ? "600" : "400",
          color: props.selected ? p().navActiveInk : p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}

function WishIcon(props: {
  iconTestID: string;
  imageTestID: string;
  placeholderTestID: string;
  target: LinkProjection | null;
  kind: string;
  size?: number;
}) {
  const cached = signal<{ key: string; path: string } | null>(null);
  effect(() => {
    const target = props.target;
    if (!target) return;
    const key = `${target.category}:${target.slug}`;
    let active = true;
    loadWishIcon(target.category, target.slug)
      .then((path) => {
        if (active && path) cached.set({ key, path });
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });
  const displayed = computed(() => {
    const target = props.target;
    const value = cached();
    if (!target || !value) return null;
    return value.key === `${target.category}:${target.slug}` ? value.path : null;
  });
  const size = props.size ?? 20;
  return (
    <View
      testID={props.iconTestID}
      style={{ width: size, height: size, flexShrink: 0 }}
    >
      <If
        when={displayed()}
        else={
          <View
            testID={props.placeholderTestID}
            style={{
              width: size,
              height: size,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: RADIUS_CONTROL,
              backgroundColor: p().control,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Icon markup={kindIcon(props.kind)} color={p().mutedInk} size={16} />
          </View>
        }
      >
        {(path) => (
          <Image
            testID={props.imageTestID}
            src={path()}
            style={{
              width: size,
              height: size,
              borderRadius: RADIUS_CONTROL,
            }}
          />
        )}
      </If>
    </View>
  );
}

function PityBar(props: { pity: () => PityProjection }) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
      <View
        style={{
          position: "relative",
          width: "100%",
          height: 28,
          borderRadius: RADIUS_CONTROL,
          overflow: "hidden",
          backgroundColor: p().progressTrack,
        }}
      >
        <View
          style={{
            position: "absolute",
            left: 0,
            top: 0,
            bottom: 0,
            width: percentWidth(props.pity().ratio),
            backgroundColor: tierColor(props.pity().tier),
          }}
        />
        <View
          style={{
            position: "relative",
            width: "100%",
            height: "100%",
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            paddingHorizontal: SPACE_2,
          }}
        >
          <Text style={{ fontSize: BODY, fontWeight: "600", color: p().ink }}>已垫</Text>
          <Text
            style={{
              fontSize: BODY,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.pity().short}
          </Text>
        </View>
      </View>
      <Text
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.pity().label}
      </Text>
    </View>
  );
}

function RarityToggle(props: {
  pool: () => PoolCard;
  rarity: () => CardRarity;
  onChange: (rarity: CardRarity) => void;
}) {
  return (
    <SegmentedControl
      label="星级切换"
      value={props.rarity()}
      options={[
        { value: "five", label: "5 星", testID: props.pool().fiveToggleTestId },
        { value: "four", label: "4 星", testID: props.pool().fourToggleTestId },
      ]}
      onChange={(value) => props.onChange(value as CardRarity)}
    />
  );
}

function ProgressRow(props: {
  record: () => ProgressRecord;
  index: () => number;
  poolKey: string;
  onOpenTarget: (target: LinkProjection) => void;
}) {
  return (
    <View
      style={{
        position: "relative",
        width: "100%",
        height: 32,
        flexShrink: 0,
        borderRadius: RADIUS_CONTROL,
        overflow: "hidden",
        backgroundColor: p().progressTrack,
      }}
    >
      <View
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          bottom: 0,
          width: percentWidth(props.record().ratio),
          backgroundColor: tierColor(props.record().tier),
        }}
      />
      <View
        style={{
          position: "relative",
          width: "100%",
          height: "100%",
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: SPACE_2,
        }}
      >
        <WishIcon
          iconTestID={`wish-progress-icon-${props.poolKey}-${props.index()}`}
          imageTestID={`wish-progress-image-${props.poolKey}-${props.index()}`}
          placeholderTestID={`wish-progress-placeholder-${props.poolKey}-${props.index()}`}
          target={props.record().target}
          kind={props.record().kind}
          size={20}
        />
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: BODY,
            color: p().ink,
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {props.record().name}
        </Text>
        <If when={props.record().target}>
          {(target) => (
            <BaseButton
              testID={`wish-progress-link-${props.poolKey}-${props.index()}`}
              accessibilityLabel="资料"
              onPress={() => props.onOpenTarget(target())}
              style={{
                minHeight: 24,
                paddingHorizontal: SPACE_1,
                paddingVertical: 1,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().card,
              }}
              hoverStyle={{ backgroundColor: p().buttonHoverBg }}
              activeStyle={{ backgroundColor: p().buttonPressBg }}
              focusVisibleStyle={focusRing()}
            >
              <Text style={{ fontSize: META, fontWeight: "600", color: p().ink }}>
                资料
              </Text>
            </BaseButton>
          )}
        </If>
        <If when={props.record().upLabel}>
          {(label) => (
            <View
              style={{
                flexShrink: 0,
                paddingHorizontal: SPACE_1,
                paddingVertical: 1,
                borderRadius: RADIUS_INDICATOR,
                backgroundColor:
                  label() === "up!" ? p().positiveBadgeBg : p().negativeBadgeBg,
              }}
            >
              <Text
                style={{
                  fontSize: EYEBROW,
                  fontWeight: "600",
                  color: label() === "up!" ? p().positiveBadgeInk : p().negativeBadgeInk,
                }}
              >
                {label()}
              </Text>
            </View>
          )}
        </If>
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "600",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.record().drawsLabel}
        </Text>
      </View>
    </View>
  );
}

function ProgressEmpty(props: { rarity: () => CardRarity; poolKey: string }) {
  return (
    <View
      style={{
        width: "100%",
        height: EMPTY_PROGRESS_HEIGHT,
        alignItems: "center",
        justifyContent: "center",
        gap: SPACE_1,
      }}
    >
      <Text
        style={{
          fontSize: BODY,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`暂无 ${props.rarity() === "four" ? 4 : 5} 星记录`}
      </Text>
      <If when={props.poolKey === "chronicled" && props.rarity() === "five"}>
        <Text style={{ fontSize: META, color: p().mutedInk }}>
          集录与溯光共享 90 抽保底
        </Text>
      </If>
    </View>
  );
}

function MetricRow(props: { label: string; value: string }) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_1,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        style={{
          fontSize: BODY,
          fontWeight: "600",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

function PoolCardView(props: {
  pool: () => PoolCard;
  rarity: () => CardRarity;
  onRarityChange: (rarity: CardRarity) => void;
  statsOpen: () => boolean;
  onToggleStats: () => void;
  onOpenTarget: (target: LinkProjection) => void;
}) {
  const records = () =>
    props.rarity() === "four" ? props.pool().fourRecords : props.pool().fiveRecords;
  const pity = () =>
    props.rarity() === "four" ? props.pool().pity.four : props.pool().pity.five;
  return (
    <Card
      testID={props.pool().cardTestId}
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "stretch",
        overflow: "hidden",
        padding: SPACE_4,
        gap: SPACE_2,
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <View
          testID={`${props.pool().cardTestId}-title`}
          style={{ width: "100%", minWidth: 0 }}
        >
          <CardHeading>{props.pool().label}</CardHeading>
        </View>
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`${props.pool().total} 抽`}
        </Text>
      </View>
      <RarityToggle
        pool={props.pool}
        rarity={props.rarity}
        onChange={props.onRarityChange}
      />
      <PityBar pity={pity} />
      <View style={{ width: "100%", minWidth: 0 }}>
        <If
          when={records().length > 0}
          else={
            <View
              testID={props.pool().progressTestId}
              style={{ width: "100%", minWidth: 0 }}
            >
              <ProgressEmpty rarity={props.rarity} poolKey={props.pool().key} />
            </View>
          }
        >
          <List
            testID={props.pool().progressTestId}
            each={records()}
            keyExtractor={(record, index) =>
              `${props.pool().key}-${props.rarity()}-${index}-${record.itemId}`
            }
            estimatedItemSize={36}
            style={{
              width: "100%",
              height: Math.min(
                PROGRESS_MAX_HEIGHT,
                Math.max(36, records().length * 36 - SPACE_1),
              ),
            }}
            separator={<View style={{ height: SPACE_1 }} />}
          >
            {(record, index) => (
              <ProgressRow
                record={record}
                index={index}
                poolKey={props.pool().key}
                onOpenTarget={props.onOpenTarget}
              />
            )}
          </List>
        </If>
      </View>
      <View style={{ flex: 1 }} />
      <DisclosureSection
        toggleTestID={`${props.pool().cardTestId}-stats-toggle`}
        contentTestID={`${props.pool().cardTestId}-stats`}
        title="详细统计"
        open={props.statsOpen}
        onToggle={props.onToggleStats}
      >
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.pool().stats.dateRange}
        </Text>
        <MetricRow
          label={props.pool().stats.averageTitle}
          value={props.pool().stats.averageLabel}
        />
        <MetricRow label="5 星 统计" value={props.pool().stats.fiveLabel} />
        <MetricRow label="4 星 统计" value={props.pool().stats.fourLabel} />
        <MetricRow label="3 星 统计" value={props.pool().stats.threeLabel} />
        <If when={props.pool().stats.unknownLabel}>
          {(unknown) => <MetricRow label="星级未知" value={unknown()} />}
        </If>
      </DisclosureSection>
    </Card>
  );
}

function DetailRowView(props: {
  row: () => DetailRow;
  onOpenTarget: (target: LinkProjection) => void;
}) {
  return (
    <View
      testID={`wish-detail-row-${props.row().id}`}
      style={{
        width: "100%",
        minWidth: DETAIL_TABLE_MIN_WIDTH,
        height: 36,
        flexShrink: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingHorizontal: SPACE_2,
        borderRadius: RADIUS_CONTROL,
      }}
    >
      <View
        style={{
          flex: 1,
          minWidth: DETAIL_ITEM_MIN_WIDTH,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <WishIcon
          iconTestID={`wish-detail-icon-${props.row().id}`}
          imageTestID={`wish-detail-image-${props.row().id}`}
          placeholderTestID={`wish-detail-placeholder-${props.row().id}`}
          target={props.row().target}
          kind={props.row().kind}
          size={20}
        />
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "600",
            color: rarityInk(props.row().rarityKey),
            minWidth: 0,
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {props.row().name}
        </Text>
        <If
          when={props.row().target}
          else={
            <Text
              style={{
                flexShrink: 0,
                fontSize: EYEBROW,
                color: p().mutedInk,
              }}
            >
              暂无对应资料
            </Text>
          }
        >
          {(target) => (
            <BaseButton
              testID={`wish-detail-link-${props.row().id}`}
              accessibilityLabel="查看资料"
              onPress={() => props.onOpenTarget(target())}
              style={{
                minHeight: 24,
                flexShrink: 0,
                paddingHorizontal: SPACE_2,
                paddingVertical: 1,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().card,
              }}
              hoverStyle={{ backgroundColor: p().buttonHoverBg }}
              activeStyle={{ backgroundColor: p().buttonPressBg }}
              focusVisibleStyle={focusRing()}
            >
              <Text style={{ fontSize: META, fontWeight: "600", color: p().ink }}>
                查看资料
              </Text>
            </BaseButton>
          )}
        </If>
      </View>
      <Text
        style={{
          width: DETAIL_KIND_WIDTH,
          flexShrink: 0,
          fontSize: META,
          color: p().mutedInk,
        }}
      >
        {props.row().kindLabel}
      </Text>
      <View style={{ width: DETAIL_RARITY_WIDTH, flexShrink: 0 }}>
        <View
          style={{
            alignSelf: "flex-start",
            paddingHorizontal: SPACE_2,
            paddingVertical: 1,
            borderRadius: RADIUS_INDICATOR,
            backgroundColor: raritySolidBg(props.row().rarityKey),
          }}
        >
          <Text
            style={{
              fontSize: EYEBROW,
              fontWeight: "600",
              color: p().solidBadgeInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.row().rarityLabel}
          </Text>
        </View>
      </View>
      <Text
        testID={`wish-detail-watermark-${props.row().id}`}
        style={{
          width: DETAIL_WATERMARK_WIDTH,
          flexShrink: 0,
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.row().watermark}
      </Text>
      <Text
        style={{
          width: DETAIL_TIME_WIDTH,
          flexShrink: 0,
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.row().timeUtc8}
      </Text>
    </View>
  );
}

export interface WishesPageProps {
  collapsed: boolean;
  active: () => boolean;
  onNavigate: (page: PageKey) => void;
}

export function WishesPage(props: WishesPageProps) {
  const snapshot = signal<WishesSnapshot | null>(null);
  const contentWidth = signal(1040);
  const poolFilter = signal<string | null>(null);
  const rarityFilter = signal<string | null>(null);
  const kindFilter = signal<string | null>(null);
  const query = signal("");
  const page = signal(0);
  const detailOpen = signal(false);
  const statsOpen = signal<Record<string, boolean>>({});
  const cardRarity = signal<Record<string, CardRarity>>({
    standard: "five",
    character: "five",
    weapon: "five",
    chronicled: "five",
  });
  const message = signal<BridgeNotice | null>(null);
  const importOpen = signal(false);
  const importInput = signal("");
  const pending = signal<PendingImport | null>(null);
  const exportOpen = signal(false);
  const syncPending = signal(false);

  let lastDataKey = "";
  let lastUid: string | null | undefined = undefined;

  const refreshSnapshot = () => {
    getWishesSnapshot()
      .then((next) => applySnapshot(next))
      .catch(() => {});
  };

  const clearPendingState = () => {
    pending.set(null);
    clearImport();
  };

  const applySnapshot = (next: WishesSnapshot) => {
    const key = `${next.activeUid ?? ""}|${next.dataRevision}`;
    const dataChanged = key !== lastDataKey;
    const uidChanged = lastUid !== next.activeUid;
    snapshot.set(next);
    if (!dataChanged && !uidChanged) return;
    lastDataKey = key;
    lastUid = next.activeUid;
    poolFilter.set(null);
    rarityFilter.set(null);
    kindFilter.set(null);
    query.set("");
    page.set(0);
    detailOpen.set(false);
    statsOpen.set({});
    cardRarity.set({
      standard: "five",
      character: "five",
      weapon: "five",
      chronicled: "five",
    });
    exportOpen.set(false);
    importOpen.set(false);
    importInput.set("");
    if (uidChanged) message.set(null);
    clearPendingState();
  };

  effect(() => {
    if (!props.active()) return;
    let active = true;
    let delivered = false;
    let token: number | null = null;
    subscribeWishes((next) => {
      delivered = true;
      if (active) applySnapshot(next);
    })
      .then((subscription) => {
        if (!active) {
          unsubscribeWishes(subscription.token);
          return;
        }
        token = subscription.token;
        if (!delivered) applySnapshot(subscription.snapshot);
      })
      .catch(() => {});
    return () => {
      active = false;
      if (token !== null) {
        const current = token;
        token = null;
        unsubscribeWishes(current);
      }
    };
  });

  effect(() => {
    if (props.active()) refreshSnapshot();
  });

  const syncState = computed<WishSyncProgress | null>(() => snapshot()?.sync ?? null);
  const syncBusy = computed(() => syncPending() || syncState()?.running === true);
  const syncProgressLabel = computed(() => {
    const state = syncState();
    if (state?.stage === "fetching" && state.poolLabel !== "") {
      return `正在同步${state.poolLabel}（${state.poolIndex}/${state.poolTotal}）· 已获取 ${state.fetched} 条`;
    }
    return "正在查找游戏内祈愿记录…";
  });
  const syncProgressRatio = computed(() => {
    const state = syncState();
    if (state?.stage !== "fetching" || state.poolTotal <= 0) return 0;
    return Math.max(0, Math.min(1, (state.poolIndex - 1) / state.poolTotal));
  });

  const narrow = computed(() => contentWidth() < NARROW_CONTENT_WIDTH);
  const columns = computed(() => {
    const width = contentWidth();
    if (narrow()) return 1;
    if (width < OVERVIEW_ONE_COLUMN_WIDTH) return 1;
    if (width < OVERVIEW_TWO_COLUMN_WIDTH) return 2;
    return 4;
  });

  const setPoolFilter = (next: string | null) => {
    poolFilter.set(next);
    page.set(0);
  };
  const setRarityFilter = (next: string | null) => {
    rarityFilter.set(next);
    page.set(0);
  };
  const setKindFilter = (next: string | null) => {
    kindFilter.set(next);
    page.set(0);
  };
  const setQuery = (next: string) => {
    query.set(next);
    page.set(0);
  };
  const hasFilters = computed(
    () =>
      poolFilter() !== null ||
      rarityFilter() !== null ||
      kindFilter() !== null ||
      query().trim().length > 0,
  );
  const clearFilters = () => {
    poolFilter.set(null);
    rarityFilter.set(null);
    kindFilter.set(null);
    query.set("");
    page.set(0);
  };

  const detailData = computed(() => {
    if (!detailOpen()) return null;
    const snap = snapshot();
    if (!snap?.hasRecords) return null;
    return detailWishes({
      pool: poolFilter(),
      rarity: rarityFilter(),
      kind: kindFilter(),
      query: query(),
      page: page(),
    });
  });

  const openEncyclopediaTarget = (target: LinkProjection) => {
    openEncyclopediaDetail(
      {
        category: target.category as Parameters<typeof openEncyclopediaDetail>[0]["category"],
        slug: target.slug,
      },
      { origin: "wishes", trailName: target.trailName ?? target.name },
    );
  };

  const openStandard = () => {
    openUigfStandard()
      .then((ok) => {
        if (!ok) {
          message.set({
            tone: "warning",
            message: "无法打开浏览器，请检查默认浏览器设置后重试。",
          });
        }
      })
      .catch(() => {});
  };

  const toggleExportMenu = () => {
    exportOpen.update((open) => !open);
  };
  const exportCurrent = () => {
    exportOpen.set(false);
    exportDefault()
      .then((result) => {
        if (result.notice) message.set(result.notice);
      })
      .catch(() => {});
  };
  const exportPicker = () => {
    exportOpen.set(false);
    exportWithPicker()
      .then((result: ExportOutcome) => {
        if (result.notice) message.set(result.notice);
      })
      .catch(() => {});
  };

  const closeImportPanel = () => {
    importOpen.set(false);
    importInput.set("");
    message.set(null);
    clearPendingState();
  };
  const toggleImportPanel = () => {
    if (importOpen()) {
      closeImportPanel();
    } else {
      importOpen.set(true);
    }
  };
  const onImportInputChange = (value: string) => {
    importInput.set(value);
    if (pending() !== null) clearPendingState();
    message.set(null);
  };
  const runStartImport = (path: string) => {
    startImport(path)
      .then((result: ImportOutcome) => {
        if (result.status === "pending" && result.pending) {
          pending.set(result.pending);
          return;
        }
        if (result.notice) message.set(result.notice);
        if (result.status === "imported") {
          importOpen.set(false);
          importInput.set("");
          pending.set(null);
          if (result.snapshot) {
            applySnapshot(result.snapshot);
          } else {
            refreshSnapshot();
          }
        }
      })
      .catch(() => {});
  };
  const startImportFromInput = () => {
    runStartImport(importInput());
  };
  const browseImportFile = () => {
    pickImportFile()
      .then((result: PickFileResponse) => {
        if (result.error) {
          message.set({ tone: "danger", message: result.error });
          return;
        }
        if (result.path) {
          importInput.set(result.path);
          pending.set(null);
          message.set(null);
          runStartImport(result.path);
        }
      })
      .catch(() => {});
  };
  const selectPendingGroup = (index: number) => {
    selectImportGroup(index)
      .then((result: PendingSelection) => {
        if (result.ok && result.pending) pending.set(result.pending);
      })
      .catch(() => {});
  };
  const selectPendingTarget = (uid: string) => {
    selectImportTarget(uid)
      .then((result: PendingSelection) => {
        if (result.ok && result.pending) pending.set(result.pending);
      })
      .catch(() => {});
  };
  const confirmPendingImport = () => {
    confirmImport()
      .then((result: ImportOutcome) => {
        if (result.notice) message.set(result.notice);
        if (result.status === "imported" || result.status === "closed") {
          pending.set(null);
          if (result.status === "imported") {
            importOpen.set(false);
            importInput.set("");
          }
          if (result.snapshot) {
            applySnapshot(result.snapshot);
          } else {
            refreshSnapshot();
          }
        } else if (result.status === "none") {
          pending.set(null);
        }
      })
      .catch(() => {});
  };
  const cancelPendingImport = () => {
    pending.set(null);
    cancelImport()
      .then((result: ImportOutcome) => {
        if (result.notice) message.set(result.notice);
      })
      .catch(() => {});
  };
  const openAccountFromImport = () => {
    pending.set(null);
    importOpen.set(false);
    importInput.set("");
    clearImport();
    props.onNavigate("account");
  };
  const openAccount = () => props.onNavigate("account");

  const startSync = () => {
    if (syncBusy()) return;
    syncPending.set(true);
    message.set(null);
    startWishSync()
      .then((result: WishSyncOutcome) => {
        syncPending.set(false);
        if (result.snapshot) {
          applySnapshot(result.snapshot);
        } else {
          refreshSnapshot();
        }
        if (result.notice) message.set(result.notice);
      })
      .catch(() => {
        syncPending.set(false);
        message.set({
          tone: "danger",
          message: "祈愿记录同步失败，请稍后重试",
        });
      });
  };

  const cancelSync = () => {
    if (!syncBusy()) return;
    cancelWishSync().catch(() => {});
  };

  const toggleStats = (key: string) => {
    statsOpen.update((current) => ({ ...current, [key]: current[key] !== true }));
  };
  const setPoolRarity = (key: string, rarity: CardRarity) => {
    cardRarity.update((current) => ({ ...current, [key]: rarity }));
  };

  return (
    <Scroll testID="wishes-page-scroll" style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
      <View
        onLayout={(event) => {
          const measured = event.bounds.size.width;
          if (measured > 0 && Math.abs(measured - contentWidth()) > 0.5) {
            contentWidth.set(measured);
          }
        }}
        style={{ width: "100%", minWidth: 0, alignItems: "center" }}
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
                  fontWeight: "400",
                  color: p().ink,
                }}
              >
                祈愿分析
              </Text>
            </View>
          </View>

          <If when={snapshot()}>
            {(snap) => (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                <If when={snap().error}>
                  {(error) => (
                    <AlertBanner
                      testID="wish-error"
                      tone="danger"
                      message={error()}
                    />
                  )}
                </If>
                <If
                  when={snap().error === null || snap().error === undefined}
                >
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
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
                            flexDirection: "row",
                            flexWrap: "wrap",
                            alignItems: "center",
                            gap: SPACE_2,
                            minWidth: 0,
                          }}
                        >
                          <Text
                            style={{
                              fontSize: CONTROL,
                              color: p().ink,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {snap().activeUid
                              ? `当前游戏 UID：${snap().activeUid}`
                              : "尚未选择游戏 UID"}
                          </Text>
                          <If when={snap().activeUid}>
                            <Button
                              testID="wish-switch-uid"
                              label="切换 UID"
                              variant="secondary"
                              onPress={openAccount}
                            />
                          </If>
                        </View>
                        <View
                          style={{
                            flexDirection: "row",
                            flexWrap: "wrap",
                            alignItems: "center",
                            gap: SPACE_2,
                          }}
                        >
                          <BaseButton
                            testID="wish-standard-link"
                            role="link"
                            accessibilityLabel="UIGF 规范"
                            onPress={openStandard}
                            style={{
                              minHeight: 24,
                              paddingHorizontal: SPACE_1,
                              paddingVertical: SPACE_1,
                              borderRadius: RADIUS_CONTROL,
                              backgroundColor: "transparent",
                            }}
                            hoverStyle={{ backgroundColor: p().navHoverBg }}
                            focusVisibleStyle={focusRing()}
                          >
                            <Text
                              style={{
                                fontSize: META,
                                fontWeight: "600",
                                color: p().ink,
                              }}
                            >
                              UIGF 规范
                            </Text>
                          </BaseButton>
                          <Button
                            testID="wish-sync"
                            label="同步祈愿记录"
                            variant={snap().activeUid ? "primary" : "secondary"}
                            disabled={syncBusy()}
                            onPress={startSync}
                          />
                          <If when={snap().hasRecords}>
                            <Button
                              testID="wish-export-open"
                              label="导出 UIGF"
                              variant="secondary"
                              onPress={toggleExportMenu}
                            />
                            <Button
                              testID="wish-import-open"
                              label="导入 UIGF"
                              variant="secondary"
                              onPress={toggleImportPanel}
                            />
                          </If>
                        </View>
                      </View>
                      <If when={syncBusy()}>
                        <Card
                          testID="wish-sync-progress"
                          style={{
                            width: "100%",
                            minWidth: 0,
                            padding: SPACE_3,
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
                              justifyContent: "space-between",
                              gap: SPACE_2,
                            }}
                          >
                            <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                              <Text
                                testID="wish-sync-progress-label"
                                style={{
                                  width: "100%",
                                  minWidth: 0,
                                  fontSize: BODY,
                                  color: p().ink,
                                  fontVariant: ["tabular-nums"],
                                }}
                              >
                                {syncProgressLabel()}
                              </Text>
                              <ProgressBar
                                testID="wish-sync-bar"
                                label="祈愿记录同步进度"
                                value={syncProgressRatio()}
                              />
                            </View>
                            <Button
                              testID="wish-sync-cancel"
                              label={
                                syncState()?.cancelling === true
                                  ? "正在取消…"
                                  : "取消"
                              }
                              variant="secondary"
                              disabled={syncState()?.cancelling === true}
                              onPress={cancelSync}
                            />
                          </View>
                        </Card>
                      </If>
                      <If when={exportOpen() && snap().hasRecords}>
                        <Card
                          testID="wish-export-menu"
                          style={{
                            width: "100%",
                            maxWidth: 520,
                            padding: SPACE_3,
                            gap: SPACE_2,
                            alignItems: "stretch",
                          }}
                        >
                          <Text style={{ fontSize: META, color: p().mutedInk }}>
                            选择导出位置
                          </Text>
                          <View
                            style={{
                              flexDirection: "row",
                              flexWrap: "wrap",
                              alignItems: "center",
                              gap: SPACE_2,
                            }}
                          >
                            <Button
                              testID="wish-export-default"
                              label="导出到本机数据目录"
                              variant="secondary"
                              onPress={exportCurrent}
                            />
                            <Button
                              testID="wish-export-picker"
                              label="选择其他目录…"
                              variant="secondary"
                              onPress={exportPicker}
                            />
                            <Button
                              testID="wish-export-cancel"
                              label="取消"
                              variant="secondary"
                              onPress={() => exportOpen.set(false)}
                            />
                          </View>
                        </Card>
                      </If>
                      <If when={message()}>
                        {(notice) => (
                          <AlertBanner
                            testID="wish-notice"
                            tone={noticeTone(notice().tone)}
                            message={notice().message}
                          />
                        )}
                      </If>
                    </View>

                    <View
                      testID="wish-import-panel"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        padding: SPACE_3,
                        borderRadius: RADIUS_CONTROL,
                        borderWidth: 1,
                        borderColor: p().border,
                        backgroundColor: p().card,
                        gap: SPACE_2,
                        display: importOpen() ? "flex" : "none",
                      }}
                    >
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "600",
                          color: p().ink,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        导入 UIGF
                      </Text>
                      <Input
                        testID="uigf-file"
                        accessibilityLabel="UIGF 文件路径"
                        placeholder="选择或输入 UIGF 文件路径"
                        value={importInput()}
                        onChange={({ value }) => onImportInputChange(value)}
                        style={{
                          width: 360,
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
                      <View
                        style={{
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "center",
                          gap: SPACE_2,
                        }}
                      >
                        <Button
                          testID="wish-import-browse"
                          label="UIGF"
                          variant="secondary"
                          onPress={browseImportFile}
                        />
                        <Button
                          testID="wish-import-start"
                          label="开始导入"
                          variant="secondary"
                          onPress={startImportFromInput}
                        />
                        <Button
                          testID="wish-import-panel-cancel"
                          label="取消"
                          variant="secondary"
                          onPress={closeImportPanel}
                        />
                      </View>
                    </View>

                    <If when={snap().activeUid === null}>
                      <View
                        testID="wishes-empty-state"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          padding: SPACE_4,
                          gap: SPACE_3,
                          alignItems: "flex-start",
                          borderRadius: RADIUS_CONTROL,
                          borderWidth: 1,
                          borderColor: p().border,
                          backgroundColor: p().card,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: CARD_HEADING,
                            fontWeight: "600",
                            color: p().ink,
                          }}
                        >
                          尚未选择游戏 UID
                        </Text>
                        <Button
                          testID="wish-open-account"
                          label="前往账号管理"
                          variant="primary"
                          onPress={openAccount}
                        />
                      </View>
                    </If>

                    <If when={snap().activeUid !== null && !snap().hasRecords}>
                      <View
                        testID="wishes-empty-state"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          padding: SPACE_4,
                          gap: SPACE_3,
                          alignItems: "flex-start",
                          borderRadius: RADIUS_CONTROL,
                          borderWidth: 1,
                          borderColor: p().border,
                          backgroundColor: p().card,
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
                          {`UID ${snap().activeUid ?? ""} 暂无祈愿记录`}
                        </Text>
                        <Button
                          testID="wish-import-empty-open"
                          label="导入 UIGF 记录"
                          variant="secondary"
                          onPress={() => importOpen.set(true)}
                        />
                      </View>
                    </If>

                    <If when={snap().overviewError}>
                      {(error) => (
                        <AlertBanner
                          testID="wish-overview-error"
                          tone="danger"
                          message={error()}
                        />
                      )}
                    </If>

                    <If when={snap().overview}>
                      {(overview) => (
                        <View
                          testID="wish-overview"
                          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                        >
                          <Text
                            style={{
                              width: "100%",
                              minWidth: 0,
                              fontSize: CARD_HEADING,
                              fontWeight: "600",
                              color: p().ink,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {`UID ${overview().uid} 的祈愿统计 · 共 ${overview().total} 抽`}
                          </Text>
                          <View
                            testID="wish-overview-grid"
                            style={{
                              width: "100%",
                              minWidth: 0,
                              display: "grid",
                              gridTemplateColumns: `repeat(${columns()}, minmax(0, 1fr))`,
                              gap: SPACE_3,
                            }}
                          >
                            <Each
                              of={overview().pools}
                              key={(pool) => pool.key}
                            >
                              {(pool) => (
                                <PoolCardView
                                  pool={pool}
                                  rarity={() =>
                                    cardRarity()[pool().key] ?? "five"
                                  }
                                  onRarityChange={(rarity) =>
                                    setPoolRarity(pool().key, rarity)
                                  }
                                  statsOpen={() => statsOpen()[pool().key] === true}
                                  onToggleStats={() => toggleStats(pool().key)}
                                  onOpenTarget={openEncyclopediaTarget}
                                />
                              )}
                            </Each>
                          </View>
                        </View>
                      )}
                    </If>

                    <If when={snap().hasRecords}>
                      <Card
                        testID="wish-detail-card"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          padding: SPACE_4,
                          gap: SPACE_2,
                          alignItems: "stretch",
                        }}
                      >
                        <DisclosureSection
                          toggleTestID="wish-detail-toggle"
                          contentTestID="wish-detail-content"
                          title={`UID ${snap().activeUid ?? ""} 的抽卡明细`}
                          summary={`共 ${snap().totalRecords} 条`}
                          open={detailOpen}
                          onToggle={() =>
                            detailOpen.update((open) => !open)
                          }
                        >
                          <View
                            style={{
                              width: "100%",
                              minWidth: 0,
                              gap: SPACE_1,
                              alignItems: "flex-start",
                            }}
                          >
                            <Text style={{ fontSize: META, color: p().mutedInk }}>
                              卡池
                            </Text>
                            <View
                              style={{
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_2,
                              }}
                            >
                              <FilterChip
                                testID="wish-filter-pool-all"
                                label={`全部卡池 · ${snap().totalRecords} 抽`}
                                selected={poolFilter() === null}
                                onPress={() => setPoolFilter(null)}
                              />
                              <Each
                                of={snap().poolCounts}
                                key={(pool) => pool.key}
                              >
                                {(pool) => (
                                  <FilterChip
                                    testID={pool().testId}
                                    label={`${pool().label} · ${pool().count} 抽`}
                                    selected={poolFilter() === pool().key}
                                    onPress={() => setPoolFilter(pool().key)}
                                  />
                                )}
                              </Each>
                            </View>
                            <Text style={{ fontSize: META, color: p().mutedInk }}>
                              星级
                            </Text>
                            <View
                              style={{
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_2,
                              }}
                            >
                              <FilterChip
                                testID="wish-filter-rarity-all"
                                label="全部星级"
                                selected={rarityFilter() === null}
                                onPress={() => setRarityFilter(null)}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-5"
                                label="5 星"
                                selected={rarityFilter() === "5"}
                                onPress={() => setRarityFilter("5")}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-4"
                                label="4 星"
                                selected={rarityFilter() === "4"}
                                onPress={() => setRarityFilter("4")}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-3"
                                label="3 星"
                                selected={rarityFilter() === "3"}
                                onPress={() => setRarityFilter("3")}
                              />
                            </View>
                            <Text style={{ fontSize: META, color: p().mutedInk }}>
                              物品类型
                            </Text>
                            <View
                              style={{
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_2,
                              }}
                            >
                              <FilterChip
                                testID="wish-filter-kind-all"
                                label="全部类型"
                                selected={kindFilter() === null}
                                onPress={() => setKindFilter(null)}
                              />
                              <FilterChip
                                testID="wish-filter-kind-character"
                                label="角色"
                                selected={kindFilter() === "character"}
                                onPress={() => setKindFilter("character")}
                              />
                              <FilterChip
                                testID="wish-filter-kind-weapon"
                                label="武器"
                                selected={kindFilter() === "weapon"}
                                onPress={() => setKindFilter("weapon")}
                              />
                            </View>
                            <Input
                              testID="wish-search"
                              accessibilityLabel="筛选抽卡明细"
                              placeholder="按名称、物品 ID 或记录 ID 搜索"
                              value={query()}
                              onChange={({ value }) => setQuery(value)}
                              style={{
                                width: 320,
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
                            <If when={hasFilters()}>
                              <Button
                                testID="wish-filter-clear"
                                label="清空筛选"
                                variant="secondary"
                                onPress={clearFilters}
                              />
                            </If>
                          </View>

                          <If when={detailData()}>
                            {(data) => (
                              <View
                                style={{
                                  width: "100%",
                                  minWidth: 0,
                                  gap: SPACE_2,
                                }}
                              >
                                <If when={!data().ok}>
                                  <AlertBanner
                                    testID="wish-detail-error"
                                    tone="danger"
                                    message={data().error ?? "无法读取祈愿明细"}
                                  />
                                </If>
                                <If
                                  when={
                                    data().ok &&
                                    data().total === 0
                                  }
                                >
                                  <View
                                    testID="wish-detail-empty"
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                      padding: SPACE_4,
                                      gap: SPACE_3,
                                      alignItems: "flex-start",
                                      borderRadius: RADIUS_CONTROL,
                                      borderWidth: 1,
                                      borderColor: p().border,
                                      backgroundColor: p().card,
                                    }}
                                  >
                                    <Text
                                      style={{
                                        fontSize: CARD_HEADING,
                                        fontWeight: "600",
                                        color: p().ink,
                                      }}
                                    >
                                      当前筛选条件下没有匹配的祈愿记录
                                    </Text>
                                    <Button
                                      testID="wish-detail-clear"
                                      label="清除筛选"
                                      variant="secondary"
                                      onPress={clearFilters}
                                    />
                                  </View>
                                </If>
                                <If when={data().ok && data().total > 0}>
                                  <Text
                                    style={{
                                      fontSize: CONTROL,
                                      color: p().ink,
                                      fontVariant: ["tabular-nums"],
                                    }}
                                  >
                                    {`共 ${data().total} 条 · 第 ${data().page + 1}/${data().pageCount} 页 · 时间 UTC+8`}
                                  </Text>
                                  <Scroll
                                    testID="wish-detail-scroll"
                                    horizontal
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                    }}
                                  >
                                    <View
                                      testID="wish-detail-table"
                                      style={{
                                        width: "100%",
                                        minWidth: DETAIL_TABLE_MIN_WIDTH,
                                        gap: SPACE_1,
                                      }}
                                    >
                                      <View
                                        style={{
                                          width: "100%",
                                          height: 36,
                                          flexDirection: "row",
                                          alignItems: "center",
                                          gap: SPACE_2,
                                          paddingHorizontal: SPACE_2,
                                          borderRadius: RADIUS_CONTROL,
                                          borderWidth: 1,
                                          borderColor: p().border,
                                          backgroundColor: p().tableHeader,
                                        }}
                                      >
                                        <Text
                                          style={{
                                            flex: 1,
                                            minWidth: DETAIL_ITEM_MIN_WIDTH,
                                            fontSize: META,
                                            fontWeight: "600",
                                            color: p().mutedInk,
                                          }}
                                        >
                                          物品
                                        </Text>
                                        <Text
                                          style={{
                                            width: DETAIL_KIND_WIDTH,
                                            flexShrink: 0,
                                            fontSize: META,
                                            fontWeight: "600",
                                            color: p().mutedInk,
                                          }}
                                        >
                                          类型
                                        </Text>
                                        <Text
                                          style={{
                                            width: DETAIL_RARITY_WIDTH,
                                            flexShrink: 0,
                                            fontSize: META,
                                            fontWeight: "600",
                                            color: p().mutedInk,
                                          }}
                                        >
                                          星级
                                        </Text>
                                        <Text
                                          style={{
                                            width: DETAIL_WATERMARK_WIDTH,
                                            flexShrink: 0,
                                            fontSize: META,
                                            fontWeight: "600",
                                            color: p().mutedInk,
                                          }}
                                        >
                                          当次水位
                                        </Text>
                                        <Text
                                          style={{
                                            width: DETAIL_TIME_WIDTH,
                                            flexShrink: 0,
                                            fontSize: META,
                                            fontWeight: "600",
                                            color: p().mutedInk,
                                          }}
                                        >
                                          祈愿时间
                                        </Text>
                                      </View>
                                      <List
                                        testID="wish-detail-list"
                                        each={data().rows}
                                        keyExtractor={(row) => row.id}
                                        estimatedItemSize={36}
                                        style={{
                                          width: "100%",
                                          height: DETAIL_LIST_HEIGHT,
                                        }}
                                        separator={
                                          <View style={{ height: SPACE_1 }} />
                                        }
                                      >
                                        {(row) => (
                                          <DetailRowView
                                            row={row}
                                            onOpenTarget={openEncyclopediaTarget}
                                          />
                                        )}
                                      </List>
                                    </View>
                                  </Scroll>
                                  <View
                                    testID="wish-detail-pager"
                                    style={{
                                      flexDirection: "row",
                                      flexWrap: "wrap",
                                      alignItems: "center",
                                      gap: SPACE_2,
                                    }}
                                  >
                                    <If when={data().page > 0}>
                                      <Button
                                        testID="wish-detail-prev"
                                        label="上一页"
                                        variant="secondary"
                                        onPress={() => page.set(data().page - 1)}
                                      />
                                    </If>
                                    <If
                                      when={
                                        data().page + 1 < data().pageCount
                                      }
                                    >
                                      <Button
                                        testID="wish-detail-next"
                                        label="下一页"
                                        variant="secondary"
                                        onPress={() => page.set(data().page + 1)}
                                      />
                                    </If>
                                  </View>
                                </If>
                              </View>
                            )}
                          </If>
                        </DisclosureSection>
                      </Card>
                    </If>
                  </View>
                </If>
              </View>
            )}
          </If>
        </View>
      </View>

      <ConfirmDialog
        testID="wish-import-dialog"
        cardTestID="wish-import-card"
        open={pending() !== null}
        title="选择 UIGF 导入归属"
        cancelLabel="取消导入"
        confirmLabel="备份并导入"
        confirmDisabled={pending()?.plan.hasChanges !== true}
        width={560}
        onCancel={cancelPendingImport}
        onConfirm={confirmPendingImport}
      >
        <If when={pending()}>
          {(view) => (
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                {`来源文件：${view().sourcePath}`}
              </Text>
              <If when={view().skipped.length > 0}>
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  {`已跳过其他游戏数据：${view().skipped.join("、")}`}
                </Text>
              </If>
              <Text
                style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
              >
                原神记录组
              </Text>
              <View
                style={{
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <Each of={view().groups} key={(group) => group.index}>
                  {(group) => (
                    <If
                      when={group().selected}
                      else={
                        <Button
                          label={group().label}
                          variant="secondary"
                          onPress={() => selectPendingGroup(group().index)}
                        />
                      }
                    >
                      <View style={{ paddingHorizontal: SPACE_1 }}>
                        <Text style={{ fontSize: BODY, color: p().ink }}>
                          {`已选${group().label}`}
                        </Text>
                      </View>
                    </If>
                  )}
                </Each>
              </View>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {view().timezoneLabel}
              </Text>
              <Text
                style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
              >
                目标游戏 UID
              </Text>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <Text
                  style={{
                    fontSize: BODY,
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {view().targetText}
                </Text>
                <If when={view().targetMode === "needs-space" || view().targetMode === "no-spaces"}>
                  <Button
                    label="前往账号管理"
                    variant="secondary"
                    onPress={openAccountFromImport}
                  />
                </If>
                <If when={view().targetMode === "choose"}>
                  <View
                    style={{
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <Each
                      of={view().targetOptions}
                      key={(option) => option.uid}
                    >
                      {(option) => (
                        <If
                          when={option().selected}
                          else={
                            <Button
                              label={`导入至 UID ${option().uid}`}
                              variant="secondary"
                              onPress={() => selectPendingTarget(option().uid)}
                            />
                          }
                        >
                          <Text
                            style={{
                              fontSize: CONTROL,
                              color: p().ink,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {`已选目标 UID ${option().uid}`}
                          </Text>
                        </If>
                      )}
                    </Each>
                  </View>
                </If>
              </View>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                <If when={view().plan.note}>
                  {(note) => (
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      {note()}
                    </Text>
                  )}
                </If>
                <If when={view().plan.error}>
                  {(error) => <AlertBanner tone="danger" message={error()} />}
                </If>
                <If when={view().plan.summary}>
                  {(summary) => (
                    <Text
                      style={{
                        fontSize: CONTROL,
                        color: p().ink,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {summary()}
                    </Text>
                  )}
                </If>
                <If when={view().plan.conflicts}>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    冲突记录将跳过，已保存记录会保留
                  </Text>
                </If>
                <If when={view().plan.hasTarget && !view().plan.hasChanges}>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    没有可导入的新增记录
                  </Text>
                </If>
                <Text
                  style={{
                    width: "100%",
                    minWidth: 0,
                    fontSize: BODY,
                    color: p().mutedInk,
                  }}
                >
                  确认后将先备份目标 UID 的现有祈愿记录，再写入新增记录。
                </Text>
              </View>
            </View>
          )}
        </If>
      </ConfirmDialog>
    </Scroll>
  );
}
