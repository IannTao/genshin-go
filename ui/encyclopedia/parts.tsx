//! Shared encyclopedia presentation primitives composed from the design system.

import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Image, Text, View, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  Card,
  CardHeading,
  Icon,
} from "../design/components";
import {
  ICON_ALERT_TRIANGLE,
  ICON_COMPASS,
  ICON_HEART,
  ICON_LAYERS,
  ICON_PACKAGE,
  ICON_SPARKLES,
  ICON_STAR,
  ICON_TROPHY,
  ICON_USER,
} from "../design/icons";
import {
  CONTROL_HEIGHT,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";
import { loadEncyclopediaIcon } from "./bridge";
import type { ChipRef, EncyclopediaCategoryKey, LinkRef } from "./types";

export function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

export function motionMs(ms: number): number {
  return reduceMotion() ? 0 : ms;
}

export function placeholderIcon(category: string): string {
  switch (category) {
    case "characters":
      return ICON_USER;
    case "weapons":
      return ICON_STAR;
    case "artifact-sets":
      return ICON_LAYERS;
    case "materials":
      return ICON_PACKAGE;
    case "domains":
      return ICON_COMPASS;
    case "enemies":
      return ICON_ALERT_TRIANGLE;
    case "foods":
      return ICON_HEART;
    case "crafts":
      return ICON_SPARKLES;
    case "achievements":
    case "achievement-groups":
      return ICON_TROPHY;
    default:
      return ICON_PACKAGE;
  }
}

/** Entry image slot with the official cached icon or a neutral shared placeholder. */
export function EntryImage(props: {
  category: EncyclopediaCategoryKey;
  slug: string;
  size: number;
}) {
  const cached = signal<string | null>(null);
  effect(() => {
    let active = true;
    loadEncyclopediaIcon(props.category, props.slug)
      .then((path) => {
        if (active && path) cached.set(path);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });
  const iconSize = props.size >= 48 ? 24 : props.size >= 32 ? 20 : 16;
  const suffix = `${props.category}-${props.slug}`;
  return (
    <View
      testID={`encyclopedia-image-${suffix}`}
      style={{
        width: props.size,
        height: props.size,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <If
        when={cached()}
        else={
          <View
            testID={`encyclopedia-image-placeholder-${suffix}`}
            style={{
              width: props.size,
              height: props.size,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: RADIUS_CONTROL,
              backgroundColor: p().control,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Icon
              markup={placeholderIcon(props.category)}
              color={p().mutedInk}
              size={iconSize}
            />
          </View>
        }
      >
        {(path) => (
          <Image
            src={path()}
            testID={`encyclopedia-image-loaded-${suffix}`}
            style={{
              width: props.size,
              height: props.size,
              borderRadius: RADIUS_CONTROL,
            }}
          />
        )}
      </If>
    </View>
  );
}

/** Compact 28px selection chip used for filters and calculation controls. */
export function ChipButton(props: {
  label: string;
  testID?: string;
  selected?: boolean;
  onPress: () => void;
  style?: StyleProp<ViewStyle>;
}) {
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={props.selected}
      accessibilityLabel={props.label}
      accessibilityState={props.selected === undefined ? undefined : { selected: props.selected }}
      onPress={props.onPress}
      style={[
        {
          minHeight: 28,
          paddingHorizontal: SPACE_2,
          paddingVertical: SPACE_1,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: props.selected ? p().navActiveBg : p().card,
          transitionProperty: "background-color",
          transitionDuration: motionMs(120),
        },
        props.style,
      ]}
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

/** One nested detail block with hairline border. */
export function NestedCard(props: { children?: JSX.Element }) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_1,
        padding: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().subtleCellBg,
        borderWidth: 1,
        borderColor: p().subtleCellBorder,
      }}
    >
      {props.children}
    </View>
  );
}

/** Detail section card with a 16px heading. */
export function SectionCard(props: {
  testID: string;
  title: string;
  children?: JSX.Element;
}) {
  return (
    <Card
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <CardHeading>{props.title}</CardHeading>
      {props.children}
    </Card>
  );
}

/** Two-column detail split that follows the shared 480px one-column threshold. */
export function SplitColumns(props: {
  columns: number;
  left: JSX.Element;
  right: JSX.Element;
}) {
  return (
    <View
      testID="encyclopedia-detail-columns"
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
        gap: SPACE_3,
      }}
    >
      <View
        testID="encyclopedia-detail-left"
        style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
      >
        {props.left}
      </View>
      <View
        testID="encyclopedia-detail-right"
        style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
      >
        {props.right}
      </View>
    </View>
  );
}

/** Label/value row with tabular numerals for numbers. */
export function StatRow(props: { label: string; value: string; testID?: string }) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        justifyContent: "space-between",
        alignItems: "center",
        gap: SPACE_2,
        paddingVertical: SPACE_1,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk, minWidth: 0 }}>
        {props.label}
      </Text>
      <Text
        testID={props.testID}
        style={{
          fontSize: BODY,
          fontWeight: "600",
          color: p().ink,
          fontVariant: ["tabular-nums"],
          minWidth: 0,
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

export function PlainChip(props: { label: string; testID?: string | null }) {
  return (
    <View
      testID={props.testID ?? undefined}
      style={{
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().control,
      }}
    >
      <Text style={{ fontSize: META, color: p().ink }}>{props.label}</Text>
    </View>
  );
}

export function LinkChip(props: {
  label: string;
  testID?: string | null;
  onPress: () => void;
}) {
  return (
    <BaseButton
      testID={props.testID ?? undefined}
      accessibilityLabel={props.label}
      onPress={props.onPress}
      style={{
        minHeight: 28,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().control,
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().controlHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text style={{ fontSize: META, color: p().ink }}>{props.label}</Text>
    </BaseButton>
  );
}

/** Renders one projected chip (linked or plain). */
export function ChipItem(props: {
  chip: ChipRef;
  onLink: (target: LinkRef) => void;
}) {
  const target = props.chip.target;
  if (target) {
    return (
      <LinkChip
        label={props.chip.label}
        testID={props.chip.testId}
        onPress={() => props.onLink(target)}
      />
    );
  }
  return <PlainChip label={props.chip.label} testID={props.chip.testId} />;
}

/** Row of wrapping chips. */
export function ChipRow(props: {
  chips: ChipRef[];
  onLink: (target: LinkRef) => void;
  emptyText?: string;
}) {
  if (props.chips.length === 0 && props.emptyText) {
    return (
      <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.emptyText}</Text>
    );
  }
  return (
    <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
      <Each of={props.chips} key="index">
        {(chip) => <ChipItem chip={chip()} onLink={props.onLink} />}
      </Each>
    </View>
  );
}

/** Pagination bar with prev/next buttons and tabular status text. */
export function EncyclopediaPager(props: {
  page: number;
  pageCount: number;
  status: string;
  testID?: string;
  statusTestID?: string;
  prevTestID?: string;
  nextTestID?: string;
  onChange: (page: number) => void;
}) {
  const count = Math.max(1, props.pageCount);
  const current = Math.min(Math.max(props.page, 0), count - 1);
  return (
    <View
      testID={props.testID}
      role="navigation"
      accessibilityLabel="分页"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <BaseButton
        testID={props.prevTestID}
        disabled={current <= 0}
        accessibilityLabel="上一页"
        onPress={() => props.onChange(Math.max(0, current - 1))}
        style={{
          minHeight: CONTROL_HEIGHT,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          alignItems: "center",
          justifyContent: "center",
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        disabledStyle={{ opacity: 0.5 }}
        focusVisibleStyle={focusRing()}
      >
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>上一页</Text>
      </BaseButton>
      <Text
        testID={props.statusTestID}
        style={{
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.status}
      </Text>
      <BaseButton
        testID={props.nextTestID}
        disabled={current >= count - 1}
        accessibilityLabel="下一页"
        onPress={() => props.onChange(Math.min(count - 1, current + 1))}
        style={{
          minHeight: CONTROL_HEIGHT,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          alignItems: "center",
          justifyContent: "center",
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        disabledStyle={{ opacity: 0.5 }}
        focusVisibleStyle={focusRing()}
      >
        <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>下一页</Text>
      </BaseButton>
    </View>
  );
}

/**
 * Empty/unavailable state card shared by list, search and pack errors.
 * `message` is optional and limited to a short actionable reason; never use
 * it to restate the title or teach filtering controls.
 */
export function EmptyPanel(props: {
  testID?: string;
  title: string;
  message?: string;
  action?: JSX.Element;
}) {
  return (
    <Card
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_4,
        gap: SPACE_3,
        alignItems: "flex-start",
      }}
    >
      <Text
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: CARD_HEADING,
          fontWeight: "600",
          color: p().ink,
        }}
      >
        {props.title}
      </Text>
      {props.message ? (
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color: p().mutedInk,
          }}
        >
          {props.message}
        </Text>
      ) : null}
      {props.action ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap" }}>{props.action}</View>
      ) : null}
    </Card>
  );
}
