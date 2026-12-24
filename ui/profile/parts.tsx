//! Shared presentation primitives for the TSX owned-character page.

import type { JSX } from "nsh";
import { Text, View, effect, signal } from "nsh";
import { AlertBanner, Button, RarityIcon } from "../design/components";
import { ICON_LAYERS, ICON_USER } from "../design/icons";
import {
  LABEL_SPINE,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { loadProfileIcon } from "./bridge";
import type { IconRef, ProfileNotice } from "./types";

export function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

export function alertTone(tone: string): Tone {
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

export function NoticeBanner(props: {
  testID?: string;
  notice: () => ProfileNotice | null | undefined;
}) {
  return (
    <If when={props.notice()}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={alertTone(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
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

/** Aligned 12px muted label + 14px ink value field for character detail rows. */
export function DetailField(props: { testID: string; line: string }) {
  const parts = () => splitDetailLine(props.line);
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "baseline",
        gap: SPACE_2,
      }}
    >
      <If when={parts().label.length > 0}>
        <Text
          style={{
            width: 56,
            flexShrink: 0,
            fontSize: META,
            color: p().mutedInk,
          }}
        >
          {parts().label}
        </Text>
      </If>
      <Text
        style={{
          flex: 1,
          minWidth: 0,
          fontSize: CONTROL,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {parts().value}
      </Text>
    </View>
  );
}

export function PropertyLine(props: {
  testID?: string;
  label: string;
  value: string;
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
        gap: SPACE_3,
      }}
    >
      <Text style={{ width: LABEL_SPINE, flexShrink: 0, fontSize: META, color: p().mutedInk }}>
        {props.label}
      </Text>
      <Text
        style={{
          flex: 1,
          minWidth: 0,
          fontSize: BODY,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

export function inputStyle(width: number) {
  return {
    width,
    height: 36,
    paddingHorizontal: SPACE_3,
    borderRadius: RADIUS_CONTROL,
    borderWidth: 1,
    borderColor: p().border,
    backgroundColor: p().card,
    color: p().ink,
    fontSize: CONTROL,
    placeholderColor: p().mutedInk,
  };
}
