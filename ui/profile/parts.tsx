//! Shared presentation primitives for the TSX owned-character page.

import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Text, View, effect, signal } from "nsh";
import {
  Card,
  CardHeading,
  PropertyRow,
  RarityIcon,
} from "../design/components";
import { ICON_LAYERS, ICON_USER } from "../design/icons";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { loadProfileIcon } from "./bridge";
import type { IconRef } from "./types";

export function iconLabel(name: string, icon: IconRef | null | undefined): string {
  const rarity = icon?.rarity;
  return rarity != null ? `${name} · ${rarity} 星` : name;
}

/** Official cached icon with a rarity-tinted shared placeholder fallback. */
export function ProfileIcon(props: {
  icon: () => IconRef | null;
  testId: string;
  size: number;
  artifact?: boolean;
  accessibilityLabel?: string;
}) {
  const cached = signal<string | null>(null);
  let lastKey = "";
  effect(() => {
    const ref = props.icon();
    const refKey =
      ref === null
        ? ""
        : ref.kind === "artifact"
          ? `artifact:${ref.setKey}:${ref.slot}:${ref.rarity}`
          : `character:${ref.key}:${ref.configId ?? ""}`;
    if (refKey === lastKey) return;
    lastKey = refKey;
    cached.set(null);
    if (!ref) return;
    let active = true;
    loadProfileIcon(ref)
      .then((path) => {
        if (active && path) cached.set(path);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });
  const rarity = () => props.icon()?.rarity ?? null;
  return (
    <RarityIcon
      rarity={rarity()}
      size={props.size}
      src={cached()}
      placeholder={props.artifact ? ICON_LAYERS : ICON_USER}
      testID={props.testId}
      imageTestID={`${props.testId}-image`}
      placeholderTestID={`${props.testId}-placeholder`}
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
          <CardHeading testID={props.titleTestID}>{props.title}</CardHeading>
          {props.actions}
        </View>
      ) : null}
      {props.children}
    </Card>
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

