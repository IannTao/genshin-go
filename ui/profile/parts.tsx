//! Shared presentation primitives for the TSX owned-character page.

import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Image, Text, View, effect, signal } from "nsh";
import {
  Avatar,
  Card,
  CardHeading,
  Icon,
  PropertyRow,
  RarityIcon,
} from "../design/components";
import {
  ICON_ELEMENT_ANEMO,
  ICON_ELEMENT_CRYO,
  ICON_ELEMENT_DENDRO,
  ICON_ELEMENT_ELECTRO,
  ICON_ELEMENT_GEO,
  ICON_ELEMENT_HYDRO,
  ICON_ELEMENT_PYRO,
  ICON_GEM,
  ICON_LAYERS,
  ICON_SWORD,
  ICON_USER,
} from "../design/icons";
import { RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p, rarityIconColors } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { peekProfileIcon, profileIconRefKey, requestProfileIcon } from "./icon_cache";
import type { IconRef } from "./types";

export const ELEMENT_OPTIONS = [
  { key: "Pyro", label: "火", icon: ICON_ELEMENT_PYRO },
  { key: "Hydro", label: "水", icon: ICON_ELEMENT_HYDRO },
  { key: "Anemo", label: "风", icon: ICON_ELEMENT_ANEMO },
  { key: "Electro", label: "雷", icon: ICON_ELEMENT_ELECTRO },
  { key: "Dendro", label: "草", icon: ICON_ELEMENT_DENDRO },
  { key: "Cryo", label: "冰", icon: ICON_ELEMENT_CRYO },
  { key: "Geo", label: "岩", icon: ICON_ELEMENT_GEO },
] as const;

export function elementIconMarkup(elementKey: string): string {
  return ELEMENT_OPTIONS.find((item) => item.key === elementKey)?.icon ?? ICON_GEM;
}

export function iconLabel(name: string, icon: IconRef | null | undefined): string {
  const rarity = icon?.rarity;
  return rarity != null ? `${name} · ${rarity} 星` : name;
}

function isAbilityKind(kind: IconRef["kind"] | "missing"): boolean {
  return kind === "skill" || kind === "passive" || kind === "constellation";
}

function placeholderFor(kind: IconRef["kind"] | "missing", artifact: boolean): string {
  if (artifact || kind === "artifact") return ICON_LAYERS;
  if (kind === "weapon") return ICON_SWORD;
  if (kind === "item") return ICON_GEM;
  if (kind === "character" || kind === "gacha") return ICON_USER;
  return ICON_LAYERS;
}

function useProfileIconPath(icon: () => IconRef | null): () => string | null {
  const cached = signal<string | null>(null);
  let lastKey = "";
  effect(() => {
    const ref = icon();
    const refKey = profileIconRefKey(ref);
    if (refKey === lastKey) return;
    lastKey = refKey;
    const known = peekProfileIcon(ref);
    cached.set(known?.status === "ready" ? known.path : null);
    if (!ref || known) return;
    let active = true;
    requestProfileIcon(ref)
      .then((result) => {
        if (!active) return;
        cached.set(result.status === "ready" ? result.path : null);
      })
      .catch(() => {
        if (active) cached.set(null);
      });
    return () => {
      active = false;
    };
  });
  return cached;
}

/** Official cached icon with a rarity-tinted shared placeholder fallback. */
export function ProfileIcon(props: {
  icon: () => IconRef | null;
  testId: string;
  size?: number;
  width?: number;
  height?: number;
  artifact?: boolean;
  circle?: boolean;
  accessibilityLabel?: string;
}) {
  const cached = useProfileIconPath(props.icon);
  const rarity = () => props.icon()?.rarity ?? null;
  const kind = () => props.icon()?.kind ?? "missing";
  return (
    <RarityIcon
      rarity={rarity()}
      size={props.size ?? 40}
      width={props.width}
      height={props.height}
      src={cached()}
      placeholder={placeholderFor(kind(), props.artifact === true)}
      testID={props.testId}
      imageTestID={`${props.testId}-image`}
      placeholderTestID={`${props.testId}-placeholder`}
      accessibilityLabel={props.accessibilityLabel}
      circle={props.circle}
      ability={isAbilityKind(kind())}
    />
  );
}

/**
 * Tall flexible portrait art slot for the character detail hero column.
 * Displays the official gacha splash illustration (transparent art contained
 * and aligned to the bottom over the rarity-tinted backdrop) and keeps the
 * explicit placeholder state when no verified splash illustration exists.
 */
export function ProfilePortrait(props: {
  icon: () => IconRef | null;
  testId: string;
  minHeight?: number;
  accessibilityLabel?: string;
}) {
  const cached = useProfileIconPath(props.icon);
  const rarity = () => props.icon()?.rarity ?? null;
  const kind = () => props.icon()?.kind ?? "missing";
  const colors = () => rarityIconColors(p(), rarity());
  const label = () => props.accessibilityLabel ?? "角色立绘";
  return (
    <View
      testID={props.testId}
      accessibilityLabel={label()}
      style={{
        flex: 1,
        width: "100%",
        minWidth: 0,
        minHeight: props.minHeight ?? 500,
        alignItems: "center",
        justifyContent: "flex-end",
        position: "relative",
        overflow: "hidden",
        backgroundColor: colors().background,
        borderBottomWidth: 1,
        borderBottomColor: p().border,
      }}
    >
      <If
        when={cached()}
        else={
          <View
            testID={`${props.testId}-placeholder`}
            style={{
              width: "100%",
              flex: 1,
              alignItems: "center",
              justifyContent: "center",
              backgroundColor: colors().background,
            }}
          >
            <Icon
              markup={placeholderFor(kind(), false)}
              color={colors().foreground}
              size={56}
            />
          </View>
        }
      >
        {(src) => (
          <Image
            src={src()}
            testID={`${props.testId}-image`}
            style={{
              width: "100%",
              height: "100%",
              objectFit: "contain",
              objectPosition: "center bottom",
            }}
          />
        )}
      </If>
    </View>
  );
}

/** Circular cached character avatar built on the shared Avatar primitive. */
export function ProfileAvatar(props: {
  icon: () => IconRef | null;
  size?: number;
  testID?: string;
  accessibilityLabel?: string;
  selected?: boolean;
}) {
  const cached = useProfileIconPath(props.icon);
  const rarity = () => props.icon()?.rarity ?? null;
  return (
    <Avatar
      size={props.size ?? 40}
      src={cached()}
      selected={props.selected}
      background={rarityIconColors(p(), rarity()).background}
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

/** Small inline item image with rarity tint used in dense material and weapon rows. */
export function ProfileItemImage(props: {
  icon: () => IconRef | null;
  testId: string;
  size?: number;
  rarity?: number;
  accessibilityLabel?: string;
}) {
  const icon = () => {
    const ref = props.icon();
    if (ref) return props.rarity == null ? ref : { ...ref, rarity: props.rarity };
    return null;
  };
  return (
    <ProfileIcon
      icon={icon}
      testId={props.testId}
      size={props.size ?? 52}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

/**
 * Full-width profile section card: shared `Card` surface with an optional
 * heading/actions row and consistent stretch/gap defaults.
 */
export function ProfileSectionCard(props: {
  testID?: string;
  title?: string;
  titleTestID?: string;
  leading?: JSX.Element;
  titleMeta?: JSX.Element;
  actions?: JSX.Element;
  gap?: number;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <Card
      testID={props.testID}
      style={[
        {
          width: "100%",
          minWidth: 0,
          alignItems: "stretch",
          gap: props.gap ?? SPACE_3,
        },
        props.style,
      ]}
    >
      {props.title ? (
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
              flex: 1,
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            {props.leading}
            <CardHeading testID={props.titleTestID}>{props.title}</CardHeading>
            {props.titleMeta}
          </View>
          {props.actions}
        </View>
      ) : null}
      {props.children}
    </Card>
  );
}

/** Single-row flat toolbar bar on the card surface with wrapped groups. */
export function ProfileToolbar(props: {
  testID?: string;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_3,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
    >
      {props.children}
    </View>
  );
}

/** Horizontal wrapping group inside a ProfileToolbar. */
export function ProfileToolbarGroup(props: {
  testID?: string;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      {props.children}
    </View>
  );
}

/** Inline 12px label paired with one toolbar control on the same row. */
export function ProfileToolbarField(props: {
  label: string;
  testID?: string;
  labelTestID?: string;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <Text
        testID={props.labelTestID}
        style={{ fontSize: META, color: p().mutedInk }}
      >
        {props.label}
      </Text>
      {props.children}
    </View>
  );
}

/** Borderless in-card subgroup using the shared subtle cell surface. */
export function ProfileNestedCard(props: {
  testID?: string;
  gap?: number;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <Card
      nested
      testID={props.testID}
      style={[
        {
          width: "100%",
          minWidth: 0,
          gap: props.gap ?? SPACE_2,
        },
        props.style,
      ]}
    >
      {props.children}
    </Card>
  );
}

/** Labeled 14px value line used across the detail and preset summaries. */
export function Labeled(props: {
  testID: string;
  children: string;
  muted?: boolean;
}) {
  return (
    <View testID={props.testID} style={{ minWidth: 0 }}>
      <Text
        style={{
          fontSize: CONTROL,
          color: props.muted ? p().mutedInk : p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.children}
      </Text>
    </View>
  );
}

function splitDetailLine(line: string): { label: string; value: string } {
  const colon = line.indexOf("：");
  if (colon > 0) {
    return { label: line.slice(0, colon), value: line.slice(colon + 1) };
  }
  const space = line.indexOf(" ");
  if (space > 0) {
    return { label: line.slice(0, space), value: line.slice(space + 1) };
  }
  return { label: "", value: line };
}

/** Detail field delegating to the shared compact stacked PropertyRow. */
export function DetailField(props: { testID: string; line: string }) {
  const parts = () => splitDetailLine(props.line);
  return (
    <View
      testID={props.testID}
      style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
    >
      <If when={parts().label.length > 0}>
        <PropertyRow
          variant="compact"
          layout="stacked"
          label={parts().label}
          value={parts().value}
        />
      </If>
      <If when={parts().label.length === 0 && parts().value.length > 0}>
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {parts().value}
        </Text>
      </If>
    </View>
  );
}

/** Pure seven-element icon glyph button body used by filters and compact rows. */
export function ElementGlyph(props: {
  elementKey: string;
  size?: number;
  color?: string;
}) {
  return (
    <Icon
      markup={elementIconMarkup(props.elementKey)}
      color={props.color ?? p().mutedInk}
      size={props.size ?? 16}
    />
  );
}
