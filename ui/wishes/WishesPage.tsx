//! TSX wishes page: 4-column reorderable pool overview, fixed-height record
//! lists, persistent full-width detail table, UIGF import/export and sync
//! repair flows.

import type { AnimatedValue, JSX, PanResponderGestureState, ViewRef, ViewStyle } from "nsh";
import {
  PanResponder,
  Scroll,
  Text,
  View,
  computed,
  createAnimatedValue,
  effect,
  reduceMotion,
  signal,
} from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  DataTable,
  DragHandle,
  EmptyState,
  FilterChip,
  FormRow,
  Icon,
  ICON_SMALL,
  Pagination,
  PageHeader,
  PillBadge,
  Popover,
  ProgressBar,
  PropertyRow,
  RarityBadge,
  RarityIcon,
  SegmentedControl,
  StepIndicator,
  SubtleCell,
  TextInput,
  focusRing,
  type DataTableColumn,
} from "../design/components";
import {
  ICON_CHEVRON_RIGHT,
  ICON_MORE,
  ICON_PACKAGE,
  ICON_SEARCH,
  ICON_SWORD,
  ICON_USER,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  HAIRLINE,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
  WISHES_SEARCH_WIDTH,
  WISHES_TOOLBAR_GAP,
  WISHES_TOOLBAR_SEPARATOR_HEIGHT,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";
import { SPRING_DISCLOSURE, SPRING_DRAG_SETTLE } from "../design/motion";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import { pushNotification } from "../shell/notifications";
import {
  cancelImport,
  cancelWishSync,
  clearImport,
  clearWishes,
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
  setWishesPoolOrder,
  startImport,
  startWishSync,
  subscribeWishes,
  switchWishesUid,
  unsubscribeWishes,
} from "./bridge";
import type {
  BridgeNotice,
  DetailRow,
  ExportOutcome,
  ImportOutcome,
  LinkProjection,
  PendingImport,
  PendingSelection,
  PickFileResponse,
  PityProjection,
  PoolCard,
  PoolKey,
  ProgressRecord,
  TierKey,
  WishesSnapshot,
  WishSyncOutcome,
  WishSyncProgress,
} from "./types";

const STAR = "\u2605";
const DEFAULT_POOL_ORDER: PoolKey[] = [
  "character",
  "weapon",
  "chronicled",
  "standard",
];
const POOL_ORDER_KEYS: readonly string[] = DEFAULT_POOL_ORDER;
const PROGRESS_VIEWPORT_HEIGHT = 468;
const PROGRESS_ROW_HEIGHT = 42;
const PROGRESS_ROW_GAP = 6;
const PROGRESS_ICON_SIZE = 32;
const PITY_LABEL_HEIGHT = 32;
const DETAIL_TABLE_MIN_WIDTH = 980;
const DETAIL_ICON_SIZE = 24;

const SYNC_STEPS = [
  { label: "定位缓存", testID: "wish-sync-step-cache" },
  { label: "拉取记录", testID: "wish-sync-step-fetch" },
  { label: "写入记录", testID: "wish-sync-step-write" },
] as const;

type CardRarity = "five" | "four";

interface SyncErrorState {
  code: string;
  message: string;
  cachedUid: string | null;
}

interface PageAlert {
  testID: string;
  tone: Tone;
  message: string;
  sync?: SyncErrorState;
}

interface PoolDragAnim {
  dragX: AnimatedValue;
  dragY: AnimatedValue;
  shiftX: AnimatedValue;
  shiftY: AnimatedValue;
}

interface PoolRect {
  x: number;
  y: number;
  width: number;
  height: number;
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

function rarityNumber(rarityKey: string): number {
  switch (rarityKey) {
    case "five":
      return 5;
    case "four":
      return 4;
    case "three":
      return 3;
    default:
      return 0;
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

function receiptTone(tone: string): Tone {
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

function normalizePoolOrder(order: readonly string[]): PoolKey[] {
  const result: PoolKey[] = [];
  for (const key of order) {
    if (
      POOL_ORDER_KEYS.includes(key) &&
      !result.includes(key as PoolKey)
    ) {
      result.push(key as PoolKey);
    }
  }
  for (const key of DEFAULT_POOL_ORDER) {
    if (!result.includes(key)) result.push(key);
  }
  return result;
}

function reorderPool(
  order: readonly PoolKey[],
  from: number,
  to: number,
): PoolKey[] {
  const next = [...order];
  if (from < 0 || from >= next.length) return next;
  const clampedTo = Math.max(0, Math.min(next.length - 1, to));
  const [moved] = next.splice(from, 1);
  next.splice(clampedTo, 0, moved);
  return next;
}

function guaranteeInline(state: string): string {
  switch (state) {
    case "small":
      return "当前小保底";
    case "large":
      return "当前大保底";
    default:
      return "当前保底状态未知";
  }
}

function compactFourPity(short: string): string {
  return short.replaceAll(" / ", "/");
}

function menuRowStyle(): ViewStyle {
  return {
    width: "100%",
    minWidth: 0,
    minHeight: 32,
    paddingHorizontal: SPACE_2,
    paddingVertical: SPACE_1,
    borderRadius: RADIUS_INNER,
    backgroundColor: "transparent",
    flexDirection: "row",
    alignItems: "center",
  };
}

function WishIcon(props: {
  iconTestID: string;
  imageTestID: string;
  placeholderTestID: string;
  target: LinkProjection | null;
  kind: string;
  rarity: number;
  accessibilityLabel?: string;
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
    <RarityIcon
      rarity={props.rarity}
      size={size}
      src={displayed()}
      placeholder={kindIcon(props.kind)}
      testID={props.iconTestID}
      imageTestID={props.imageTestID}
      placeholderTestID={props.placeholderTestID}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

function PityBar(props: {
  poolKey: string;
  pity: () => PityProjection;
  fourShort: () => string;
  showFourNote: () => boolean;
}) {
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
          <Text style={{ fontSize: BODY, fontWeight: "500", color: p().ink }}>已垫</Text>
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
      <View
        style={{
          width: "100%",
          minWidth: 0,
          height: PITY_LABEL_HEIGHT,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            numberOfLines: 2,
            textOverflow: "ellipsis",
          }}
        >
          {props.pity().label}
        </Text>
        <If when={props.showFourNote()}>
          <Text
            testID={`wish-pool-${props.poolKey}-four-note`}
            style={{
              flexShrink: 0,
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`4${STAR} ${compactFourPity(props.fourShort())}`}
          </Text>
        </If>
      </View>
    </View>
  );
}

function ProgressRow(props: {
  record: () => ProgressRecord;
  index: () => number;
  poolKey: string;
  rarity: number;
  onOpenTarget: (target: LinkProjection) => void;
}) {
  const hovered = signal(false);
  const rowStyle = (): ViewStyle => ({
    position: "relative",
    width: "100%",
    minWidth: 0,
    height: PROGRESS_ROW_HEIGHT,
    flexShrink: 0,
    borderRadius: RADIUS_CONTROL,
    overflow: "hidden",
    backgroundColor: p().progressTrack,
    cursor: props.record().target ? "pointer" : "default",
  });
  const content = (
    <>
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
          rarity={props.rarity}
          accessibilityLabel={`${props.record().name} · ${props.rarity} 星`}
          size={PROGRESS_ICON_SIZE}
        />
        <Text
          testID={`wish-progress-name-${props.poolKey}-${props.index()}`}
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
        <If when={props.record().upLabel}>
          {(label) => (
            <View style={{ flexShrink: 0 }}>
              <PillBadge
                testID={`wish-progress-up-${props.poolKey}-${props.index()}`}
                label={label()}
                tone={label() === "up!" ? "limited" : "offBanner"}
              />
            </View>
          )}
        </If>
        <Text
          testID={`wish-progress-draws-${props.poolKey}-${props.index()}`}
          style={{
            flexShrink: 0,
            fontSize: BODY,
            fontWeight: "600",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.record().drawsLabel}
        </Text>
        <If when={hovered() && props.record().target}>
          <View
            testID={`wish-progress-arrow-${props.poolKey}-${props.index()}`}
            style={{
              width: 16,
              height: 16,
              flexShrink: 0,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Icon markup={ICON_CHEVRON_RIGHT} color={p().navActiveInk} size={ICON_SMALL} />
          </View>
        </If>
      </View>
    </>
  );
  return (
    <If
      when={props.record().target}
      else={
        <View
          testID={`wish-progress-row-${props.poolKey}-${props.index()}`}
          style={rowStyle()}
        >
          {content}
        </View>
      }
    >
      {(target) => (
        <BaseButton
          testID={`wish-progress-row-${props.poolKey}-${props.index()}`}
          role="button"
          accessibilityLabel={`打开${props.record().name}游戏资料库`}
          onMouseEnter={() => hovered.set(true)}
          onMouseLeave={() => hovered.set(false)}
          onPress={() => props.onOpenTarget(target())}
          style={rowStyle()}
          hoverStyle={{ backgroundColor: p().progressTrack }}
          activeStyle={{ backgroundColor: p().progressTrack }}
          focusVisibleStyle={focusRing()}
        >
          {content}
        </BaseButton>
      )}
    </If>
  );
}

function ProgressEmpty(props: { rarity: () => CardRarity }) {
  return (
    <View
      style={{
        width: "100%",
        height: PROGRESS_VIEWPORT_HEIGHT,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <Text
        style={{
          fontSize: BODY,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`暂无 ${props.rarity() === "four" ? `4${STAR}` : `5${STAR}`} 记录`}
      </Text>
    </View>
  );
}

function StatsBlock(props: {
  pool: () => PoolCard;
  smallPitySlotTestID: string;
}) {
  const stats = () => props.pool().stats;
  return (
    <View
      testID={`${props.pool().cardTestId}-stats`}
      style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
    >
      <Text
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {stats().unknownLabel
          ? `${stats().dateRange} · 星级未知 ${stats().unknownLabel}`
          : stats().dateRange}
      </Text>
      <PropertyRow
        variant="compact"
        emphasis
        label={stats().averageTitle}
        value={stats().averageLabel}
      />
      <PropertyRow
        variant="compact"
        emphasis
        label="5 星 统计"
        value={stats().fiveLabel}
      />
      <PropertyRow
        variant="compact"
        emphasis
        label="4 星 统计"
        value={stats().fourLabel}
      />
      <PropertyRow
        variant="compact"
        emphasis
        label="3 星 统计"
        value={stats().threeLabel}
      />
      <View
        testID={props.smallPitySlotTestID}
        style={{
          width: "100%",
          minWidth: 0,
          height: 18,
          justifyContent: "center",
        }}
      >
        <If when={props.pool().key === "character"}>
          <Text
            testID={`${props.pool().cardTestId}-small-pity`}
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {`小保底不歪率 ${stats().smallPityRate ?? "—"} · ${guaranteeInline(stats().guaranteeState)}`}
          </Text>
        </If>
      </View>
    </View>
  );
}

function PoolCardView(props: {
  pool: () => PoolCard;
  rarity: () => CardRarity;
  onRarityChange: (rarity: CardRarity) => void;
  onSelectPool: (key: PoolKey) => void;
  highlighted: () => boolean;
  dragging: () => boolean;
  dragAnim: PoolDragAnim;
  onPanStart: (key: PoolKey) => void;
  onPanMove: (key: PoolKey, dx: number, dy: number) => void;
  onPanEnd: (
    key: PoolKey,
    tx: number,
    ty: number,
    vx: number,
    vy: number,
    cancelled: boolean,
  ) => void;
  onCardLayout: (key: PoolKey, rect: PoolRect) => void;
  onShiftPool: (key: PoolKey, delta: number) => void;
  gripRef: (key: PoolKey, node: ViewRef | null) => void;
  onOpenTarget: (target: LinkProjection) => void;
}) {
  const records = () =>
    props.rarity() === "four" ? props.pool().fourRecords : props.pool().fiveRecords;
  const pity = () =>
    props.rarity() === "four" ? props.pool().pity.four : props.pool().pity.five;
  const panResponder = PanResponder.create({
    onStartShouldSetPanResponder: () => false,
    onMoveShouldSetPanResponder: (
      _event,
      gesture: PanResponderGestureState,
    ) => Math.abs(gesture.dx) > 4 || Math.abs(gesture.dy) > 4,
    onPanResponderTerminationRequest: () => false,
    onShouldBlockNativeResponder: () => false,
    onPanResponderMove: (_event, gesture: PanResponderGestureState) => {
      props.onPanMove(props.pool().key, gesture.dx, gesture.dy);
    },
  });
  return (
    <Card
      testID={props.pool().cardTestId}
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "stretch",
        padding: SPACE_4,
        gap: SPACE_2,
        translate: [
          props.dragAnim.dragX.add(props.dragAnim.shiftX),
          props.dragAnim.dragY.add(props.dragAnim.shiftY),
        ],
        zIndex: props.dragging() ? 20 : undefined,
        borderColor:
          props.highlighted() || props.dragging() ? p().accent : p().border,
      }}
      onLayout={(event) =>
        props.onCardLayout(props.pool().key, {
          x: event.bounds.origin.x,
          y: event.bounds.origin.y,
          width: event.bounds.size.width,
          height: event.bounds.size.height,
        })
      }
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          height: 24,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <View
          {...panResponder.panHandlers}
          pan={{ x: props.dragAnim.dragX, y: props.dragAnim.dragY }}
          onPanStart={() => props.onPanStart(props.pool().key)}
          onPanEnd={(event) =>
            props.onPanEnd(
              props.pool().key,
              event.translation.x,
              event.translation.y,
              event.velocity.x,
              event.velocity.y,
              event.cancelled,
            )
          }
          style={{ width: 20, height: 24, flexShrink: 0 }}
        >
          <DragHandle
            testID={`${props.pool().cardTestId}-grip`}
            label={`调整${props.pool().label}顺序`}
            controlRef={(node) => props.gripRef(props.pool().key, node)}
            onKeyDown={(event) => {
              if (event.key === "ArrowLeft") props.onShiftPool(props.pool().key, -1);
              else if (event.key === "ArrowRight") props.onShiftPool(props.pool().key, 1);
            }}
          />
        </View>
        <BaseButton
          testID={`${props.pool().cardTestId}-title`}
          role="button"
          accessibilityLabel={`查看${props.pool().label}抽卡明细`}
          onPress={() => props.onSelectPool(props.pool().key)}
          style={{
            flex: 1,
            minWidth: 0,
            minHeight: 24,
            paddingHorizontal: 0,
            paddingVertical: 0,
            borderRadius: RADIUS_INNER,
            backgroundColor: "transparent",
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "flex-start",
          }}
          hoverStyle={{ backgroundColor: p().cardHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text
            style={{
              fontSize: CARD_HEADING,
              fontWeight: "600",
              color: p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {props.pool().label}
          </Text>
        </BaseButton>
        <Text
          style={{
            flexShrink: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`${props.pool().total} 抽`}
        </Text>
      </View>
      <SegmentedControl
        label="星级切换"
        fullWidth
        value={props.rarity()}
        options={[
          { value: "five", label: `5${STAR}`, testID: props.pool().fiveToggleTestId },
          { value: "four", label: `4${STAR}`, testID: props.pool().fourToggleTestId },
        ]}
        onChange={(value) => props.onRarityChange(value as CardRarity)}
      />
      <PityBar
        poolKey={props.pool().key}
        pity={pity}
        fourShort={() => props.pool().pity.four.short}
        showFourNote={() => props.rarity() === "five"}
      />
      <If
        when={records().length > 0}
        else={
          <View testID={props.pool().progressTestId} style={{ width: "100%", minWidth: 0 }}>
            <ProgressEmpty rarity={props.rarity} />
          </View>
        }
      >
        <Scroll
          testID={props.pool().progressTestId}
          style={{
            width: "100%",
            height: PROGRESS_VIEWPORT_HEIGHT,
            flexShrink: 0,
          }}
          contentStyle={{ gap: PROGRESS_ROW_GAP }}
        >
          <View
            testID={`${props.pool().progressTestId}-list`}
            style={{
              width: "100%",
              minWidth: 0,
              gap: PROGRESS_ROW_GAP,
              paddingRight: SPACE_1,
            }}
          >
            <Each of={records()} key="index">
              {(record, index) => (
                <ProgressRow
                  record={record}
                  index={index}
                  poolKey={props.pool().key}
                  rarity={props.rarity() === "four" ? 4 : 5}
                  onOpenTarget={props.onOpenTarget}
                />
              )}
            </Each>
          </View>
        </Scroll>
      </If>
      <StatsBlock
        pool={props.pool}
        smallPitySlotTestID={`${props.pool().cardTestId}-small-pity-slot`}
      />
    </Card>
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
  const query = signal("");
  const page = signal(0);
  const selectedRow = signal<string | null>(null);
  const poolOrder = signal<PoolKey[]>([...DEFAULT_POOL_ORDER]);
  const draggingPool = signal<PoolKey | null>(null);
  const overviewWidth = signal(0);
  const cardRects = new Map<PoolKey, PoolRect>();
  const dragAnims = new Map<PoolKey, PoolDragAnim>();
  for (const key of DEFAULT_POOL_ORDER) {
    dragAnims.set(key, {
      dragX: createAnimatedValue(0),
      dragY: createAnimatedValue(0),
      shiftX: createAnimatedValue(0),
      shiftY: createAnimatedValue(0),
    });
  }
  const shiftTargets = new Map<PoolKey, { x: number; y: number }>();
  let dragStartOrder: PoolKey[] = [...DEFAULT_POOL_ORDER];
  let dragStartIndex = 0;
  let dragTargetIndex = 0;
  let dragSettlement = 0;
  const cardRarity = signal<Record<string, CardRarity>>({
    standard: "five",
    character: "five",
    weapon: "five",
    chronicled: "five",
  });
  const message = signal<BridgeNotice | null>(null);
  const syncError = signal<SyncErrorState | null>(null);
  const importOpen = signal(false);
  const importInput = signal("");
  const pending = signal<PendingImport | null>(null);
  const exportOpen = signal(false);
  const exportTrigger = signal<ViewRef | null>(null);
  const exportFirst = signal<ViewRef | null>(null);
  const moreOpen = signal(false);
  const moreTrigger = signal<ViewRef | null>(null);
  const moreFirst = signal<ViewRef | null>(null);
  const clearOpen = signal(false);
  const importTrigger = signal<ViewRef | null>(null);
  const importStartRef = signal<ViewRef | null>(null);
  const syncPending = signal(false);
  const groupRefs = new Map<number, ViewRef | null>();
  const targetRefs = new Map<string, ViewRef | null>();
  const gripRefs = new Map<PoolKey, ViewRef | null>();
  let importFocusPending = false;
  let exportFocusPending = false;
  let moreFocusPending = false;
  let pendingGripFocus: PoolKey | null = null;
  let pendingFocus:
    | { kind: "group"; index: number }
    | { kind: "target"; uid: string }
    | null = null;
  let lastDataKey = "";
  let lastUid: string | null | undefined = undefined;

  const resetPoolDragVisuals = () => {
    for (const anim of dragAnims.values()) {
      anim.dragX.set(0);
      anim.dragY.set(0);
      anim.shiftX.set(0);
      anim.shiftY.set(0);
    }
    shiftTargets.clear();
  };

  const pushReceipt = (
    title: string,
    notice: BridgeNotice,
    testID: string,
  ) => {
    pushNotification({
      tone: receiptTone(notice.tone),
      title,
      message: notice.message,
      source: "wishes",
      testID,
    });
  };

  const reportNotice = (
    title: string,
    notice: BridgeNotice,
    testID: string,
    inline = true,
  ) => {
    pushReceipt(title, notice, testID);
    const tone = receiptTone(notice.tone);
    if (inline && (tone === "danger" || tone === "warning")) {
      message.set(notice);
    }
  };

  const refreshSnapshot = () => {
    getWishesSnapshot()
      .then((next) => applySnapshot(next))
      .catch(() => {});
  };

  const clearPendingState = () => {
    pendingFocus = null;
    pending.set(null);
    clearImport();
  };

  const applySnapshot = (next: WishesSnapshot) => {
    const key = `${next.activeUid ?? ""}|${next.dataRevision}`;
    const dataChanged = key !== lastDataKey;
    const uidChanged = lastUid !== next.activeUid;
    snapshot.set(next);
    if (dataChanged || uidChanged || poolOrder().length === 0) {
      poolOrder.set(normalizePoolOrder(next.poolOrder ?? []));
    }
    if (!dataChanged && !uidChanged) return;
    lastDataKey = key;
    lastUid = next.activeUid;
    poolFilter.set(null);
    rarityFilter.set(null);
    query.set("");
    page.set(0);
    selectedRow.set(null);
    dragSettlement += 1;
    draggingPool.set(null);
    resetPoolDragVisuals();
    cardRarity.set({
      standard: "five",
      character: "five",
      weapon: "five",
      chronicled: "five",
    });
    exportOpen.set(false);
    moreOpen.set(false);
    clearOpen.set(false);
    importOpen.set(false);
    importInput.set("");
    if (uidChanged) {
      message.set(null);
      syncError.set(null);
    }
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

  effect(() => {
    if (!importOpen() || !importFocusPending) return;
    importFocusPending = false;
    pendingFocus = null;
  });

  effect(() => {
    if (!exportOpen()) return;
    const first = exportFirst();
    if (first && exportFocusPending) {
      exportFocusPending = false;
      first.focus();
    }
  });

  effect(() => {
    if (!moreOpen()) return;
    const first = moreFirst();
    if (first && moreFocusPending) {
      moreFocusPending = false;
      first.focus();
    }
  });

  effect(() => {
    const view = pending();
    const request = pendingFocus;
    pendingFocus = null;
    if (!view || !request) return;
    if (request.kind === "group") {
      groupRefs.get(request.index)?.focus();
    } else {
      targetRefs.get(request.uid)?.focus();
    }
  });

  effect(() => {
    const order = poolOrder();
    const key = pendingGripFocus;
    if (!key || !order.includes(key)) return;
    pendingGripFocus = null;
    gripRefs.get(key)?.focus();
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
  const syncStep = computed(() => {
    const state = syncState();
    return state?.stage === "fetching" ? 1 : 0;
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
    selectedRow.set(null);
  };
  const setRarityFilter = (next: string | null) => {
    rarityFilter.set(next);
    page.set(0);
    selectedRow.set(null);
  };
  const setQuery = (next: string) => {
    query.set(next);
    page.set(0);
    selectedRow.set(null);
  };
  const hasFilters = computed(
    () =>
      poolFilter() !== null ||
      rarityFilter() !== null ||
      query().trim().length > 0,
  );
  const clearFilters = () => {
    poolFilter.set(null);
    rarityFilter.set(null);
    query.set("");
    page.set(0);
    selectedRow.set(null);
  };

  const detailData = computed(() => {
    const snap = snapshot();
    if (!snap || !snap.hasRecords) return null;
    return detailWishes({
      pool: poolFilter(),
      rarity: rarityFilter(),
      query: query(),
      page: page(),
    });
  });

  const alertView = computed<PageAlert | null>(() => {
    const snap = snapshot();
    if (!snap) return null;
    if (snap.error) {
      return { testID: "wish-error", tone: "danger", message: snap.error };
    }
    if (snap.overviewError) {
      return { testID: "wish-overview-error", tone: "danger", message: snap.overviewError };
    }
    const err = syncError();
    if (err) {
      return {
        testID: "wish-sync-error",
        tone: "danger",
        message: err.message,
        sync: err,
      };
    }
    const notice = message();
    if (notice && (notice.tone === "danger" || notice.tone === "warning")) {
      return {
        testID: "wish-notice",
        tone: receiptTone(notice.tone),
        message: notice.message,
      };
    }
    const data = detailData();
    if (data && !data.ok) {
      return {
        testID: "wish-detail-error",
        tone: "danger",
        message: data.error ?? "无法读取祈愿明细",
      };
    }
    return null;
  });

  const orderedPools = computed((): PoolCard[] => {
    const overview = snapshot()?.overview;
    if (!overview) return [];
    const order = poolOrder();
    const rank = (key: string) => {
      const index = order.indexOf(key as PoolKey);
      return index < 0 ? POOL_ORDER_KEYS.length : index;
    };
    return [...overview.pools].sort((left, right) => rank(left.key) - rank(right.key));
  });

  const orderedPoolCounts = computed(() => {
    const counts = snapshot()?.poolCounts ?? [];
    const order = poolOrder();
    const rank = (key: string) => {
      if (key === "beginner") return POOL_ORDER_KEYS.length + 1;
      const index = order.indexOf(key as PoolKey);
      return index < 0 ? POOL_ORDER_KEYS.length : index;
    };
    return [...counts].sort((left, right) => rank(left.key) - rank(right.key));
  });

  const headerMeta = computed(() => {
    const snap = snapshot();
    if (!snap?.activeUid) return "";
    const parts = [`UID ${snap.activeUid}`];
    if (snap.lastSync) parts.push(`上次同步 ${snap.lastSync}`);
    return parts.join(" · ");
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
    moreOpen.set(false);
    openUigfStandard()
      .then((ok) => {
        if (!ok) {
          const notice: BridgeNotice = {
            tone: "warning",
            message: "无法打开浏览器，请检查默认浏览器设置后重试。",
          };
          message.set(notice);
          pushReceipt("UIGF 规范", notice, "notification-wish-standard");
        }
      })
      .catch(() => {});
  };

  const movePoolOrder = (nextOrder: PoolKey[], focusKey?: PoolKey) => {
    const normalized = normalizePoolOrder(nextOrder);
    if (focusKey) pendingGripFocus = focusKey;
    dragSettlement += 1;
    draggingPool.set(null);
    resetPoolDragVisuals();
    poolOrder.set(normalized);
    message.set(null);
    setWishesPoolOrder(normalized)
      .then((result) => {
        if (result.snapshot) applySnapshot(result.snapshot);
        if (result.notice) {
          reportNotice("卡池排序", result.notice, "notification-wish-order");
        }
        if (!result.ok) refreshSnapshot();
      })
      .catch(() => {
        refreshSnapshot();
        message.set({ tone: "danger", message: "保存卡池顺序失败，请稍后重试" });
      });
  };

  const resetPoolOrder = () => {
    moreOpen.set(false);
    movePoolOrder([...DEFAULT_POOL_ORDER]);
  };

  const shiftPool = (key: PoolKey, delta: number) => {
    const current = normalizePoolOrder(poolOrder());
    const index = current.indexOf(key);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= current.length) return;
    const next = reorderPool(current, index, target);
    movePoolOrder(next, key);
  };

  const startPoolDrag = (key: PoolKey) => {
    if (draggingPool() !== null) return;
    const order = normalizePoolOrder(poolOrder());
    const index = order.indexOf(key);
    if (index < 0) return;
    dragStartOrder = order;
    dragStartIndex = index;
    dragTargetIndex = index;
    dragSettlement += 1;
    resetPoolDragVisuals();
    draggingPool.set(key);
  };

  const updatePoolDrag = (key: PoolKey, dx: number, dy: number) => {
    if (draggingPool() !== key) return;
    const order = dragStartOrder;
    const rects = order.map((poolKey) => cardRects.get(poolKey));
    const sourceRect = rects[dragStartIndex];
    if (!sourceRect) return;
    const centerX = sourceRect.x + sourceRect.width / 2 + dx;
    const centerY = sourceRect.y + sourceRect.height / 2 + dy;
    let target = dragStartIndex;
    let best = Infinity;
    for (let index = 0; index < rects.length; index += 1) {
      const rect = rects[index];
      if (!rect) continue;
      const rx = rect.x + rect.width / 2;
      const ry = rect.y + rect.height / 2;
      const distance = (rx - centerX) ** 2 + (ry - centerY) ** 2;
      if (distance < best) {
        best = distance;
        target = index;
      }
    }
    if (target === dragTargetIndex) return;
    dragTargetIndex = target;
    const nextOrder = reorderPool(order, dragStartIndex, target);
    for (const sibling of order) {
      if (sibling === key) continue;
      const fromIndex = order.indexOf(sibling);
      const toIndex = nextOrder.indexOf(sibling);
      const fromRect = rects[fromIndex];
      const toRect = rects[toIndex];
      const anim = dragAnims.get(sibling);
      if (!fromRect || !toRect || !anim) continue;
      const tx = toRect.x - fromRect.x;
      const ty = toRect.y - fromRect.y;
      const previous = shiftTargets.get(sibling);
      if (previous && Math.abs(previous.x - tx) < 0.5 && Math.abs(previous.y - ty) < 0.5) {
        continue;
      }
      shiftTargets.set(sibling, { x: tx, y: ty });
      if (reduceMotion()) {
        anim.shiftX.set(tx);
        anim.shiftY.set(ty);
      } else {
        void anim.shiftX.spring(tx, { ...SPRING_DISCLOSURE, velocity: 0 });
        void anim.shiftY.spring(ty, { ...SPRING_DISCLOSURE, velocity: 0 });
      }
    }
  };

  const finishPoolDrag = (
    key: PoolKey,
    _tx: number,
    _ty: number,
    vx: number,
    vy: number,
    cancelled: boolean,
  ) => {
    if (draggingPool() !== key) return;
    const order = dragStartOrder;
    const rects = order.map((poolKey) => cardRects.get(poolKey));
    const targetIndex = cancelled ? dragStartIndex : dragTargetIndex;
    const nextOrder = reorderPool(order, dragStartIndex, targetIndex);
    const token = ++dragSettlement;
    const promises: Promise<unknown>[] = [];
    const reduced = reduceMotion();
    const dragAnim = dragAnims.get(key);
    if (dragAnim) {
      const fromRect = rects[dragStartIndex];
      const toRect = rects[targetIndex];
      const targetX = fromRect && toRect ? toRect.x - fromRect.x : 0;
      const targetY = fromRect && toRect ? toRect.y - fromRect.y : 0;
      if (reduced) {
        dragAnim.dragX.set(targetX);
        dragAnim.dragY.set(targetY);
      } else {
        const clampVelocity = (value: number) =>
          Math.max(-1400, Math.min(1400, value));
        promises.push(
          dragAnim.dragX.spring(targetX, {
            ...SPRING_DRAG_SETTLE,
            velocity: clampVelocity(cancelled ? 0 : vx),
          }),
        );
        promises.push(
          dragAnim.dragY.spring(targetY, {
            ...SPRING_DRAG_SETTLE,
            velocity: clampVelocity(cancelled ? 0 : vy),
          }),
        );
      }
    }
    for (const sibling of order) {
      if (sibling === key) continue;
      const oldIndex = order.indexOf(sibling);
      const newIndex = nextOrder.indexOf(sibling);
      const fromRect = rects[oldIndex];
      const toRect = rects[newIndex];
      const anim = dragAnims.get(sibling);
      if (!fromRect || !toRect || !anim) continue;
      const targetX = toRect.x - fromRect.x;
      const targetY = toRect.y - fromRect.y;
      shiftTargets.set(sibling, { x: targetX, y: targetY });
      if (reduced) {
        anim.shiftX.set(targetX);
        anim.shiftY.set(targetY);
      } else {
        promises.push(
          anim.shiftX.spring(targetX, { ...SPRING_DISCLOSURE, velocity: 0 }),
        );
        promises.push(
          anim.shiftY.spring(targetY, { ...SPRING_DISCLOSURE, velocity: 0 }),
        );
      }
    }
    const commit = () => {
      if (token !== dragSettlement) return;
      if (nextOrder.join("|") === normalizePoolOrder(poolOrder()).join("|")) {
        draggingPool.set(null);
        resetPoolDragVisuals();
      } else {
        movePoolOrder(nextOrder);
      }
    };
    if (reduced || promises.length === 0) {
      commit();
      return;
    }
    Promise.all(promises)
      .then(() => commit())
      .catch(() => commit());
  };

  const closeExportMenu = () => {
    exportFirst.set(null);
    exportOpen.set(false);
  };
  const toggleExportMenu = () => {
    if (exportOpen()) {
      closeExportMenu();
      return;
    }
    moreOpen.set(false);
    exportFocusPending = true;
    exportOpen.set(true);
  };
  const closeMoreMenu = () => {
    moreFirst.set(null);
    moreOpen.set(false);
  };
  const toggleMoreMenu = () => {
    if (moreOpen()) {
      closeMoreMenu();
      return;
    }
    exportOpen.set(false);
    moreFocusPending = true;
    moreOpen.set(true);
  };
  const exportCurrent = () => {
    closeExportMenu();
    exportDefault()
      .then((result) => {
        if (result.notice) {
          reportNotice("导出 UIGF", result.notice, "notification-wish-export");
        }
      })
      .catch(() => {
        const notice: BridgeNotice = { tone: "danger", message: "导出祈愿记录失败，请稍后重试" };
        message.set(notice);
        pushReceipt("导出 UIGF", notice, "notification-wish-export");
      });
  };
  const exportPicker = () => {
    closeExportMenu();
    exportWithPicker()
      .then((result: ExportOutcome) => {
        if (result.notice) {
          reportNotice("导出 UIGF", result.notice, "notification-wish-export");
        }
      })
      .catch(() => {
        const notice: BridgeNotice = { tone: "danger", message: "导出祈愿记录失败，请稍后重试" };
        message.set(notice);
        pushReceipt("导出 UIGF", notice, "notification-wish-export");
      });
  };

  const openImportPanel = () => {
    message.set(null);
    importFocusPending = true;
    importOpen.set(true);
  };
  const closeImportPanel = () => {
    importOpen.set(false);
    importInput.set("");
    message.set(null);
    clearPendingState();
  };
  const toggleImportPanel = () => {
    if (importOpen()) closeImportPanel();
    else openImportPanel();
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
        if (result.notice) {
          reportNotice("导入 UIGF", result.notice, "notification-wish-import");
        }
        if (result.status === "imported") {
          importOpen.set(false);
          importInput.set("");
          pending.set(null);
          if (result.snapshot) applySnapshot(result.snapshot);
          else refreshSnapshot();
        }
      })
      .catch(() => {
        const notice: BridgeNotice = { tone: "danger", message: "读取 UIGF 文件失败，请稍后重试" };
        message.set(notice);
        pushReceipt("导入 UIGF", notice, "notification-wish-import");
      });
  };
  const startImportFromInput = () => {
    runStartImport(importInput());
  };
  const browseImportFile = () => {
    pickImportFile()
      .then((result: PickFileResponse) => {
        if (result.error) {
          const notice: BridgeNotice = { tone: "danger", message: result.error };
          message.set(notice);
          pushReceipt("导入 UIGF", notice, "notification-wish-import");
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
    pendingFocus = { kind: "group", index };
    selectImportGroup(index)
      .then((result: PendingSelection) => {
        if (result.ok && result.pending) {
          pending.set(result.pending);
        } else {
          pendingFocus = null;
        }
      })
      .catch(() => {
        pendingFocus = null;
      });
  };
  const selectPendingTarget = (uid: string) => {
    pendingFocus = { kind: "target", uid };
    selectImportTarget(uid)
      .then((result: PendingSelection) => {
        if (result.ok && result.pending) {
          pending.set(result.pending);
        } else {
          pendingFocus = null;
        }
      })
      .catch(() => {
        pendingFocus = null;
      });
  };
  const confirmPendingImport = () => {
    confirmImport()
      .then((result: ImportOutcome) => {
        if (result.notice) {
          reportNotice("导入 UIGF", result.notice, "notification-wish-import");
        }
        if (result.status === "imported" || result.status === "closed") {
          pending.set(null);
          if (result.status === "imported") {
            importOpen.set(false);
            importInput.set("");
          }
          if (result.snapshot) applySnapshot(result.snapshot);
          else refreshSnapshot();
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
        if (result.notice) {
          reportNotice("导入 UIGF", result.notice, "notification-wish-import", false);
        }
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

  const handleSyncOutcome = (result: WishSyncOutcome) => {
    if (result.snapshot) applySnapshot(result.snapshot);
    else refreshSnapshot();
    if (result.status === "error") {
      const notice = result.notice;
      const messageText = notice?.message ?? "祈愿记录同步失败，请稍后重试";
      syncError.set({
        code: result.code ?? "unknown",
        message: messageText,
        cachedUid: result.cachedUid ?? null,
      });
      pushReceipt(
        "祈愿同步失败",
        notice ?? { tone: "danger", message: messageText },
        "notification-wish-sync",
      );
      return;
    }
    syncError.set(null);
    if (result.notice) {
      pushReceipt(
        result.status === "cancelled" ? "祈愿同步已取消" : "祈愿同步",
        result.notice,
        "notification-wish-sync",
      );
    }
  };

  const startSync = () => {
    if (syncBusy()) return;
    syncPending.set(true);
    message.set(null);
    syncError.set(null);
    startWishSync()
      .then((result: WishSyncOutcome) => {
        syncPending.set(false);
        handleSyncOutcome(result);
      })
      .catch(() => {
        syncPending.set(false);
        const notice: BridgeNotice = { tone: "danger", message: "祈愿记录同步失败，请稍后重试" };
        syncError.set({ code: "network", message: notice.message, cachedUid: null });
        pushReceipt("祈愿同步失败", notice, "notification-wish-sync");
      });
  };

  const cancelSync = () => {
    if (!syncBusy()) return;
    cancelWishSync().catch(() => {});
  };

  const runSyncRepair = (err: SyncErrorState) => {
    const cached = err.cachedUid ?? "";
    const known = snapshot()?.uids ?? [];
    if (err.code === "uid_mismatch" && cached !== "" && known.includes(cached)) {
      message.set(null);
      switchWishesUid(cached)
        .then((result) => {
          if (result.snapshot) applySnapshot(result.snapshot);
          if (!result.ok) {
            if (result.notice) {
              reportNotice("切换 UID", result.notice, "notification-wish-switch-uid");
            }
            return;
          }
          syncError.set(null);
          startSync();
        })
        .catch(() => {});
      return;
    }
    if (err.code === "uid_mismatch") {
      props.onNavigate("account");
      return;
    }
    if (err.code === "game_dir_not_found") {
      props.onNavigate("game");
      return;
    }
    startSync();
  };

  const syncRepairLabel = (err: SyncErrorState): string => {
    const cached = err.cachedUid ?? "";
    const known = snapshot()?.uids ?? [];
    if (err.code === "uid_mismatch" && cached !== "") {
      return known.includes(cached) ? `切换至 UID ${cached}` : "前往账号管理";
    }
    if (err.code === "game_dir_not_found") return "前往游戏管理";
    return "重新同步";
  };

  const openClearDialog = () => {
    moreOpen.set(false);
    message.set(null);
    clearOpen.set(true);
  };

  const confirmClearWishes = () => {
    clearOpen.set(false);
    clearWishes()
      .then((result) => {
        if (result.snapshot) applySnapshot(result.snapshot);
        else refreshSnapshot();
        if (result.notice) {
          reportNotice(
            result.status === "cleared" ? "祈愿记录已清空" : "清空祈愿记录失败",
            result.notice,
            "notification-wish-clear",
          );
        }
      })
      .catch(() => {
        const notice: BridgeNotice = { tone: "danger", message: "清空祈愿记录失败，请稍后重试" };
        message.set(notice);
        pushReceipt("清空祈愿记录失败", notice, "notification-wish-clear");
      });
  };

  const setPoolRarity = (key: string, rarity: CardRarity) => {
    cardRarity.update((current) => ({ ...current, [key]: rarity }));
  };

  const detailColumns: readonly DataTableColumn<DetailRow>[] = [
    {
      key: "item",
      label: "物品",
      flex: 3,
      minWidth: 220,
      render: (row, state) => (
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <WishIcon
            iconTestID={`wish-detail-icon-${row.id}`}
            imageTestID={`wish-detail-image-${row.id}`}
            placeholderTestID={`wish-detail-placeholder-${row.id}`}
            target={row.target}
            kind={row.kind}
            rarity={row.rarity > 0 ? row.rarity : rarityNumber(row.rarityKey)}
            accessibilityLabel={`${row.name} · ${row.rarity > 0 ? row.rarity : rarityNumber(row.rarityKey)} 星`}
            size={DETAIL_ICON_SIZE}
          />
          <Text
            style={{
              flexShrink: 1,
              minWidth: 0,
              fontSize: BODY,
              fontWeight: "600",
              color: state.selected ? p().navActiveInk : rarityInk(row.rarityKey),
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.name}
          </Text>
        </View>
      ),
    },
    {
      key: "pool",
      label: "所属卡池",
      flex: 1,
      minWidth: 88,
      value: (row) => row.poolLabel,
    },
    {
      key: "kind",
      label: "类型",
      flex: 1,
      minWidth: 60,
      value: (row) => row.kindLabel,
    },
    {
      key: "rarity",
      label: "星级",
      flex: 1,
      minWidth: 68,
      render: (row) => (
        <View style={{ alignItems: "flex-start" }}>
          <RarityBadge rarity={rarityNumber(row.rarityKey)} />
        </View>
      ),
    },
    {
      key: "watermark",
      label: "当次水位",
      numeric: true,
      flex: 1,
      minWidth: 84,
      value: (row) => row.watermark,
    },
    {
      key: "time",
      label: "祈愿时间",
      numeric: true,
      flex: 2,
      minWidth: 164,
      value: (row) => row.timeUtc8,
    },
  ];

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
            gap: SPACE_4,
          }}
        >
          <If
            when={snapshot()}
            else={<PageHeader title="祈愿分析" />}
          >
            {(snap) => {
              const headerActions = () => {
                const current = snap();
                if (
                  current.error ||
                  current.activeUid === null ||
                  !current.hasRecords
                ) {
                  return undefined;
                }
                return (
                  <>
                    <Button
                      testID="wish-sync"
                      label="同步祈愿记录"
                      variant="primary"
                      disabled={syncBusy()}
                      onPress={startSync}
                    />
                    <Button
                      testID="wish-import-open"
                      label="导入 UIGF"
                      variant="secondary"
                      expanded={importOpen()}
                      controlRef={(node) => importTrigger.set(node)}
                      onPress={toggleImportPanel}
                    />
                    <Button
                      testID="wish-export-open"
                      label="导出 UIGF"
                      variant="secondary"
                      expanded={exportOpen()}
                      controlRef={(node) => exportTrigger.set(node)}
                      onPress={toggleExportMenu}
                    />
                    <Button
                      testID="wish-more-open"
                      label="更多"
                      variant="secondary"
                      expanded={moreOpen()}
                      icon={ICON_MORE}
                      controlRef={(node) => moreTrigger.set(node)}
                      onPress={toggleMoreMenu}
                    />
                  </>
                );
              };
              const metaControl = () => {
                const current = snap();
                if (current.activeUid === null) return undefined;
                return (
                  <Button
                    testID="wish-switch-uid"
                    label="切换 UID"
                    variant="ghost"
                    onPress={openAccount}
                    style={{
                      minHeight: 28,
                      paddingHorizontal: SPACE_2,
                      paddingVertical: SPACE_1,
                    }}
                  />
                );
              };
              return (
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}>
                  <PageHeader
                    title="祈愿分析"
                    meta={headerMeta()}
                    metaTestID="wish-header-meta"
                    metaControl={metaControl()}
                    actions={headerActions()}
                  />
                  <If when={alertView()}>
                    {(alert) => (
                      <If
                        when={alert().sync}
                        else={
                          <AlertBanner
                            testID={alert().testID}
                            tone={alert().tone}
                            message={alert().message}
                          />
                        }
                      >
                        {(sync) => (
                          <AlertBanner
                            testID="wish-sync-error"
                            tone="danger"
                            message={alert().message}
                            actionLabel={syncRepairLabel(sync())}
                            actionTestID="wish-sync-repair"
                            onAction={() => runSyncRepair(sync())}
                          />
                        )}
                      </If>
                    )}
                  </If>
                  <If when={!snap().error}>
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}>
                      <If when={syncBusy()}>
                        <Card
                          testID="wish-sync-progress"
                          style={{
                            width: "100%",
                            minWidth: 0,
                            padding: SPACE_3,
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
                              gap: SPACE_2,
                            }}
                          >
                            <Text
                              testID="wish-sync-progress-label"
                              style={{
                                flex: 1,
                                minWidth: 0,
                                fontSize: BODY,
                                color: p().ink,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {syncProgressLabel()}
                            </Text>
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
                          <StepIndicator
                            testID="wish-sync-steps"
                            label="祈愿记录同步阶段"
                            steps={SYNC_STEPS}
                            current={syncStep()}
                          />
                          <ProgressBar
                            testID="wish-sync-bar"
                            label="祈愿记录同步进度"
                            value={syncProgressRatio()}
                          />
                        </Card>
                      </If>

                      <Card
                        testID="wish-import-panel"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "column",
                          padding: SPACE_3,
                          gap: SPACE_2,
                          alignItems: "stretch",
                          display: importOpen() ? "flex" : "none",
                        }}
                      >
                        <FormRow
                          label="UIGF 文件路径"
                          testID="uigf-file-field"
                          labelTestID="uigf-file-label"
                        >
                          <TextInput
                            testID="uigf-file"
                            accessibilityLabel="UIGF 文件路径"
                            placeholder="选择或输入 UIGF 文件路径"
                            value={importInput()}
                            onChange={({ value }) => onImportInputChange(value)}
                            style={{ width: 360, maxWidth: "100%" }}
                          />
                        </FormRow>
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
                            label="选择文件…"
                            variant="secondary"
                            onPress={browseImportFile}
                          />
                          <Button
                            testID="wish-import-start"
                            label="开始导入"
                            variant="secondary"
                            controlRef={(node) => importStartRef.set(node)}
                            onPress={startImportFromInput}
                          />
                          <Button
                            testID="wish-import-panel-cancel"
                            label="取消"
                            variant="secondary"
                            onPress={closeImportPanel}
                          />
                        </View>
                      </Card>

                      <If when={snap().activeUid === null}>
                        <EmptyState
                          testID="wishes-empty-state"
                          title="尚未选择游戏 UID"
                          centered
                          action={
                            <Button
                              testID="wish-open-account"
                              label="前往账号管理"
                              variant="primary"
                              onPress={openAccount}
                            />
                          }
                        />
                      </If>

                      <If when={snap().activeUid !== null && !snap().hasRecords}>
                        <EmptyState
                          testID="wishes-empty-state"
                          title={`UID ${snap().activeUid ?? ""} 暂无祈愿记录`}
                          centered
                          action={
                            <>
                              <Button
                                testID="wish-sync"
                                label="同步祈愿记录"
                                variant="primary"
                                disabled={syncBusy()}
                                onPress={startSync}
                              />
                              <Button
                                testID="wish-import-empty-open"
                                label="导入 UIGF 记录"
                                variant="secondary"
                                controlRef={(node) => importTrigger.set(node)}
                                onPress={openImportPanel}
                              />
                            </>
                          }
                        />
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
                              {`祈愿统计 · 共 ${overview().total} 抽`}
                            </Text>
                            <View
                              testID="wish-overview-grid"
                              onLayout={(event) => {
                                const measured = event.bounds.size.width;
                                if (measured > 0 && Math.abs(measured - overviewWidth()) > 0.5) {
                                  overviewWidth.set(measured);
                                }
                              }}
                              style={{
                                width: "100%",
                                minWidth: 0,
                                display: "grid",
                                gridTemplateColumns: `repeat(${columns()}, minmax(0, 1fr))`,
                                alignItems: "stretch",
                                gap: SPACE_3,
                              }}
                            >
                              <Each of={orderedPools()} key={(pool) => pool.key}>
                                {(pool) => (
                                  <PoolCardView
                                    pool={pool}
                                    rarity={() => cardRarity()[pool().key] ?? "five"}
                                    onRarityChange={(rarity) =>
                                      setPoolRarity(pool().key, rarity)
                                    }
                                    onSelectPool={(key) => setPoolFilter(key)}
                                    highlighted={() => poolFilter() === pool().key}
                                    dragging={() => draggingPool() === pool().key}
                                    dragAnim={dragAnims.get(pool().key)!}
                                    onPanStart={startPoolDrag}
                                    onPanMove={updatePoolDrag}
                                    onPanEnd={finishPoolDrag}
                                    onCardLayout={(key, rect) => {
                                      if (rect.width > 0 && rect.height > 0) {
                                        cardRects.set(key, rect);
                                      }
                                    }}
                                    onShiftPool={shiftPool}
                                    gripRef={(key, node) => {
                                      if (node) gripRefs.set(key, node);
                                      else gripRefs.delete(key);
                                    }}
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
                            gap: SPACE_3,
                            alignItems: "stretch",
                          }}
                        >
                          <View
                            testID="wish-detail-toolbar"
                            style={{
                              width: "100%",
                              minWidth: 0,
                              flexDirection: "row",
                              flexWrap: "wrap",
                              alignItems: "center",
                              gap: WISHES_TOOLBAR_GAP,
                            }}
                          >
                            <View style={{ marginRight: SPACE_1, flexShrink: 0 }}>
                              <CardHeading testID="wish-detail-title">抽卡明细</CardHeading>
                            </View>
                            <View
                              testID="wish-filter-pool-group"
                              role="group"
                              accessibilityLabel="卡池筛选"
                              style={{
                                flexShrink: 1,
                                minWidth: 0,
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_1,
                              }}
                            >
                              <FilterChip
                                testID="wish-filter-pool-all"
                                variant="pill"
                                label={`全部 (${snap().totalRecords})`}
                                selected={poolFilter() === null}
                                onPress={() => setPoolFilter(null)}
                              />
                              <Each
                                of={orderedPoolCounts()}
                                key={(pool) => pool.key}
                              >
                                {(pool) => (
                                  <FilterChip
                                    testID={pool().testId}
                                    variant="pill"
                                    label={`${pool().label} (${pool().count})`}
                                    selected={poolFilter() === pool().key}
                                    onPress={() => setPoolFilter(pool().key)}
                                  />
                                )}
                              </Each>
                            </View>
                            <View
                              testID="wish-detail-toolbar-sep"
                              style={{
                                width: HAIRLINE,
                                height: WISHES_TOOLBAR_SEPARATOR_HEIGHT,
                                flexShrink: 0,
                                backgroundColor: p().border,
                              }}
                            />
                            <View
                              testID="wish-filter-rarity-group"
                              role="group"
                              accessibilityLabel="星级筛选"
                              style={{
                                flexShrink: 0,
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_1,
                              }}
                            >
                              <FilterChip
                                testID="wish-filter-rarity-all"
                                variant="pill"
                                label="全部"
                                selected={rarityFilter() === null}
                                onPress={() => setRarityFilter(null)}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-5"
                                variant="pill"
                                label={`5${STAR}`}
                                selected={rarityFilter() === "5"}
                                onPress={() => setRarityFilter("5")}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-4"
                                variant="pill"
                                label={`4${STAR}`}
                                selected={rarityFilter() === "4"}
                                onPress={() => setRarityFilter("4")}
                              />
                              <FilterChip
                                testID="wish-filter-rarity-3"
                                variant="pill"
                                label={`3${STAR}`}
                                selected={rarityFilter() === "3"}
                                onPress={() => setRarityFilter("3")}
                              />
                            </View>
                            <View
                              testID="wish-search-field"
                              style={{ marginLeft: "auto", flexShrink: 0 }}
                            >
                              <TextInput
                                testID="wish-search"
                                size="sm"
                                icon={ICON_SEARCH}
                                iconSize={14}
                                accessibilityLabel="搜索角色或武器名"
                                placeholder="搜索角色或武器名…"
                                value={query()}
                                onChange={({ value }) => setQuery(value)}
                                onClear={() => setQuery("")}
                                clearTestID="wish-search-clear"
                                style={{ width: WISHES_SEARCH_WIDTH }}
                              />
                            </View>
                            <If when={hasFilters()}>
                              <Button
                                testID="wish-filter-clear"
                                label="清空筛选"
                                variant="ghost"
                                size="xs"
                                onPress={clearFilters}
                              />
                            </If>
                          </View>

                          <If when={detailData()}>
                            {(data) => (
                              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                                <If when={data().ok && data().total === 0}>
                                  <EmptyState
                                    testID="wish-detail-empty"
                                    title="当前筛选条件下没有匹配的祈愿记录"
                                    centered
                                    action={
                                      <Button
                                        testID="wish-detail-clear"
                                        label="清除筛选"
                                        variant="secondary"
                                        onPress={clearFilters}
                                      />
                                    }
                                  />
                                </If>
                                <If when={data().ok && data().total > 0}>
                                  <Text
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                      fontSize: META,
                                      color: p().mutedInk,
                                      fontVariant: ["tabular-nums"],
                                    }}
                                  >
                                    {`共 ${data().total} 条 · 第 ${data().page + 1}/${data().pageCount} 页 · 时间 UTC+8`}
                                  </Text>
                                  <Scroll
                                    testID="wish-detail-scroll"
                                    horizontal
                                    style={{ width: "100%", minWidth: 0 }}
                                  >
                                    <DataTable
                                      testID="wish-detail-table"
                                      label="抽卡明细"
                                      columns={detailColumns}
                                      rows={data().rows}
                                      rowKey={(row) => row.id}
                                      rowTestID={(row) => `wish-detail-row-${row.id}`}
                                      selectedKey={selectedRow()}
                                      minWidth={DETAIL_TABLE_MIN_WIDTH}
                                      onRowPress={(row) => {
                                        selectedRow.set(row.id);
                                        if (row.target) openEncyclopediaTarget(row.target);
                                      }}
                                    />
                                  </Scroll>
                                  <Pagination
                                    testID="wish-detail-pager"
                                    page={data().page}
                                    pageCount={data().pageCount}
                                    prevTestID="wish-detail-prev"
                                    nextTestID="wish-detail-next"
                                    showStatus={false}
                                    hideDisabled
                                    onChange={(next) => {
                                      selectedRow.set(null);
                                      page.set(next);
                                    }}
                                  />
                                </If>
                              </View>
                            )}
                          </If>
                        </Card>
                      </If>
                    </View>
                  </If>
                </View>
              );
            }}
          </If>
        </View>
      </View>

      <Popover
        open={exportOpen() && snapshot()?.hasRecords === true}
        onOpenChange={(open) => {
          if (!open) exportFirst.set(null);
          exportOpen.set(open);
        }}
        anchor={exportTrigger()}
        label="导出 UIGF"
        testID="wish-export-menu"
        placement="bottom"
        align="end"
        offset={4}
        width={240}
        padding={SPACE_1}
        style={{ gap: 2 }}
      >
        <Text
          testID="wish-export-meta"
          style={{
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`UIGF v4.2 · ${snapshot()?.totalRecords ?? 0} 条`}
        </Text>
        <BaseButton
          ref={(node) => {
            exportFirst.set(node);
          }}
          testID="wish-export-default"
          role="button"
          accessibilityLabel="导出到本机数据目录"
          onPress={exportCurrent}
          style={menuRowStyle()}
          hoverStyle={{ backgroundColor: p().controlHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text style={{ fontSize: BODY, color: p().ink }}>导出到本机数据目录</Text>
        </BaseButton>
        <BaseButton
          testID="wish-export-picker"
          role="button"
          accessibilityLabel="选择其他目录…"
          onPress={exportPicker}
          style={menuRowStyle()}
          hoverStyle={{ backgroundColor: p().controlHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text style={{ fontSize: BODY, color: p().ink }}>选择其他目录…</Text>
        </BaseButton>
      </Popover>

      <Popover
        open={moreOpen()}
        onOpenChange={(open) => {
          if (!open) moreFirst.set(null);
          moreOpen.set(open);
        }}
        anchor={moreTrigger()}
        label="更多"
        testID="wish-more-menu"
        placement="bottom"
        align="end"
        offset={4}
        width={240}
        padding={SPACE_1}
        style={{ gap: 2 }}
      >
        <BaseButton
          ref={(node) => {
            moreFirst.set(node);
          }}
          testID="wish-more-standard"
          role="button"
          accessibilityLabel="UIGF 规范"
          onPress={openStandard}
          style={menuRowStyle()}
          hoverStyle={{ backgroundColor: p().controlHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text style={{ fontSize: BODY, color: p().ink }}>UIGF 规范</Text>
        </BaseButton>
        <BaseButton
          testID="wish-more-reset-order"
          role="button"
          accessibilityLabel="恢复默认排序"
          onPress={resetPoolOrder}
          style={menuRowStyle()}
          hoverStyle={{ backgroundColor: p().controlHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text style={{ fontSize: BODY, color: p().ink }}>恢复默认排序</Text>
        </BaseButton>
        <BaseButton
          testID="wish-more-clear"
          role="button"
          accessibilityLabel="清空当前账号祈愿记录"
          onPress={openClearDialog}
          style={menuRowStyle()}
          hoverStyle={{ backgroundColor: p().dangerBg }}
          activeStyle={{ backgroundColor: p().dangerBg }}
          focusVisibleStyle={focusRing()}
        >
          <Text style={{ fontSize: BODY, color: p().dangerInk }}>
            清空当前账号祈愿记录
          </Text>
        </BaseButton>
      </Popover>

      <ConfirmDialog
        testID="wish-import-dialog"
        cardTestID="wish-import-card"
        open={pending() !== null}
        title="确认导入 UIGF 祈愿记录"
        cancelLabel="取消"
        confirmLabel="备份并导入"
        destructive={false}
        confirmDisabled={pending()?.plan.hasChanges !== true}
        width={560}
        restoreFocus={() => {
          const start = importStartRef();
          if (start) start.focus();
          else importTrigger()?.focus();
        }}
        onCancel={cancelPendingImport}
        onConfirm={confirmPendingImport}
      >
        <If when={pending() !== null}>
          {() => {
            const view = () => pending()!;
            return (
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
                  style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}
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
                      <Button
                        testID={`wish-import-group-${group().index}`}
                        label={
                          group().selected
                            ? `已选${group().label}`
                            : group().label
                        }
                        variant="secondary"
                        selected={group().selected}
                        controlRef={(node) => {
                          groupRefs.set(group().index, node);
                        }}
                        onPress={() => selectPendingGroup(group().index)}
                      />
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
                  style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}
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
                          <Button
                            testID={`wish-import-target-${option().uid}`}
                            label={
                              option().selected
                                ? `已选目标 UID ${option().uid}`
                                : `导入至 UID ${option().uid}`
                            }
                            variant="secondary"
                            selected={option().selected}
                            controlRef={(node) => {
                              targetRefs.set(option().uid, node);
                            }}
                            onPress={() => selectPendingTarget(option().uid)}
                          />
                        )}
                      </Each>
                    </View>
                  </If>
                </View>
                <If when={view().plan.hasTarget}>
                  <View
                    testID="wish-import-counts"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
                      gap: SPACE_2,
                    }}
                  >
                    <SubtleCell
                      testID="wish-import-added"
                      label="新增"
                      labelTestID="wish-import-added-label"
                      value={`${view().plan.added}`}
                      valueTestID="wish-import-added-value"
                    />
                    <SubtleCell
                      testID="wish-import-duplicate"
                      label="重复"
                      labelTestID="wish-import-duplicate-label"
                      value={`${view().plan.duplicate}`}
                      valueTestID="wish-import-duplicate-value"
                    />
                    <SubtleCell
                      testID="wish-import-conflict"
                      label="冲突"
                      labelTestID="wish-import-conflict-label"
                      value={`${view().plan.conflict}`}
                      valueTestID="wish-import-conflict-value"
                    />
                  </View>
                </If>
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
                    导入前会自动备份目标 UID 的现有祈愿记录
                  </Text>
                </View>
              </View>
            );
          }}
        </If>
      </ConfirmDialog>

      <ConfirmDialog
        testID="wish-clear-dialog"
        cardTestID="wish-clear-card"
        open={clearOpen()}
        title={`清空 UID ${snapshot()?.activeUid ?? ""} 的祈愿记录？`}
        description={`将清空 UID ${snapshot()?.activeUid ?? ""} 在本机保存的 ${snapshot()?.totalRecords ?? 0} 条祈愿记录，且无法恢复。清空前会先备份当前祈愿记录。成就、已拥有角色、背包快照与米游社授权不受影响。`}
        cancelLabel="取消"
        confirmLabel="清空祈愿记录"
        destructive
        width={520}
        restoreFocus={() => moreTrigger()?.focus()}
        onCancel={() => clearOpen.set(false)}
        onConfirm={confirmClearWishes}
      />
    </Scroll>
  );
}

