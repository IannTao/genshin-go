//! Shared encyclopedia presentation primitives composed from the design system.

import type { JSX, StyleProp, ViewStyle } from "nsh";

import { Text, View, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  Card,
  CardHeading,
  FilterChip,
  Icon,
  PillBadge,
  RarityIcon,
  focusRing,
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
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
} from "../design/spacing";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../design/motion";
import { p } from "../design/tokens";
import { BODY, META } from "../design/typography";
import { loadEncyclopediaIcon } from "./bridge";
import type {
  ChipRef,
  EncyclopediaCategoryKey,
  EncyclopediaIconKind,
  LinkRef,
} from "./types";

export function motionMs(ms: number): number {
  return reduceMotion() ? MOTION_NONE_MS : ms;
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

/** Entry image slot with the official cached icon or a rarity-tinted placeholder. */
export function EntryImage(props: {
  category: EncyclopediaCategoryKey;
  slug: string;
  size: number;
  width?: number;
  height?: number;
  rarity?: number | null;
  slot?: string;
  kind?: EncyclopediaIconKind;
  iconName?: string;
  element?: string;
  configId?: string;
  accessibilityLabel?: string;
  testID?: string;
}) {
  const cached = signal<string | null>(null);
  const kind = props.kind ?? "entry";
  effect(() => {
    let active = true;
    loadEncyclopediaIcon({
      category: props.category,
      slug: props.slug,
      kind,
      slot: props.slot,
      iconName: props.iconName,
      element: props.element,
      configId: props.configId,
    })
      .then((path) => {
        if (active && path) cached.set(path);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });
  const suffix = props.testID ?? `encyclopedia-image-${props.category}-${props.slug}`;
  return (
    <RarityIcon
      rarity={props.rarity}
      size={props.size}
      width={props.width}
      height={props.height}
      src={cached()}
      placeholder={kind === "ability" ? ICON_SPARKLES : placeholderIcon(props.category)}
      testID={suffix}
      imageTestID={`${suffix}-loaded`}
      placeholderTestID={`${suffix}-placeholder`}
      accessibilityLabel={props.accessibilityLabel}
    />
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
    <FilterChip
      label={props.label}
      testID={props.testID}
      selected={props.selected}
      onPress={props.onPress}
    />
  );
}

/** One borderless nested detail block using the shared subtle cell surface. */
export function NestedCard(props: { testID?: string; children?: JSX.Element }) {
  return (
    <Card nested testID={props.testID} style={{ padding: SPACE_2, gap: SPACE_1 }}>
      {props.children}
    </Card>
  );
}

/** Detail section card with a 16px heading. */
export function SectionCard(props: {
  testID: string;
  title: string;
  actions?: JSX.Element;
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
        <CardHeading>{props.title}</CardHeading>
        {props.actions}
      </View>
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

export function PlainChip(props: { label: string; testID?: string | null }) {
  return (
    <View
      testID={props.testID ?? undefined}
      style={{
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().subtleCellBg,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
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
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        transitionProperty: "background-color",
        transitionDuration: motionMs(MOTION_HOVER_MS),
      }}
      hoverStyle={{ backgroundColor: p().controlHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text style={{ fontSize: META, fontWeight: "500", color: p().ink }}>
        {props.label}
      </Text>
    </BaseButton>
  );
}

/** Renders one projected chip (linked or plain) with a rarity-tinted icon slot. */
export function ChipItem(props: {
  chip: ChipRef;
  onLink: (target: LinkRef) => void;
}) {
  const target = props.chip.target;
  const content = (
    <>
      <If
        when={target}
        else={
          <RarityIcon
            rarity={props.chip.rarity}
            size={24}
            placeholder={ICON_PACKAGE}
            accessibilityLabel={props.chip.label}
          />
        }
      >
        {(link) => (
          <EntryImage
            category={link().category}
            slug={link().slug}
            size={24}
            rarity={props.chip.rarity ?? null}
            accessibilityLabel={props.chip.label}
          />
        )}
      </If>
      <Text
        style={{
          fontSize: META,
          fontWeight: "500",
          color: p().ink,
          fontVariant: ["tabular-nums"],
          minWidth: 0,
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {props.chip.label}
      </Text>
    </>
  );
  if (target) {
    return (
      <BaseButton
        testID={props.chip.testId ?? undefined}
        accessibilityLabel={props.chip.label}
        onPress={() => props.onLink(target)}
        style={{
          minHeight: 32,
          minWidth: 0,
          maxWidth: "100%",
          paddingLeft: SPACE_1,
          paddingRight: SPACE_2,
          paddingVertical: SPACE_1,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          transitionProperty: "background-color",
          transitionDuration: motionMs(MOTION_HOVER_MS),
        }}
        hoverStyle={{ backgroundColor: p().cardHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        {content}
      </BaseButton>
    );
  }
  return (
    <View
      testID={props.chip.testId ?? undefined}
      style={{
        minHeight: 32,
        minWidth: 0,
        maxWidth: "100%",
        paddingLeft: SPACE_1,
        paddingRight: SPACE_2,
        paddingVertical: SPACE_1,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        transitionProperty: "background-color",
        transitionDuration: motionMs(MOTION_HOVER_MS),
      }}
    >
      {content}
    </View>
  );
}

/** Row of wrapping icon chips. */
export function ChipRow(props: {
  chips: ChipRef[];
  onLink: (target: LinkRef) => void;
  emptyText?: string;
}) {
  if (props.chips.length === 0) {
    if (props.emptyText) {
      return (
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.emptyText}</Text>
      );
    }
    return <></>;
  }
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        gap: SPACE_2,
      }}
    >
      <Each of={props.chips} key="index">
        {(chip) => <ChipItem chip={chip()} onLink={props.onLink} />}
      </Each>
    </View>
  );
}

/** Neutral positive micro-badge with only the shared green check icon tinted. */
export function OwnedBadge(props: { label: string; testID?: string }) {
  return <PillBadge testID={props.testID} label={props.label} tone="positive" />;
}

/** Ability icon slot using one official skill/passive/constellation asset name. */
export function AbilityIcon(props: {
  category: EncyclopediaCategoryKey;
  slug: string;
  iconName: string;
  element?: string;
  testID: string;
  size?: number;
  rarity?: number | null;
  accessibilityLabel?: string;
}) {
  return (
    <EntryImage
      category={props.category}
      slug={props.slug}
      kind="ability"
      iconName={props.iconName}
      element={props.element}
      size={props.size ?? 36}
      rarity={props.rarity ?? null}
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

/** One keyword-highlighted text line for the instant search stream. */
export function HighlightedText(props: {
  text: string;
  query: string;
  testID?: string;
  muted?: boolean;
  bold?: boolean;
}) {
  const segments = () => {
    const terms = props
      .query
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter((term) => term.length > 0);
    if (terms.length === 0 || props.text.length === 0) {
      return [{ text: props.text, match: false }];
    }
    const lower = props.text.toLowerCase();
    const ranges: Array<[number, number]> = [];
    for (const term of terms) {
      let start = 0;
      while (start < lower.length) {
        const found = lower.indexOf(term, start);
        if (found < 0) break;
        ranges.push([found, found + term.length]);
        start = found + term.length;
      }
    }
    if (ranges.length === 0) return [{ text: props.text, match: false }];
    ranges.sort((left, right) => left[0] - right[0]);
    const merged: Array<[number, number]> = [];
    for (const range of ranges) {
      const last = merged[merged.length - 1];
      if (last && range[0] <= last[1]) {
        last[1] = Math.max(last[1], range[1]);
      } else {
        merged.push([...range] as [number, number]);
      }
    }
    const output: Array<{ text: string; match: boolean }> = [];
    let cursor = 0;
    for (const [start, end] of merged) {
      if (start > cursor) output.push({ text: props.text.slice(cursor, start), match: false });
      output.push({ text: props.text.slice(start, end), match: true });
      cursor = end;
    }
    if (cursor < props.text.length) output.push({ text: props.text.slice(cursor), match: false });
    return output;
  };
  return (
    <View
      style={{
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
      }}
    >
      <Each of={segments()} key="index">
        {(segment) => (
          <Text
            testID={segment().match ? "encyclopedia-search-highlight" : undefined}
            style={{
              fontSize: META,
              fontWeight: segment().match || props.bold ? "500" : "400",
              color: segment().match
                ? p().ink
                : props.muted
                  ? p().mutedInk
                  : p().bodyInk,
              backgroundColor: segment().match ? p().highlightBadgeBg : "transparent",
              borderRadius: segment().match ? RADIUS_INNER : undefined,
              paddingHorizontal: segment().match ? MICRO : undefined,
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {segment().text}
          </Text>
        )}
      </Each>
    </View>
  );
}
