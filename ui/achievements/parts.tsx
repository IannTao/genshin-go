//! Shared presentation parts for the master-detail achievements workbench:
//! official cached icons, primogem amounts, the 296px collection directory,
//! the 4-cell KPI strip, dense rows/groups and the 368px detail drawer.

import { Scroll, Text, View, createMotion, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton, Collapsible } from "nsh/base";
import {
  Card,
  CardHeading,
  Checkbox,
  CompactField,
  FilterChip,
  Hairline,
  Icon,
  IconButton,
  PillBadge,
  ProgressBar,
  PropertyRow,
  RarityIcon,
  TextInput,
  focusRing,
} from "../design/components";
import {
  ICON_CHECK,
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
  ICON_DISMISS,
  ICON_GEM,
  ICON_TROPHY,
} from "../design/icons";
import {
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INDICATOR,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, DETAIL_TITLE, META } from "../design/typography";
import {
  EASE_OUT_STRONG,
  MOTION_DRAWER_ENTER_MS,
  MOTION_DRAWER_EXIT_MS,
  MOTION_DRAWER_TRAVEL,
  SPRING_DISCLOSURE,
} from "../design/motion";
import { loadAchievementIcon } from "./bridge";
import { shouldResolveAchievementIcon } from "./iconPolicy";
import type {
  AchievementCollectionItem,
  AchievementCollectionsProjection,
  AchievementGroupProjection,
  AchievementLinkRef,
  AchievementOverviewProjection,
  AchievementRowProjection,
} from "./types";

export const PRIMOGEM_ID = 201;

export type CollectionQuickKind = "all" | "incomplete" | "region" | "challenge";

const iconPathCache = new Map<string, string>();
const iconPathPending = new Map<string, Promise<string | null>>();

function resolveIconPath(kind: "group" | "item", id: number): Promise<string | null> {
  const key = `${kind}:${id}`;
  const existing = iconPathCache.get(key);
  if (existing !== undefined) return Promise.resolve(existing);
  const pending = iconPathPending.get(key);
  if (pending) return pending;
  const request = loadAchievementIcon({ kind, id })
    .then((path) => {
      const resolved = path ?? null;
      if (resolved != null) iconPathCache.set(key, resolved);
      return resolved;
    })
    .catch(() => null)
    .finally(() => {
      iconPathPending.delete(key);
    });
  iconPathPending.set(key, request);
  return request;
}

export function AchievementIcon(props: {
  kind: "group" | "item";
  id: () => number;
  testId: string;
  size?: number;
  placeholder?: string;
  accessibilityLabel?: string;
}) {
  const cached = signal<string | null>(null);
  effect(() => {
    const id = props.id();
    const key = `${props.kind}:${id}`;
    let active = true;
    // Achievement groups use id 0 for the global "天地万象" catalog entry;
    // only reward items and negative ids are non-resolvable.
    if (!shouldResolveAchievementIcon(props.kind, id)) {
      Promise.resolve().then(() => {
        if (active) cached.set(null);
      });
      return () => {
        active = false;
      };
    }
    const existing = iconPathCache.get(key);
    if (existing !== undefined) {
      Promise.resolve().then(() => {
        if (active) cached.set(existing);
      });
      return () => {
        active = false;
      };
    }
    resolveIconPath(props.kind, id)
      .then((path) => {
        if (active) cached.set(path);
      })
      .catch(() => {
        if (active) cached.set(null);
      });
    return () => {
      active = false;
    };
  });
  return (
    <RarityIcon
      rarity={null}
      size={props.size ?? 32}
      src={cached()}
      placeholder={props.placeholder ?? ICON_TROPHY}
      testID={props.testId}
      imageTestID={`${props.testId}-image`}
      placeholderTestID={`${props.testId}-placeholder`}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

export function PrimogemAmount(props: {
  value: () => number;
  size?: number;
  testID?: string;
  valueTestID?: string;
  color?: string;
  fontWeight?: "400" | "500" | "600";
  prefix?: string;
}) {
  return (
    <View
      testID={props.testID}
      accessibilityLabel={`${props.prefix ?? "原石"} ${props.value()}`}
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
        flexShrink: 0,
      }}
    >
      <AchievementIcon
        kind="item"
        id={() => PRIMOGEM_ID}
        testId={props.testID ? `${props.testID}-icon` : "achievement-primogem-icon"}
        size={props.size ?? 16}
        placeholder={ICON_GEM}
        accessibilityLabel="原石图标"
      />
      <Text
        testID={props.valueTestID}
        style={{
          fontSize: props.size != null && props.size >= 18 ? CARD_HEADING : CONTROL,
          fontWeight: props.fontWeight ?? "600",
          color: props.color ?? p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${props.value()}`}
      </Text>
    </View>
  );
}

function CollectionButton(props: {
  item: () => AchievementCollectionItem;
  iconItem?: boolean;
  onSelect: () => void;
}) {
  const item = () => props.item();
  const complete = () => {
    const current = item();
    return (current.total ?? 0) > 0 && (current.completed ?? 0) >= (current.total ?? 0);
  };
  const ratio = () => {
    const current = item();
    const total = current.total ?? 0;
    return total > 0 ? Math.min(1, Math.max(0, (current.completed ?? 0) / total)) : 0;
  };
  const background = () =>
    item().selected
      ? p().navActiveBg
      : complete()
        ? p().subtleCellBg
        : "transparent";
  const border = () =>
    item().selected
      ? "transparent"
      : complete()
        ? p().subtleCellBorder
        : "transparent";
  const titleColor = () => (item().selected ? p().navActiveInk : p().ink);
  const metaColor = () => (item().selected ? p().navActiveInk : p().mutedInk);
  return (
    <BaseButton
      testID={item().testId}
      role="button"
      selected={item().selected}
      accessibilityLabel={`${item().name} · ${item().meta}`}
      accessibilityState={{ selected: item().selected }}
      onPress={props.onSelect}
      style={{
        width: "100%",
        minWidth: 0,
        flexShrink: 0,
        minHeight: 48,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_2,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: border(),
        backgroundColor: background(),
      }}
      hoverStyle={{
        backgroundColor: item().selected
          ? p().navActiveBg
          : complete()
            ? p().subtleCellBg
            : p().navHoverBg,
      }}
      activeStyle={{
        backgroundColor: item().selected ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
    >
      <If
        when={props.iconItem === true}
        else={
          <AchievementIcon
            kind="group"
            id={() => item().id ?? 0}
            testId={`${item().testId}-icon`}
            size={32}
            placeholder={ICON_TROPHY}
            accessibilityLabel={`${item().name}图标`}
          />
        }
      >
        <RarityIcon
          rarity={null}
          size={32}
          src={null}
          placeholder={ICON_TROPHY}
          testID={`${item().testId}-icon`}
          accessibilityLabel={`${item().name}图标`}
        />
      </If>
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: CONTROL,
              fontWeight: item().selected ? "600" : "500",
              color: titleColor(),
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {item().name}
          </Text>
          <If when={complete()}>
            <View
              testID={`${item().testId}-complete`}
              style={{ width: 16, height: 16, alignItems: "center", justifyContent: "center" }}
            >
              <Icon markup={ICON_CHECK} color={p().positiveBadgeInk} size={16} />
            </View>
          </If>
        </View>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <Text
            style={{
              flexShrink: 1,
              minWidth: 0,
              fontSize: META,
              color: metaColor(),
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {`已完成 ${item().completed ?? 0}/${item().total ?? 0}`}
          </Text>
          <If when={(item().totalReward ?? 0) > 0}>
            <AchievementIcon
              kind="item"
              id={() => PRIMOGEM_ID}
              testId={`${item().testId}-reward-icon`}
              size={16}
              placeholder={ICON_GEM}
              accessibilityLabel="原石图标"
            />
            <Text
              style={{
                fontSize: META,
                color: metaColor(),
                fontVariant: ["tabular-nums"],
              }}
            >
              {`${item().earnedReward ?? 0}/${item().totalReward ?? 0}`}
            </Text>
          </If>
        </View>
        <View
          style={{
            width: "100%",
            height: 2,
            borderRadius: RADIUS_INDICATOR,
            backgroundColor: p().progressTrack,
            overflow: "hidden",
          }}
        >
          <View
            style={{
              width: "100%",
              height: "100%",
              borderRadius: RADIUS_INDICATOR,
              backgroundColor: p().accent,
              transformOrigin: "left center",
              transform: `scaleX(${ratio()})`,
            }}
          />
        </View>
      </View>
    </BaseButton>
  );
}

export function CollectionSidebar(props: {
  collection: () => AchievementCollectionsProjection | undefined;
  items: () => AchievementCollectionItem[];
  query: () => string;
  onQueryChange: (value: string) => void;
  kind: () => CollectionQuickKind;
  onKindChange: (kind: CollectionQuickKind) => void;
  onSelect: (category: "all" | "outside" | number) => void;
}) {
  const quickCount = (key: CollectionQuickKind) =>
    props.collection()?.quickGroups.find((group) => group.key === key)?.count ?? 0;
  const select = (item: AchievementCollectionItem) => {
    if (item.key === "all") props.onSelect("all");
    else if (item.key === "outside") props.onSelect("outside");
    else props.onSelect(Number(item.key));
  };
  return (
    <Card
      testID="achievement-collection-sidebar"
      style={{
        width: 296,
        flexShrink: 0,
        height: "100%",
        minWidth: 0,
        padding: 0,
        gap: 0,
        alignItems: "stretch",
        overflow: "hidden",
      }}
    >
      <View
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
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View style={{ flex: 1, minWidth: 0 }}>
            <CardHeading testID="achievement-collection-heading">成就合辑</CardHeading>
          </View>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`${props.collection()?.total ?? 0}`}
          </Text>
        </View>
        <CompactField
          label="搜索合辑"
          testID="achievement-collection-search-field"
          labelTestID="achievement-collection-search-label"
        >
          <TextInput
            testID="achievement-collection-search"
            accessibilityLabel="搜索合辑"
            placeholder="搜索合辑名称"
            value={props.query()}
            onChange={({ value }) => props.onQueryChange(value)}
            style={{ width: "100%" }}
          />
        </CompactField>
        <View
          testID="achievement-collection-quick-groups"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <FilterChip
            testID="achievement-collection-kind-all"
            label={`全部 ${quickCount("all")}`}
            accessibilityLabel="全部合辑"
            selected={props.kind() === "all"}
            onPress={() => props.onKindChange("all")}
          />
          <FilterChip
            testID="achievement-collection-kind-incomplete"
            label={`未满 ${quickCount("incomplete")}`}
            accessibilityLabel="未满合辑"
            selected={props.kind() === "incomplete"}
            onPress={() => props.onKindChange("incomplete")}
          />
          <FilterChip
            testID="achievement-collection-kind-region"
            label={`地区 ${quickCount("region")}`}
            accessibilityLabel="地区合辑"
            selected={props.kind() === "region"}
            onPress={() => props.onKindChange("region")}
          />
          <FilterChip
            testID="achievement-collection-kind-challenge"
            label={`挑战 ${quickCount("challenge")}`}
            accessibilityLabel="挑战合辑"
            selected={props.kind() === "challenge"}
            onPress={() => props.onKindChange("challenge")}
          />
        </View>
        <If when={props.collection()?.all}>
          {(all) => (
            <CollectionButton
              item={() => props.collection()?.all ?? all()}
              iconItem
              onSelect={() => select(props.collection()?.all ?? all())}
            />
          )}
        </If>
      </View>
      <Hairline />
      <Scroll
        testID="achievement-collection-scroll"
        style={{ flex: 1, minHeight: 0, width: "100%", minWidth: 0 }}
        contentStyle={{ padding: SPACE_2, gap: MICRO }}
      >
        <View
          testID="achievement-collection-list"
          style={{ width: "100%", minWidth: 0, gap: MICRO }}
        >
          <Each of={props.items()} key={(item) => item.key}>
            {(item) => (
              <CollectionButton
                item={() => item()}
                onSelect={() => select(item())}
              />
            )}
          </Each>
        </View>
      </Scroll>
      <If when={props.collection()?.outside}>
        {(outside) => (
          <View style={{ width: "100%", minWidth: 0, padding: SPACE_2 }}>
            <Hairline />
            <View style={{ width: "100%", minWidth: 0, paddingTop: SPACE_2 }}>
              <CollectionButton
                item={() => props.collection()?.outside ?? outside()}
                iconItem
                onSelect={() => select(props.collection()?.outside ?? outside())}
              />
            </View>
          </View>
        )}
      </If>
    </Card>
  );
}

export function CollectionSwitch(props: {
  collection: () => AchievementCollectionsProjection | undefined;
  open: boolean;
  onToggle: () => void;
  onSelect: (category: "all" | "outside" | number) => void;
}) {
  const select = (item: AchievementCollectionItem) => {
    if (item.key === "all") props.onSelect("all");
    else if (item.key === "outside") props.onSelect("outside");
    else props.onSelect(Number(item.key));
  };
  const currentName = () => {
    const collection = props.collection();
    if (collection?.all?.selected) return "全部成就";
    if (collection?.outside?.selected) return "目录外成就";
    return collection?.items.find((item) => item.selected)?.name ?? "全部成就";
  };
  return (
    <Card
      testID="achievement-collection-switch"
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <BaseButton
        testID="achievement-collection-switch-toggle"
        role="button"
        accessibilityLabel="切换合辑"
        expanded={props.open}
        accessibilityState={{ expanded: props.open }}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: 36,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().subtleCellBorder,
          backgroundColor: p().subtleBadgeBg,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
        hoverStyle={{ backgroundColor: p().secondaryHoverBg, borderColor: p().border }}
        activeStyle={{ backgroundColor: p().controlHoverBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: CONTROL,
            fontWeight: "500",
            color: p().ink,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {`当前合辑 · ${currentName()}`}
        </Text>
        <Icon markup={ICON_CHEVRON_DOWN} color={p().mutedInk} size={16} />
      </BaseButton>
      <If when={props.open}>
        <Scroll
          testID="achievement-collection-switch-scroll"
          style={{ width: "100%", maxHeight: 320 }}
          contentStyle={{ gap: MICRO }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: MICRO }}>
            <If when={props.collection()?.all}>
              {(all) => (
                <CollectionButton
                  item={() => props.collection()?.all ?? all()}
                  iconItem
                  onSelect={() => select(props.collection()?.all ?? all())}
                />
              )}
            </If>
            <Each of={props.collection()?.items ?? []} key={(item) => item.key}>
              {(item) => (
                <CollectionButton item={() => item()} onSelect={() => select(item())} />
              )}
            </Each>
            <If when={props.collection()?.outside}>
              {(outside) => (
                <CollectionButton
                  item={() => props.collection()?.outside ?? outside()}
                  iconItem
                  onSelect={() => select(props.collection()?.outside ?? outside())}
                />
              )}
            </If>
          </View>
        </Scroll>
      </If>
    </Card>
  );
}

export function KpiStrip(props: {
  overview: () => AchievementOverviewProjection | undefined;
}) {
  const overview = () => props.overview();
  return (
    <Card
      testID="achievement-kpi-strip"
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_2,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: "repeat(4, minmax(0, 1fr))",
          gap: SPACE_2,
          alignItems: "stretch",
        }}
      >
        <View
          testID="achievement-kpi-progress"
          style={{
            minWidth: 0,
            padding: SPACE_2,
            gap: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().subtleCellBg,
            alignItems: "stretch",
          }}
        >
          <Text style={{ fontSize: META, color: p().mutedInk }}>完成进度</Text>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "baseline",
              flexWrap: "wrap",
              gap: SPACE_1,
            }}
          >
            <Text
              testID="achievement-kpi-progress-value"
              style={{
                fontSize: CARD_HEADING,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`已完成 ${overview()?.completed ?? 0} 项`}
            </Text>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`共 ${overview()?.total ?? 0} 项 · ${overview()?.percent ?? 0}%`}
            </Text>
          </View>
          <ProgressBar
            testID="achievement-progress"
            label="完成进度"
            value={
              (overview()?.total ?? 0) > 0
                ? (overview()?.completed ?? 0) / (overview()?.total ?? 1)
                : 0
            }
            thin
            motionMs={0}
          />
        </View>
        <View
          testID="achievement-kpi-earned"
          style={{
            minWidth: 0,
            padding: SPACE_2,
            gap: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().subtleCellBg,
            alignItems: "stretch",
          }}
        >
          <Text style={{ fontSize: META, color: p().mutedInk }}>已获原石</Text>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <PrimogemAmount
              testID="achievement-kpi-earned-value"
              value={() => overview()?.earnedReward ?? 0}
              size={18}
            />
          </View>
        </View>
        <View
          testID="achievement-kpi-remaining"
          style={{
            minWidth: 0,
            padding: SPACE_2,
            gap: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().navActiveBg,
            alignItems: "stretch",
          }}
        >
          <Text style={{ fontSize: META, fontWeight: "500", color: p().navActiveInk }}>
            剩余可获原石
          </Text>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "center",
              flexWrap: "wrap",
              gap: SPACE_1,
            }}
          >
            <PrimogemAmount
              testID="achievement-kpi-remaining-value"
              value={() => overview()?.remainingReward ?? 0}
              size={18}
              color={p().navActiveInk}
            />
            <Text
              style={{
                fontSize: META,
                color: p().navActiveInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`折合 ${overview()?.pulls ?? 0} 抽`}
            </Text>
          </View>
        </View>
        <View
          testID="achievement-kpi-hidden"
          style={{
            minWidth: 0,
            padding: SPACE_2,
            gap: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().subtleCellBg,
            alignItems: "stretch",
          }}
        >
          <Text style={{ fontSize: META, color: p().mutedInk }}>隐藏成就</Text>
          <Text
            testID="achievement-kpi-hidden-value"
            style={{
              fontSize: CARD_HEADING,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`${overview()?.hiddenCompleted ?? 0}/${overview()?.hiddenTotal ?? 0}`}
          </Text>
          <ProgressBar
            testID="achievement-hidden-progress"
            label="隐藏成就进度"
            value={
              (overview()?.hiddenTotal ?? 0) > 0
                ? (overview()?.hiddenCompleted ?? 0) / (overview()?.hiddenTotal ?? 1)
                : 0
            }
            thin
            motionMs={0}
          />
        </View>
      </View>
    </Card>
  );
}

export function AchievementRowView(props: {
  row: () => AchievementRowProjection;
  onToggle: (ids: number[], completed: boolean) => void;
  onOpen: (id: number) => void;
}) {
  const row = () => props.row();
  const sourceLine = () =>
    `来源：${row().completionSource ?? "未知"}${
      row().completionTime ? ` · ${row().completionTime}` : " · 完成时间未知"
    }`;
  const secondaryText = () =>
    row().description ?? row().metaLine ?? "";
  return (
    <View
      testID={`achievement-row-surface-${row().id}`}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 56,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingLeft: SPACE_2,
        paddingRight: SPACE_3,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: row().completed ? p().border : "transparent",
        backgroundColor: row().completed ? p().subtleCellBg : "transparent",
      }}
    >
      <Checkbox
        testID={row().toggleTestId}
        accessibilityLabel={row().toggleLabel}
        checked={row().completed}
        onChange={() => props.onToggle(row().toggleIds, !row().completed)}
      />
      <BaseButton
        testID={row().rowTestId}
        role="button"
        accessibilityLabel={`查看详情：${row().displayName}`}
        onPress={() => props.onOpen(row().id)}
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          paddingVertical: SPACE_2,
          paddingHorizontal: SPACE_1,
          borderRadius: RADIUS_INNER,
          backgroundColor: "transparent",
        }}
        hoverStyle={{
          backgroundColor: row().completed ? p().subtleCellBg : p().cardHoverBg,
        }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {row().title}
            </Text>
            <If when={row().version != null}>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`v${row().version ?? ""}`}
              </Text>
            </If>
            <If when={row().stageBadge != null}>
              <PillBadge
                testID={`achievement-row-stage-${row().id}`}
                label={row().stageBadge ?? ""}
                tone="neutral"
              />
            </If>
            <If when={row().hidden}>
              <PillBadge
                testID={`achievement-row-hidden-${row().id}`}
                label="隐藏"
                tone="neutral"
              />
            </If>
            <If when={row().commission}>
              <PillBadge
                testID={`achievement-row-commission-${row().id}`}
                label="委托任务"
                tone="neutral"
              />
            </If>
            <If when={row().completed}>
              <View
                testID={`achievement-row-done-${row().id}`}
                style={{
                  width: 16,
                  height: 16,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Icon markup={ICON_CHECK} color={p().positiveBadgeInk} size={16} />
              </View>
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
            <Text
              style={{
                flex: 1,
                minWidth: 0,
                fontSize: BODY,
                color: p().mutedInk,
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {secondaryText()}
            </Text>
            <If when={row().completed}>
              <Text
                testID={`achievement-row-source-${row().id}`}
                style={{
                  flexShrink: 0,
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                }}
              >
                {sourceLine()}
              </Text>
            </If>
            <If when={!row().completed && row().progressLabel != null}>
              <Text
                testID={`achievement-row-progress-${row().id}`}
                style={{
                  flexShrink: 0,
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {row().progressLabel ?? ""}
              </Text>
            </If>
          </View>
        </View>
        <If when={row().reward != null}>
          <View
            testID={`achievement-row-reward-${row().id}`}
            style={{
              width: 64,
              flexShrink: 0,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "flex-end",
              gap: SPACE_1,
            }}
          >
            <AchievementIcon
              kind="item"
              id={() => PRIMOGEM_ID}
              testId={`achievement-row-reward-icon-${row().id}`}
              size={16}
              placeholder={ICON_GEM}
              accessibilityLabel="原石图标"
            />
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "500",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                textAlign: "right",
              }}
            >
              {`${row().reward ?? 0}`}
            </Text>
          </View>
        </If>
      </BaseButton>
    </View>
  );
}

function groupStages(group: () => AchievementGroupProjection): AchievementRowProjection[] {
  const current = group();
  return current.stageRows ?? current.rows;
}

export function AchievementGroupView(props: {
  group: () => AchievementGroupProjection;
  expanded: (group: AchievementGroupProjection) => boolean;
  onToggleExpand: (group: AchievementGroupProjection) => void;
  onToggle: (ids: number[], completed: boolean) => void;
  onOpen: (id: number) => void;
}) {
  const group = () => props.group();
  return (
    <If
      when={group().multiStage}
      else={
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
          <Each of={group().rows} key={(row) => row.id}>
            {(row, index) => (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                <If when={index() > 0}>
                  <Hairline />
                </If>
                <AchievementRowView
                  row={() => row()}
                  onToggle={props.onToggle}
                  onOpen={props.onOpen}
                />
              </View>
            )}
          </Each>
        </View>
      }
    >
      <Collapsible
        testID={group().groupTestId}
        open={props.expanded(group())}
        reveal
        revealSpring={SPRING_DISCLOSURE}
        style={{
          width: "100%",
          minWidth: 0,
        }}
        content={
          <View
            style={{
              width: "100%",
              minWidth: 0,
              paddingTop: SPACE_1,
            }}
          >
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <Each of={group().rows} key={(row) => row.id}>
                {(row, index) => (
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                    <If when={index() > 0}>
                      <Hairline />
                    </If>
                    <AchievementRowView
                      row={() => row()}
                      onToggle={props.onToggle}
                      onOpen={props.onOpen}
                    />
                  </View>
                )}
              </Each>
            </View>
          </View>
        }
      >
        <View
          testID={`achievement-group-header-${group().id}`}
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().subtleCellBg,
            minHeight: 44,
          }}
        >
          <Checkbox
            testID={group().toggleTestId ?? `achievement-group-toggle-${group().id}`}
            accessibilityLabel={group().toggleLabel ?? ""}
            checked={
              group().checked === "true"
                ? true
                : group().checked === "mixed"
                  ? "mixed"
                  : false
            }
            onChange={() =>
              props.onToggle(
                group().toggleIds ?? [],
                group().toggleCompleted ?? !group().allCompleted,
              )
            }
          />
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {group().title ?? ""}
          </Text>
          <View
            testID={`achievement-group-stages-${group().id}`}
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
              flexShrink: 0,
            }}
          >
            <Each of={groupStages(group)} key={(row) => row.id}>
              {(row) => (
                <PillBadge
                  testID={`achievement-stage-pill-${group().id}-${row().stageNumber ?? 0}`}
                  label={row().stageBadge ?? ""}
                  tone={row().completed ? "positive" : "neutral"}
                />
              )}
            </Each>
          </View>
          <If when={(group().totalReward ?? 0) > 0}>
            <PrimogemAmount
              testID={`achievement-group-reward-${group().id}`}
              value={() => group().totalReward ?? 0}
              size={16}
            />
          </If>
          <IconButton
            testID={`achievement-group-expand-${group().id}`}
            icon={props.expanded(group()) ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN}
            label={
              props.expanded(group())
                ? `收起阶段：${group().title ?? ""}`
                : `展开阶段：${group().title ?? ""}`
            }
            expanded={props.expanded(group())}
            compact
            size={28}
            onPress={() => props.onToggleExpand(group())}
          />
        </View>
      </Collapsible>
    </If>
  );
}

export function AchievementDrawer(props: {
  row: () => AchievementRowProjection;
  group: () => AchievementGroupProjection | null;
  inline: () => boolean;
  open: () => boolean;
  onClosed: () => void;
  onClose: () => void;
  onSelectStage: (row: AchievementRowProjection) => void;
  onOpenLink: (link: AchievementLinkRef) => void;
}) {
  const row = () => props.row();
  const group = () => props.group();
  const inline = () => props.inline();
  const reduced = () => reduceMotion();
  const motion = createMotion(
    reduced()
      ? {}
      : { initial: { opacity: 0, translateX: MOTION_DRAWER_TRAVEL } },
  );
  let generation = 0;
  let wasOpen = false;
  effect(() => {
    const open = props.open();
    if (open === wasOpen) return;
    wasOpen = open;
    const token = ++generation;
    if (open) {
      if (reduced()) {
        motion.opacity.set(1);
        motion.translateX.set(0);
      } else {
        motion.play({
          keyframes: [{ opacity: 1, translateX: 0 }],
          duration: MOTION_DRAWER_ENTER_MS,
          easing: EASE_OUT_STRONG,
        });
      }
      return;
    }
    if (reduced()) {
      props.onClosed();
      return;
    }
    motion
      .play({
        keyframes: [{ opacity: 0, translateX: MOTION_DRAWER_TRAVEL }],
        duration: MOTION_DRAWER_EXIT_MS,
        easing: EASE_OUT_STRONG,
      })
      .then(({ finished }) => {
        if (token !== generation || !finished) return;
        props.onClosed();
      });
  });
  const stages = () => {
    const current = group();
    if (!current || !current.multiStage) return [];
    return current.stageRows ?? current.rows;
  };
  const sourceValue = () =>
    row().completed ? row().completionSource ?? "未知" : "未完成";
  const timeValue = () =>
    row().completed ? row().completionTime ?? "完成时间未知" : "未完成";
  const progressValue = () =>
    row().progressLabel ?? row().metaLine ?? (row().completed ? "已完成" : "尚未完成");
  return (
    <View
      testID="achievement-detail-drawer"
      role="region"
      accessibilityLabel="成就详情"
      style={[
        {
          position: inline() ? "relative" : "absolute",
          top: inline() ? undefined : 0,
          right: inline() ? undefined : 0,
          bottom: inline() ? undefined : 0,
          width: 368,
          height: inline() ? "100%" : undefined,
          flexShrink: 0,
          minWidth: 0,
          zIndex: inline() ? undefined : 2,
          gap: 0,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          overflow: "hidden",
          pointerEvents: props.open() ? "auto" : "none",
        },
        motion.style,
      ]}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_3,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
        }}
      >
        <Text
          role="header"
          accessibilityLevel={2}
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: CARD_HEADING,
            fontWeight: "600",
            color: p().ink,
          }}
        >
          成就详情
        </Text>
        <IconButton
          testID="achievement-detail-close"
          icon={ICON_DISMISS}
          label="关闭详情"
          compact
          onPress={() => {
            props.onClose();
          }}
        />
      </View>
      <Scroll
        testID="achievement-detail-scroll"
        style={{ flex: 1, minWidth: 0, minHeight: 0 }}
        contentStyle={{ padding: SPACE_4, gap: SPACE_3, alignItems: "stretch" }}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Text
            testID="achievement-detail-title"
            role="header"
            accessibilityLevel={3}
            style={{
              fontSize: DETAIL_TITLE,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {row().displayName}
          </Text>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <If when={row().version != null}>
              <PillBadge label={`v${row().version ?? ""}`} tone="neutral" />
            </If>
            <If when={row().stageBadge != null}>
              <PillBadge label={row().stageBadge ?? ""} tone="neutral" />
            </If>
            <If when={row().hidden}>
              <PillBadge label="隐藏" tone="neutral" />
            </If>
            <If when={row().commission}>
              <PillBadge
                testID="achievement-detail-commission"
                label="委托任务"
                tone="neutral"
              />
            </If>
            <If when={row().completed}>
              <PillBadge
                testID="achievement-detail-done"
                label={row().badgeLabel ?? "已完成"}
                tone="positive"
              />
            </If>
          </View>
        </View>
        <If when={row().description != null}>
          <Text
            testID="achievement-detail-description"
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              color: p().bodyInk,
            }}
          >
            {row().description ?? ""}
          </Text>
        </If>
        <Hairline />
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>完成奖励</Text>
          <If
            when={row().reward != null}
            else={
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>无原石奖励</Text>
            }
          >
            <PrimogemAmount
              testID="achievement-detail-reward"
              value={() => row().reward ?? 0}
              size={18}
            />
          </If>
        </View>
        <If when={stages().length > 0}>
          <View
            testID="achievement-detail-stages"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <Text style={{ fontSize: META, color: p().mutedInk }}>阶段联动</Text>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_1,
              }}
            >
              <Each of={stages()} key={(stage) => stage.id}>
                {(stage) => (
                  <FilterChip
                    testID={`achievement-detail-stage-${stage().id}`}
                    label={`${stage().stageBadge ?? ""}${stage().completed ? " · 已完成" : ""}`}
                    selected={stage().id === row().id}
                    onPress={() => {
                      if (stage().id !== row().id) props.onSelectStage(stage());
                    }}
                  />
                )}
              </Each>
            </View>
            <PropertyRow
              variant="compact"
              label="阶段进度"
              value={`${group()?.completed ?? 0}/${group()?.total ?? 0} 阶段`}
              testID="achievement-detail-group-progress"
            />
          </View>
        </If>
        <Hairline />
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <PropertyRow
            variant="compact"
            label="来源"
            value={sourceValue()}
            testID="achievement-detail-source"
            valueTestID="achievement-detail-source-value"
          />
          <PropertyRow
            variant="compact"
            label="完成时间"
            value={timeValue()}
            testID="achievement-detail-completion-time"
            valueTestID="achievement-detail-completion-time-value"
          />
          <PropertyRow
            variant="compact"
            label="进度"
            value={progressValue()}
            testID="achievement-detail-progress"
            valueTestID="achievement-detail-progress-value"
          />
        </View>
        <Hairline />
        <If
          when={row().link}
          else={
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              {row().missingText ?? "暂无对应资料"}
            </Text>
          }
        >
          {(link) => (
            <BaseButton
              testID={link().testId}
              role="button"
              accessibilityLabel="在游戏资料库中打开"
              onPress={() => props.onOpenLink(link())}
              style={{
                width: "100%",
                minWidth: 0,
                minHeight: 36,
                paddingHorizontal: SPACE_3,
                paddingVertical: SPACE_2,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().subtleCellBorder,
                backgroundColor: p().subtleBadgeBg,
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "center",
                gap: SPACE_2,
              }}
              hoverStyle={{
                backgroundColor: p().secondaryHoverBg,
                borderColor: p().border,
              }}
              activeStyle={{ backgroundColor: p().controlHoverBg }}
              focusVisibleStyle={focusRing()}
            >
              <Text
                style={{
                  fontSize: CONTROL,
                  fontWeight: "500",
                  color: p().ink,
                }}
              >
                在游戏资料库中打开
              </Text>
            </BaseButton>
          )}
        </If>
      </Scroll>
    </View>
  );
}
