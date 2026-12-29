//! Shared inventory visuals: cached item icons, owner avatars, the full-icon
//! artifact set popover, substat growth bars and the permanent detail inspector.

import type { ViewRef } from "nsh";
import { Scroll, Text, View, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  Avatar,
  Hairline,
  Icon,
  ICON_SMALL,
  PillBadge,
  Popover,
  ProgressBar,
  PropertyRow,
  QuietLink,
  RarityBadge,
  RarityIcon,
  focusRing,
  type BadgeTone,
} from "../design/components";
import {
  ICON_CHECK,
  ICON_CHEVRON_DOWN,
  ICON_GEM,
  ICON_PACKAGE,
  ICON_SWORD,
} from "../design/icons";
import {
  CONTROL_HEIGHT,
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_CONTROL_PADDING_X,
} from "../design/spacing";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../design/motion";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";
import { loadInventoryIcon } from "./bridge";
import type {
  InventoryArtifactDetail,
  InventoryIconRequest,
  InventoryInspectorItem,
  InventoryLinkRef,
  InventorySetOption,
} from "./types";

const iconPathCache = new Map<string, string | null>();

function cacheKey(icon: InventoryIconRequest): string {
  return `${icon.category}|${icon.key}|${icon.slot ?? ""}`;
}

function kindIcon(kind: string): string {
  switch (kind) {
    case "weapon":
      return ICON_SWORD;
    case "artifact":
      return ICON_GEM;
    default:
      return ICON_PACKAGE;
  }
}

export function itemKindLabel(kind: string): string {
  switch (kind) {
    case "weapon":
      return "武器";
    case "artifact":
      return "圣遗物";
    default:
      return "材料";
  }
}

/** Fixed-size official item image with a rarity-tinted shared placeholder. */
export function ItemIcon(props: {
  icon: InventoryIconRequest | null;
  testId: string;
  kind: string;
  rarity: number;
  size?: number;
  accessibilityLabel?: string;
}) {
  const initialKey = props.icon ? cacheKey(props.icon) : null;
  const cached = signal<string | null>(
    initialKey ? iconPathCache.get(initialKey) ?? null : null,
  );
  effect(() => {
    const icon = props.icon;
    let active = true;
    if (!icon) {
      Promise.resolve().then(() => {
        if (active) cached.set(null);
      });
      return () => {
        active = false;
      };
    }
    const key = cacheKey(icon);
    const existing = iconPathCache.get(key);
    if (existing !== undefined) {
      Promise.resolve().then(() => {
        if (active) cached.set(existing);
      });
      return () => {
        active = false;
      };
    }
    Promise.resolve().then(() => {
      if (active) cached.set(null);
    });
    loadInventoryIcon(icon)
      .then((path) => {
        const resolved = path ?? null;
        iconPathCache.set(key, resolved);
        if (active) cached.set(resolved);
      })
      .catch(() => {
        iconPathCache.set(key, null);
      });
    return () => {
      active = false;
    };
  });
  return (
    <RarityIcon
      rarity={props.rarity}
      size={props.size ?? 40}
      src={cached()}
      placeholder={kindIcon(props.kind)}
      testID={props.testId}
      imageTestID={`${props.testId}-image`}
      placeholderTestID={`${props.testId}-placeholder`}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

/** Character avatar projected from one cached official character icon. */
export function OwnerAvatar(props: {
  icon: InventoryIconRequest | null;
  size?: number;
  testID?: string;
  accessibilityLabel?: string;
}) {
  const initialKey = props.icon ? cacheKey(props.icon) : null;
  const cached = signal<string | null>(
    initialKey ? iconPathCache.get(initialKey) ?? null : null,
  );
  effect(() => {
    const icon = props.icon;
    let active = true;
    if (!icon) {
      Promise.resolve().then(() => {
        if (active) cached.set(null);
      });
      return () => {
        active = false;
      };
    }
    const key = cacheKey(icon);
    const existing = iconPathCache.get(key);
    if (existing !== undefined) {
      Promise.resolve().then(() => {
        if (active) cached.set(existing);
      });
      return () => {
        active = false;
      };
    }
    Promise.resolve().then(() => {
      if (active) cached.set(null);
    });
    loadInventoryIcon(icon)
      .then((path) => {
        const resolved = path ?? null;
        iconPathCache.set(key, resolved);
        if (active) cached.set(resolved);
      })
      .catch(() => {
        iconPathCache.set(key, null);
      });
    return () => {
      active = false;
    };
  });
  return (
    <Avatar
      size={props.size ?? 24}
      src={cached()}
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel ?? "装备角色头像"}
    />
  );
}

/** Small owner avatar + display name used on cards, tables, rules and rows. */
export function OwnerBadge(props: {
  name: string;
  icon: InventoryIconRequest | null;
  testID?: string;
  size?: number;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
      }}
    >
      <OwnerAvatar
        icon={props.icon}
        size={props.size ?? 20}
        accessibilityLabel={`${props.name} 头像`}
      />
      <Text
        style={{
          fontSize: META,
          color: p().bodyInk,
          minWidth: 0,
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {props.name}
      </Text>
    </View>
  );
}

function SetOptionRow(props: {
  testID: string;
  label: string;
  count: number;
  selected: boolean;
  icon: InventoryIconRequest | null;
  showIcon: boolean;
  onPress: () => void;
}) {
  return (
    <BaseButton
      testID={props.testID}
      role="option"
      selected={props.selected}
      accessibilityLabel={`${props.label} ${props.count} 件`}
      accessibilityState={{ selected: props.selected }}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: CONTROL_HEIGHT,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_INNER,
        backgroundColor: props.selected ? p().navActiveBg : "transparent",
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
      }}
      hoverStyle={{
        backgroundColor: props.selected ? p().navActiveBg : p().controlHoverBg,
      }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <View
        style={{
          width: 24,
          height: 24,
          flexShrink: 0,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <If when={props.showIcon}>
          <ItemIcon
            icon={props.icon}
            testId={`${props.testID}-icon`}
            kind="artifact"
            rarity={5}
            size={24}
            accessibilityLabel={`${props.label} 生之花图标`}
          />
        </If>
      </View>
      <Text
        style={{
          flex: 1,
          minWidth: 0,
          fontSize: BODY,
          fontWeight: props.selected ? "500" : "400",
          color: props.selected ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {props.label}
      </Text>
      <Text
        testID={`${props.testID}-count`}
        style={{
          flexShrink: 0,
          fontSize: META,
          color: props.selected ? p().navActiveInk : p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${props.count} 件`}
      </Text>
      <View
        testID={`${props.testID}-check-slot`}
        style={{
          width: 14,
          height: 14,
          flexShrink: 0,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <If when={props.selected}>
          <View testID={`${props.testID}-check`}>
            <Icon markup={ICON_CHECK} color={p().navActiveInk} size={ICON_SMALL} />
          </View>
        </If>
      </View>
    </BaseButton>
  );
}

/**
 * Custom artifact set filter dropdown built on the shared Popover. The trigger
 * mirrors the selected set's flower icon; the menu pins "全部套装" above a
 * divider and renders every set's flower icon, count and selected check.
 */
export function SetFilterPopover(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  value: string;
  options: readonly InventorySetOption[];
  totalCount: number;
  onChange: (key: string) => void;
}) {
  const anchor = signal<ViewRef | null>(null);
  const selected = () =>
    props.options.find((option) => option.key === props.value) ?? null;
  const selectedLabel = () => selected()?.label ?? "套装";
  const open = () => props.open;
  const choose = (key: string) => {
    props.onChange(key);
    props.onOpenChange(false);
  };
  return (
    <View style={{ minWidth: 0, flexShrink: 0 }}>
      <BaseButton
        ref={(node) => {
          anchor.set(node);
        }}
        testID="inventory-set-filter"
        role="combobox"
        accessibilityLabel="套装筛选"
        expanded={open()}
        hasPopup
        accessibilityState={{ expanded: open(), hasPopup: true }}
        onPress={() => props.onOpenChange(!open())}
        style={{
          height: TOOLBAR_CONTROL_HEIGHT,
          minWidth: 148,
          maxWidth: 240,
          paddingHorizontal: TOOLBAR_CONTROL_PADDING_X,
          paddingVertical: 0,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: open() ? p().focusRing : p().border,
          backgroundColor: p().card,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        }}
        hoverStyle={{
          backgroundColor: p().buttonHoverBg,
          borderColor: open() ? p().focusRing : p().mutedInk,
        }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <If when={selected()}>
            <ItemIcon
              icon={selected()?.icon ?? null}
              testId="inventory-set-filter-icon"
              kind="artifact"
              rarity={selected()?.rarity ?? 5}
              size={20}
              accessibilityLabel={`${selectedLabel()} 生之花图标`}
            />
          </If>
          <Text
            style={{
              flexShrink: 1,
              minWidth: 0,
              fontSize: META,
              fontWeight: "500",
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {selectedLabel()}
          </Text>
        </View>
        <View style={{ flexShrink: 0, alignItems: "center", justifyContent: "center" }}>
          <Icon markup={ICON_CHEVRON_DOWN} color={p().mutedInk} size={ICON_SMALL} />
        </View>
      </BaseButton>
      <Popover
        open={open()}
        onOpenChange={props.onOpenChange}
        anchor={anchor()}
        label="套装筛选"
        testID="inventory-set-popover"
        placement="bottom"
        align="start"
        offset={4}
        width={300}
        padding={SPACE_1}
        style={{ gap: MICRO }}
      >
        <Scroll
          testID="inventory-set-popover-scroll"
          style={{ width: "100%", minWidth: 0, maxHeight: 320 }}
          contentStyle={{ gap: MICRO }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: MICRO }}>
            <SetOptionRow
              testID="inventory-set-option-all"
              label="全部套装"
              count={props.totalCount}
              selected={props.value === "all"}
              icon={null}
              showIcon={false}
              onPress={() => choose("all")}
            />
            <Hairline />
            <Each of={props.options} key={(option) => option.key}>
              {(option) => (
                <SetOptionRow
                  testID={option().testId}
                  label={option().label}
                  count={option().count}
                  selected={props.value === option().key}
                  icon={option().icon}
                  showIcon
                  onPress={() => choose(option().key)}
                />
              )}
            </Each>
          </View>
        </Scroll>
      </Popover>
    </View>
  );
}

function badgeTone(tone: string): BadgeTone {
  switch (tone) {
    case "accent":
      return "accent";
    case "positive":
      return "positive";
    case "negative":
      return "negative";
    case "info":
      return "info";
    case "warning":
      return "warning";
    case "highlight":
      return "highlight";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}

/** Compact four-substat growth distribution for detail surfaces. */
export function SubstatDistribution(props: {
  detail: InventoryArtifactDetail;
  testID: string;
}) {
  const detail = () => props.detail;
  return (
    <View
      testID={props.testID}
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
    >
      <If when={detail().initialLabel != null}>
        <Text
          testID={`${props.testID}-initial`}
          style={{
            fontSize: META,
            fontWeight: "500",
            color: p().bodyInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {detail().initialLabel ?? ""}
        </Text>
      </If>
      <Each of={detail().substats} key={(stat) => stat.key}>
        {(stat) => {
          const growth = () => stat().growthCount ?? 0;
          return (
            <View
              style={{
                width: "100%",
                minWidth: 0,
                gap: SPACE_1,
              }}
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
                <Text style={{ fontSize: BODY, color: p().bodyInk, minWidth: 0 }}>
                  {stat().label}
                </Text>
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: SPACE_2,
                    flexShrink: 0,
                  }}
                >
                  <Text
                    style={{
                      fontSize: BODY,
                      fontWeight: "500",
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {stat().value}
                  </Text>
                  <If when={stat().growthCount != null}>
                    <Text
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {`成长 ${growth()} 次`}
                    </Text>
                  </If>
                </View>
              </View>
              <If when={stat().growthCount != null}>
                <ProgressBar
                  thin
                  value={growth() / 5}
                  tone={growth() >= 4 ? "warning" : "accent"}
                  label={`${stat().label} 成长次数`}
                  testID={`${props.testID}-growth-${stat().key}`}
                />
              </If>
            </View>
          );
        }}
      </Each>
      <If when={detail().unactivated.length > 0}>
        <Each of={detail().unactivated} key={(stat) => stat.key}>
          {(stat) => (
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {stat().text}
            </Text>
          )}
        </Each>
      </If>
    </View>
  );
}

/** Permanent right-side master-detail inspector for the selected item. */
export function ItemInspector(props: {
  item: InventoryInspectorItem | null;
  onOpenDetail: (link: InventoryLinkRef) => void;
}) {
  const item = () => props.item;
  return (
    <View
      testID="inventory-inspector"
      style={{
        width: 360,
        maxWidth: "100%",
        minWidth: 0,
        flexShrink: 0,
        alignSelf: "flex-start",
        padding: SPACE_4,
        gap: SPACE_3,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
    >
      <If
        when={item()}
        else={
          <Text testID="inventory-inspector-empty" style={{ fontSize: BODY, color: p().mutedInk }}>
            选择任意物品查看详情
          </Text>
        }
      >
        {(current) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "flex-start",
                gap: SPACE_3,
              }}
            >
              <ItemIcon
                icon={current().icon}
                testId="inventory-inspector-icon"
                kind={current().kind}
                rarity={current().rarity}
                size={64}
                accessibilityLabel={`${current().name} · ${itemKindLabel(current().kind)}`}
              />
              <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                <Text
                  testID="inventory-inspector-name"
                  style={{
                    fontSize: CARD_HEADING,
                    fontWeight: "600",
                    color: p().ink,
                    minWidth: 0,
                  }}
                >
                  {current().name}
                </Text>
                <Text
                  testID="inventory-inspector-subtitle"
                  style={{
                    fontSize: BODY,
                    color: p().bodyInk,
                    fontVariant: ["tabular-nums"],
                    minWidth: 0,
                  }}
                >
                  {current().subtitle}
                </Text>
                <View
                  style={{
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <PillBadge label={itemKindLabel(current().kind)} />
                  <If when={current().rarity > 0}>
                    <RarityBadge rarity={current().rarity} />
                  </If>
                </View>
              </View>
            </View>
            <Hairline />
            <If when={current().ownerName}>
              <View
                testID="inventory-inspector-owner"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <OwnerAvatar
                  icon={current().ownerIcon}
                  size={28}
                  accessibilityLabel={`${current().ownerName ?? ""} 头像`}
                />
                <Text
                  style={{
                    fontSize: BODY,
                    color: p().bodyInk,
                    minWidth: 0,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`装备于 ${current().ownerName ?? ""}`}
                </Text>
              </View>
            </If>
            <If when={current().slotLabel}>
              <PropertyRow
                variant="compact"
                label="部位"
                value={current().slotLabel ?? ""}
                tabular={false}
              />
            </If>
            <If when={current().mainStatText}>
              <PropertyRow
                variant="compact"
                label="主词条"
                value={current().mainStatText ?? ""}
                tabular={false}
              />
            </If>
            <If when={current().kind === "material"}>
              <PropertyRow
                variant="compact"
                label="数量"
                value={current().detail ?? ""}
              />
            </If>
            <If when={current().kind !== "material" && current().detail != null}>
              <PropertyRow
                variant="compact"
                label="状态"
                value={current().detail ?? ""}
                tabular={false}
              />
            </If>
            <If when={current().artifact}>
              {(detail) => (
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    gap: SPACE_2,
                    padding: SPACE_3,
                    borderRadius: RADIUS_INNER,
                    backgroundColor: p().subtleCellBg,
                  }}
                >
                  <SubstatDistribution
                    detail={detail()}
                    testID="inventory-inspector-substats"
                  />
                </View>
              )}
            </If>
            <If when={current().conclusion}>
              {(conclusion) => (
                <View
                  testID="inventory-inspector-conclusion"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    gap: SPACE_2,
                    padding: SPACE_3,
                    borderRadius: RADIUS_INNER,
                    backgroundColor: p().subtleCellBg,
                  }}
                >
                  <View
                    style={{
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <PillBadge
                      label={conclusion().label}
                      tone={badgeTone(conclusion().tone)}
                    />
                    <If when={conclusion().targetLabel != null}>
                      <Text
                        style={{
                          fontSize: META,
                          color: p().bodyInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {conclusion().targetLabel ?? ""}
                      </Text>
                    </If>
                  </View>
                  <If when={conclusion().scoreText != null}>
                    <Text
                      style={{
                        fontSize: META,
                        color: p().bodyInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {conclusion().scoreText ?? ""}
                    </Text>
                  </If>
                  <Each of={conclusion().rules} key={(rule) => `${rule.kind}-${rule.text}`}>
                    {(rule) => (
                      <Text style={{ fontSize: BODY, color: p().bodyInk, minWidth: 0 }}>
                        {rule().text}
                      </Text>
                    )}
                  </Each>
                </View>
              )}
            </If>
            <If
              when={current().link}
              else={
                <Text style={{ fontSize: META, color: p().mutedInk }}>
                  {current().missingText ?? "暂无对应资料"}
                </Text>
              }
            >
              {(link) => (
                <QuietLink
                  testID="inventory-inspector-link"
                  label="查看资料"
                  onPress={() => props.onOpenDetail(link())}
                />
              )}
            </If>
          </View>
        )}
      </If>
    </View>
  );
}
