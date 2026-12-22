//! Shared presentation primitives for the TSX owned-character page.

import type { JSX } from "nsh";
import { Image, Text, View, effect, signal } from "nsh";
import { AlertBanner, Button, Icon } from "../design/components";
import { ICON_LAYERS, ICON_USER } from "../design/icons";
import { RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, SPACE_4 } from "../design/spacing";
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

/** Official cached icon with the shared neutral placeholder fallback. */
export function ProfileIcon(props: {
  icon: () => IconRef | null;
  testId: string;
  size: number;
  artifact?: boolean;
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
  const iconSize = props.size >= 48 ? 24 : props.size >= 32 ? 20 : 16;
  return (
    <View
      testID={props.testId}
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
            testID={`${props.testId}-placeholder`}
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
              markup={props.artifact ? ICON_LAYERS : ICON_USER}
              color={p().mutedInk}
              size={iconSize}
            />
          </View>
        }
      >
        {(path) => (
          <Image
            testID={`${props.testId}-image`}
            src={path()}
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
      <Text style={{ width: 96, flexShrink: 0, fontSize: META, color: p().mutedInk }}>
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

/** Empty-state card with one concise reason and optional primary action. */
export function EmptyState(props: {
  testID?: string;
  title: string;
  description?: string;
  action?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "flex-start",
        gap: SPACE_2,
        padding: SPACE_4,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
    >
      <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
        {props.title}
      </Text>
      {props.description ? (
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.description}</Text>
      ) : null}
      {props.action}
    </View>
  );
}

/** Compact pager status and available navigation buttons. */
export function PagerRow(props: {
  testID?: string;
  statusTestID: string;
  status: string;
  previous?: { label: string; testID: string; onPress: () => void };
  next?: { label: string; testID: string; onPress: () => void };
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
        gap: SPACE_2,
      }}
    >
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
      {props.previous ? (
        <Button
          testID={props.previous.testID}
          label={props.previous.label}
          variant="secondary"
          onPress={props.previous.onPress}
          style={{ minHeight: 32, paddingHorizontal: SPACE_3, paddingVertical: SPACE_1 }}
        />
      ) : null}
      {props.next ? (
        <Button
          testID={props.next.testID}
          label={props.next.label}
          variant="secondary"
          onPress={props.next.onPress}
          style={{ minHeight: 32, paddingHorizontal: SPACE_3, paddingVertical: SPACE_1 }}
        />
      ) : null}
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

export const SMALL_BUTTON_STYLE = {
  minHeight: 32,
  paddingHorizontal: SPACE_2,
  paddingVertical: SPACE_1,
};
