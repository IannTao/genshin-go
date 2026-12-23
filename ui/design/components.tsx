//! Shared desktop design-system primitives aligned with DESIGN.md.
//!
//! Components compose unstyled `nsh/base` behavior (focus, keyboard and
//! accessibility) with the single semantic palette in `./tokens`.

import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Image, Scroll, Text, View, colorScheme, effect, keymap, reduceMotion } from "nsh";
import { Button as BaseButton, Dialog, Switch as BaseSwitch, Tooltip } from "nsh/base";
import {
  ICON_ALERT_CIRCLE,
  ICON_CHECK_CIRCLE,
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_RIGHT,
  ICON_INFO,
  ICON_USER,
  iconUri,
} from "./icons";
import {
  CONTROL_HEIGHT,
  RADIUS_CAPSULE,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_6,
} from "./spacing";
import { alertColors, p, toneColors, type Tone } from "./tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "./typography";

export const ICON_SMALL = 16;
export const ICON_MEDIUM = 20;
export const ICON_LARGE = 24;

/** Tinted stroked SVG icon rendered from the shared 24x24 set. */
export function Icon(props: { markup: string; color: string; size?: number }) {
  return (
    <Image
      src={iconUri(props.markup)}
      style={{
        width: props.size ?? ICON_MEDIUM,
        height: props.size ?? ICON_MEDIUM,
        tintColor: props.color,
      }}
    />
  );
}

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function buttonColors(variant: "primary" | "secondary" | "danger" | "ghost") {
  const c = p();
  switch (variant) {
    case "primary":
      return {
        background: c.primaryBg,
        border: c.primaryBg,
        text: c.primaryInk,
        hover: c.primaryHoverBg,
        active: c.primaryPressBg,
      };
    case "danger":
      return {
        background: c.dangerSolidBg,
        border: c.dangerSolidBg,
        text: c.dangerSolidInk,
        hover: c.dangerHoverBg,
        active: c.dangerPressBg,
      };
    case "ghost":
      return {
        background: "transparent",
        border: "transparent",
        text: c.ink,
        hover: c.navHoverBg,
        active: c.buttonPressBg,
      };
    default:
      return {
        background: c.card,
        border: c.border,
        text: c.ink,
        hover: c.buttonHoverBg,
        active: c.buttonPressBg,
      };
  }
}

/** Standard 36px desktop button (`primary`, `secondary`, `danger` or `ghost`). */
export function Button(props: {
  label?: string;
  icon?: string;
  variant?: "primary" | "secondary" | "danger" | "ghost";
  disabled?: boolean;
  selected?: boolean;
  expanded?: boolean;
  testID?: string;
  accessibilityLabel?: string;
  tooltip?: string;
  controlRef?: (node: ViewRef | null) => void;
  onPress?: () => void;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <BaseButton
      ref={props.controlRef}
      testID={props.testID}
      disabled={props.disabled}
      selected={props.selected}
      expanded={props.expanded}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      tooltip={
        props.tooltip ? (
          <Tooltip
            delay={150}
            placement="bottom"
            style={{
              backgroundColor: p().tooltipBg,
              borderRadius: RADIUS_CONTROL,
              paddingHorizontal: SPACE_2,
              paddingVertical: SPACE_1,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Text style={{ fontSize: META, color: p().tooltipInk }}>{props.tooltip}</Text>
          </Tooltip>
        ) : undefined
      }
      onPress={props.onPress}
      style={[
        {
          minHeight: CONTROL_HEIGHT,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: buttonColors(props.variant ?? "secondary").border,
          backgroundColor: buttonColors(props.variant ?? "secondary").background,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "center",
          gap: SPACE_2,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        },
        props.style,
      ]}
      hoverStyle={{
        backgroundColor: buttonColors(props.variant ?? "secondary").hover,
        borderColor: buttonColors(props.variant ?? "secondary").border,
      }}
      activeStyle={{
        backgroundColor: buttonColors(props.variant ?? "secondary").active,
        transform: reduceMotion() ? undefined : "scale(0.97)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      {props.icon ? (
        <Icon
          markup={props.icon}
          color={buttonColors(props.variant ?? "secondary").text}
          size={ICON_MEDIUM}
        />
      ) : null}
      {props.label ? (
        <Text
          style={{
            fontSize: CONTROL,
            fontWeight: "600",
            color: buttonColors(props.variant ?? "secondary").text,
          }}
        >
          {props.label}
        </Text>
      ) : (
        props.children
      )}
    </BaseButton>
  );
}

/** 36x36 icon-only button with a required accessible label and tooltip. */
export function IconButton(props: {
  icon: string;
  label: string;
  tooltip?: string;
  testID?: string;
  pressed?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  onPress?: () => void;
}) {
  const hint = props.tooltip ?? props.label;
  return (
    <BaseButton
      testID={props.testID}
      disabled={props.disabled}
      expanded={props.expanded}
      accessibilityLabel={props.label}
      accessibilityHint={hint}
      onPress={props.onPress}
      tooltip={
        <Tooltip
          delay={150}
          placement="bottom"
          style={{
            backgroundColor: p().tooltipBg,
            borderRadius: RADIUS_CONTROL,
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderWidth: 1,
            borderColor: p().border,
          }}
        >
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{hint}</Text>
        </Tooltip>
      }
      style={{
        width: 36,
        height: 36,
        borderRadius: RADIUS_CONTROL,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: "transparent",
        transitionProperty: "background-color, transform",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{ backgroundColor: p().navHoverBg }}
      activeStyle={{
        backgroundColor: p().buttonPressBg,
        transform: reduceMotion() ? undefined : "scale(0.95)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <Icon markup={props.icon} color={p().ink} size={ICON_MEDIUM} />
    </BaseButton>
  );
}

/** Flat card with a 1px hairline border and <= 6px radius. */
export function Card(props: { testID?: string; children?: JSX.Element; style?: StyleProp<ViewStyle> }) {
  return (
    <View
      testID={props.testID}
      style={[
        {
          backgroundColor: p().card,
          borderWidth: 1,
          borderColor: p().border,
          borderRadius: RADIUS_CONTROL,
          padding: SPACE_4,
          gap: SPACE_2,
          alignItems: "flex-start",
          minWidth: 0,
        },
        props.style,
      ]}
    >
      {props.children}
    </View>
  );
}

/** Circular shared avatar primitive (the only place besides pills a capsule radius is allowed). */
export function Avatar(props: { size?: number; src?: string | null; testID?: string }) {
  const size = props.size ?? 32;
  return (
    <View
      testID={props.testID}
      accessibilityLabel="账号头像"
      style={{
        width: size,
        height: size,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        overflow: "hidden",
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: p().control,
        borderWidth: 1,
        borderColor: p().border,
      }}
    >
      {props.src ? (
        <Image
          src={props.src}
          style={{ width: size, height: size, objectFit: "cover" }}
        />
      ) : (
        <Icon
          markup={ICON_USER}
          color={p().mutedInk}
          size={size >= 32 ? ICON_MEDIUM : ICON_SMALL}
        />
      )}
    </View>
  );
}

/** 16px semibold card or section heading. No subtitle slot: headings stand alone. */
export function CardHeading(props: { children: string; testID?: string }) {
  return (
    <Text testID={props.testID} style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}>
      {props.children}
    </Text>
  );
}

/** 12px/13px body helper text. */
export function BodyText(props: { children: string; muted?: boolean }) {
  return (
    <Text
      style={{
        fontSize: BODY,
        color: props.muted ? p().mutedInk : p().bodyInk,
      }}
    >
      {props.children}
    </Text>
  );
}

/** Compact semantic status dot (never the only signal of state). */
export function StatusDot(props: { tone?: Tone; size?: number; testID?: string }) {
  return (
    <View
      testID={props.testID}
      style={{
        width: props.size ?? 8,
        height: props.size ?? 8,
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: toneColors(p(), props.tone ?? "neutral").foreground,
      }}
    />
  );
}

/** Inline status strip with a label and value, using tabular numerals for values. */
export function StatusStrip(props: { label: string; value: string; tone?: Tone; testID?: string }) {
  return (
    <View
      testID={props.testID}
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().control,
      }}
    >
      <StatusDot tone={props.tone ?? "neutral"} />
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

export type BadgeTone =
  | "neutral"
  | "accent"
  | "positive"
  | "negative"
  | "info"
  | "warning"
  | "highlight"
  | "danger";

function badgeColors(tone: BadgeTone) {
  const c = p();
  switch (tone) {
    case "accent":
      return { background: c.navActiveBg, border: c.border, foreground: c.navActiveInk };
    case "positive":
      return { background: c.positiveBadgeBg, border: c.border, foreground: c.positiveBadgeInk };
    case "negative":
      return { background: c.negativeBadgeBg, border: c.border, foreground: c.negativeBadgeInk };
    case "info":
      return { background: c.infoBadgeBg, border: c.infoBorder, foreground: c.infoBadgeInk };
    case "warning":
      return { background: c.warningBadgeBg, border: c.warningBorder, foreground: c.warningBadgeInk };
    case "highlight":
      return { background: c.highlightBadgeBg, border: c.border, foreground: c.highlightBadgeInk };
    case "danger":
      return { background: c.dangerBg, border: c.dangerBorder, foreground: c.dangerInk };
    default:
      return { background: c.subtleBadgeBg, border: c.border, foreground: c.mutedInk };
  }
}

/** Capsule status badge; the shared primitive owns the 999px capsule radius. */
export function PillBadge(props: {
  label: string;
  tone?: BadgeTone;
  testID?: string;
  textTestID?: string;
}) {
  const colors = () => badgeColors(props.tone ?? "neutral");
  return (
    <View
      testID={props.testID}
      style={{
        borderRadius: RADIUS_CAPSULE,
        paddingHorizontal: SPACE_2,
        paddingVertical: 2,
        borderWidth: 1,
        borderColor: colors().border,
        backgroundColor: colors().background,
      }}
    >
      <Text
        testID={props.textTestID}
        style={{ fontSize: META, fontWeight: "600", color: colors().foreground }}
      >
        {props.label}
      </Text>
    </View>
  );
}

/** Capsule rarity badge using the shared five/four/other rarity tokens. */
export function RarityBadge(props: { rarity: number; testID?: string }) {
  const colors = () => {
    const c = p();
    return props.rarity >= 5
      ? { background: c.rarityFiveBg, foreground: c.rarityFiveInk }
      : props.rarity === 4
        ? { background: c.rarityFourBg, foreground: c.rarityFourInk }
        : { background: c.rarityOtherBg, foreground: c.rarityOtherInk };
  };
  return (
    <View
      testID={props.testID}
      style={{
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        paddingHorizontal: SPACE_2,
        paddingVertical: 2,
        backgroundColor: colors().background,
      }}
    >
      <Text
        style={{
          fontSize: META,
          fontWeight: "600",
          color: colors().foreground,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${props.rarity} 星`}
      </Text>
    </View>
  );
}

/**
 * Inline alert banner for failures, warnings and contextual feedback.
 * Keep text to a concise actionable reason; never use it for tutorials or
 * implementation notes.
 */
export function AlertBanner(props: {
  tone: Tone;
  title?: string;
  message: string;
  testID?: string;
}) {
  const colors = () => alertColors(p(), props.tone);
  return (
    <View
      testID={props.testID}
      role="alert"
      style={{
        flexDirection: "row",
        alignItems: "flex-start",
        gap: SPACE_2,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: colors().border,
        backgroundColor: colors().background,
        minWidth: 0,
      }}
    >
      <Icon
        markup={
          props.tone === "danger" || props.tone === "warning"
            ? ICON_ALERT_CIRCLE
            : props.tone === "accent"
              ? ICON_CHECK_CIRCLE
              : ICON_INFO
        }
        color={colors().foreground}
        size={ICON_MEDIUM}
      />
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
        {props.title ? (
          <Text style={{ fontSize: BODY, fontWeight: "600", color: colors().foreground }}>
            {props.title}
          </Text>
        ) : null}
        <Text style={{ fontSize: BODY, color: colors().foreground }}>{props.message}</Text>
      </View>
    </View>
  );
}

/** Linear progress bar using the shared semantic track and fill colors. */
export function ProgressBar(props: {
  value: number;
  tone?: "accent" | "warning";
  label?: string;
  testID?: string;
}) {
  const clamped = Math.min(1, Math.max(0, Number.isFinite(props.value) ? props.value : 0));
  return (
    <View
      testID={props.testID}
      role="progressbar"
      accessibilityLabel={props.label ?? "进度"}
      accessibilityValue={{ min: 0, max: 100, now: Math.round(clamped * 100) }}
      style={{
        width: "100%",
        height: 8,
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: p().progressTrack,
        overflow: "hidden",
      }}
    >
      <View
        style={{
          width: `${clamped * 100}%`,
          height: "100%",
          borderRadius: RADIUS_CAPSULE,
          backgroundColor:
            props.tone === "warning" ? p().warningBadgeInk : p().accent,
        }}
      />
    </View>
  );
}

/**
 * Controlled disclosure section with a chevron header and collapsible content.
 * `summary` is only for compact metadata such as counts or timestamps, never
 * for descriptions of what the section does.
 */
export function DisclosureSection(props: {
  title: string;
  summary?: string;
  open: boolean;
  onToggle: () => void;
  toggleTestID?: string;
  contentTestID?: string;
  children?: JSX.Element;
}) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <BaseButton
        testID={props.toggleTestID}
        expanded={props.open}
        accessibilityLabel={props.title}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: CONTROL_HEIGHT,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
        disabledStyle={{ opacity: 0.5 }}
      >
        <Icon
          markup={props.open ? ICON_CHEVRON_DOWN : ICON_CHEVRON_RIGHT}
          color={p().mutedInk}
          size={ICON_SMALL}
        />
        <Text style={{ fontSize: BODY, fontWeight: "600", color: p().ink }}>
          {props.title}
        </Text>
        {props.summary ? (
          <Text style={{ fontSize: META, color: p().mutedInk }}>{props.summary}</Text>
        ) : null}
      </BaseButton>
      <If when={props.open}>
        <View testID={props.contentTestID} style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          {props.children}
        </View>
      </If>
    </View>
  );
}

/** Segmented single-choice control with roving arrow focus from `nsh/base`. */
export function SegmentedControl(props: {
  label: string;
  options: readonly { value: string; label: string; testID?: string }[];
  value: string;
  onChange: (value: string) => void;
  testID?: string;
}) {
  const refs: Array<ViewRef | null> = [];
  const step = (from: number, delta: number) => {
    const count = props.options.length;
    for (let offset = 1; offset <= count; offset += 1) {
      const index = (((from + delta * offset) % count) + count) % count;
      const target = refs[index];
      if (target) {
        target.focus();
        return;
      }
    }
  };
  return (
    <View
      role="tablist"
      accessibilityLabel={props.label}
      style={{
        alignSelf: "flex-start",
        flexDirection: "row",
        alignItems: "center",
        gap: 2,
        padding: 2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().control,
      }}
    >
      {props.options.map((option, index) => (
        <View
          style={{ flexDirection: "row" }}
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
              step(index, -1);
            } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
              step(index, 1);
            }
          }}
        >
          <BaseButton
            ref={(node) => {
              refs[index] = node;
            }}
            testID={
              option.testID ??
              (props.testID ? `${props.testID}-${option.value}` : undefined)
            }
            role="tab"
            selected={props.value === option.value}
            accessibilityState={{ selected: props.value === option.value }}
            onPress={() => props.onChange(option.value)}
            style={{
              minHeight: 28,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_1,
              borderRadius: 4,
            }}
            selectedStyle={{ backgroundColor: p().navActiveBg }}
            hoverStyle={{ backgroundColor: p().controlHoverBg }}
            focusVisibleStyle={focusRing()}
          >
            <Text
              style={{
                fontSize: BODY,
                fontWeight: props.value === option.value ? "600" : "400",
                color: props.value === option.value ? p().navActiveInk : p().bodyInk,
              }}
            >
              {option.label}
            </Text>
          </BaseButton>
        </View>
      ))}
    </View>
  );
}

/** Accessible on/off switch whose test id stays on the coloured track. */
export function ToggleSwitch(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  compact?: boolean;
  testID?: string;
}) {
  const width = props.compact ? 36 : 48;
  const height = props.compact ? 20 : 24;
  const padding = props.compact ? 2 : 4;
  const travel = props.compact ? 16 : 24;
  return (
    <BaseSwitch
      testID={props.testID}
      checked={props.checked}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      onChange={({ checked }) => props.onChange(checked)}
      style={{
        width,
        height,
        padding,
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        flexDirection: "row",
        alignItems: "center",
        backgroundColor: props.checked ? p().switchOnTrack : p().switchOffTrack,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      trackStyle={{
        width: "100%",
        height: "100%",
        flexDirection: "row",
        alignItems: "center",
      }}
      thumbStyle={{
        width: 16,
        height: 16,
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: props.checked ? p().switchOnThumb : p().switchOffThumb,
        transform: `translateX(${props.checked ? travel : 0}px)`,
        transitionProperty: "transform",
        transitionDuration: reduceMotion() ? 0 : 150,
      }}
      disabledStyle={{ opacity: 0.55 }}
    />
  );
}

/**
 * Switch row with a visible label, compact 36x20 or regular 48x24 track and themed thumb.
 * Deliberately has no description slot: labels and live state must be self-explanatory.
 */
export function SwitchRow(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  compact?: boolean;
  testID?: string;
}) {
  return (
    <View style={{ gap: SPACE_1, minWidth: 0 }}>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_3,
          minWidth: 0,
        }}
      >
        <Text style={{ fontSize: CONTROL, color: p().ink }}>{props.label}</Text>
        <ToggleSwitch
          testID={props.testID}
          label={props.label}
          checked={props.checked}
          onChange={props.onChange}
          disabled={props.disabled}
          compact={props.compact}
        />
      </View>
    </View>
  );
}

/** Shared pagination math: clamps the current page and exposes the visible page window. */
export function pageWindow(page: number, pageCount: number, radius = 2): number[] {
  const count = Math.max(1, pageCount);
  const current = Math.min(Math.max(page, 0), count - 1);
  const start = Math.max(0, Math.min(current - radius, count - (radius * 2 + 1)));
  const end = Math.min(count, start + radius * 2 + 1);
  const pages: number[] = [];
  for (let i = start; i < end; i += 1) pages.push(i);
  return pages;
}

/** Pager with previous/next buttons and a tabular current-page readout. */
export function Pagination(props: {
  page: number;
  pageCount: number;
  onChange: (page: number) => void;
  testID?: string;
}) {
  const count = Math.max(1, props.pageCount);
  const current = Math.min(Math.max(props.page, 0), count - 1);
  return (
    <View
      testID={props.testID}
      role="navigation"
      accessibilityLabel="分页"
      style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: SPACE_2 }}
    >
      <Button
        label="上一页"
        variant="secondary"
        disabled={current <= 0}
        testID={props.testID ? `${props.testID}-prev` : undefined}
        onPress={() => props.onChange(Math.max(0, current - 1))}
      />
      <Text
        style={{
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`第 ${current + 1}/${count} 页`}
      </Text>
      <Button
        label="下一页"
        variant="secondary"
        disabled={current >= count - 1}
        testID={props.testID ? `${props.testID}-next` : undefined}
        onPress={() => props.onChange(Math.min(count - 1, current + 1))}
      />
    </View>
  );
}

/**
 * Labeled form row with a fixed 96px label spine and bounded control area.
 * Do not add tutorial/hint copy here; use field labels, format placeholders,
 * or a short actionable `error` only.
 */
export function FormRow(props: {
  label: string;
  error?: string;
  children?: JSX.Element;
}) {
  return (
    <View style={{ gap: SPACE_1, minWidth: 0 }}>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
          minWidth: 0,
        }}
      >
        <Text style={{ width: 96, fontSize: BODY, color: p().mutedInk }}>{props.label}</Text>
        <View style={{ flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center" }}>
          {props.children}
        </View>
      </View>
      {props.error ? (
        <Text style={{ fontSize: META, color: p().dangerInk }}>{props.error}</Text>
      ) : null}
    </View>
  );
}

/** Shared modal shell for content dialogs outside the high-risk confirm flow. */
export function ModalDialog(props: {
  open: boolean;
  title: string;
  testID?: string;
  cardTestID?: string;
  cancelLabel?: string;
  cancelTestID?: string;
  maxWidth?: number;
  restoreFocus?: () => void;
  onCancel: () => void;
  children?: JSX.Element;
  footer?: JSX.Element;
}) {
  const cancelLabel = props.cancelLabel ?? "取消";
  const refs: Array<ViewRef | null> = [];
  effect(() => {
    if (!props.open) return;
    const cancel = refs[0];
    if (cancel) cancel.focus();
    return () => {
      props.restoreFocus?.();
    };
  });
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="dialog"
      accessibilityLabel={props.title}
      closeOnEscape
      closeOnBackdropPress={false}
      autoFocus
      animation={reduceMotion() ? "none" : "fade"}
      backdropStyle={{ backgroundColor: p().dialogBackdrop, opacity: 0.45 }}
      style={{
        margin: "auto",
        width: props.maxWidth ?? 560,
        maxWidth: "100%",
        maxHeight: "92%",
        gap: SPACE_4,
        padding: SPACE_6,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().dialogSurface,
      }}
      onOpenChange={({ open }) => {
        if (!open) props.onCancel();
      }}
    >
      <View
        testID={props.cardTestID}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: 0,
          flexShrink: 1,
          gap: SPACE_3,
        }}
      >
        <Text
          role="header"
          style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
        >
          {props.title}
        </Text>
        <Scroll
          testID={props.cardTestID ? `${props.cardTestID}-scroll` : undefined}
          style={{ width: "100%", minWidth: 0, minHeight: 0, flexShrink: 1 }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>{props.children}</View>
        </Scroll>
        <View
          style={{
            width: "100%",
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "flex-end",
            gap: SPACE_2,
          }}
        >
          <Button
            label={cancelLabel}
            variant="secondary"
            testID={props.cancelTestID}
            controlRef={(node) => {
              refs[0] = node;
            }}
            onPress={props.onCancel}
          />
          {props.footer}
        </View>
      </View>
    </Dialog>
  );
}

/**
 * Empty or unavailable state card. The title carries the concise reason;
 * optional `message` is only for one short actionable sentence and must never
 * restate the title, teach controls, or mention implementation details.
 */
export function EmptyState(props: {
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
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
          {props.action}
        </View>
      ) : null}
    </Card>
  );
}

/**
 * High-risk confirmation dialog that traps focus, focuses Cancel first,
 * cancels on Escape/Enter by default, and restores trigger focus on close.
 * `description` is reserved for irreversible consequences, exact targets
 * (such as full UIDs), and retained-data guarantees; never use it to restate
 * the title or explain obvious controls.
 */
export function ConfirmDialog(props: {
  open: boolean;
  title: string;
  description?: string;
  confirmLabel: string;
  cancelLabel?: string;
  destructive?: boolean;
  testID?: string;
  cardTestID?: string;
  bodyTestID?: string;
  cancelTestID?: string;
  confirmTestID?: string;
  confirmDisabled?: boolean;
  width?: number;
  children?: JSX.Element;
  restoreFocus?: () => void;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const cancelLabel = props.cancelLabel ?? "取消";
  const refs: Array<ViewRef | null> = [];
  effect(() => {
    if (!props.open) return;
    let active = 0;
    const focusActive = () => {
      const target = refs[active];
      if (target) target.focus();
    };
    focusActive();
    const cycle = () => {
      active = props.confirmDisabled ? 0 : active === 0 ? 1 : 0;
      focusActive();
    };
    const removeTab = keymap.bind("tab", cycle, {
      when: "notEditing",
      repeat: true,
      scope: "app",
    });
    const removeShiftTab = keymap.bind("shift+tab", cycle, {
      when: "notEditing",
      repeat: true,
      scope: "app",
    });
    return () => {
      removeTab();
      removeShiftTab();
      props.restoreFocus?.();
    };
  });
  const body = (
    <>
      <View style={{ gap: SPACE_2, minWidth: 0 }}>
        <Text
          role="header"
          style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
        >
          {props.title}
        </Text>
        {props.description ? (
          <View testID={props.bodyTestID}>
            <Text style={{ fontSize: BODY, color: p().bodyInk }}>{props.description}</Text>
          </View>
        ) : null}
        {props.children}
      </View>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          justifyContent: "flex-end",
          gap: SPACE_2,
        }}
      >
        <Button
          label={cancelLabel}
          variant="secondary"
          testID={
            props.cancelTestID ?? (props.testID ? `${props.testID}-cancel` : undefined)
          }
          controlRef={(node) => {
            refs[0] = node;
          }}
          onPress={props.onCancel}
        />
        <Button
          label={props.confirmLabel}
          variant={props.destructive === false ? "primary" : "danger"}
          disabled={props.confirmDisabled}
          testID={
            props.confirmTestID ?? (props.testID ? `${props.testID}-confirm` : undefined)
          }
          controlRef={(node) => {
            refs[1] = node;
          }}
          onPress={props.onConfirm}
        />
      </View>
    </>
  );
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="alertdialog"
      accessibilityLabel={props.title}
      accessibilityDescription={props.description}
      closeOnEscape
      closeOnBackdropPress={false}
      autoFocus
      animation={reduceMotion() ? "none" : "fade"}
      backdropStyle={{ backgroundColor: p().dialogBackdrop, opacity: 0.45 }}
      style={{
        margin: "auto",
        width: props.width ?? 420,
        maxWidth: "100%",
        gap: SPACE_4,
        padding: SPACE_6,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().dialogSurface,
      }}
      onOpenChange={({ open }) => {
        if (!open) props.onCancel();
      }}
    >
      <If
        when={props.cardTestID}
        else={body}
      >
        {(cardTestID) => (
          <View
            testID={cardTestID()}
            style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
          >
            {body}
          </View>
        )}
      </If>
    </Dialog>
  );
}

/**
 * Content dialog shell for import and acquisition forms. It traps focus in the
 * native dialog scope, focuses the safe close button first, closes on Escape
 * and restores focus to the trigger when dismissed. Deliberately has no
 * description/subtitle slot; titles and form labels must stand on their own.
 */
export function ContentDialog(props: {
  open: boolean;
  title: string;
  testID?: string;
  cardTestID?: string;
  closeTestID?: string;
  closeLabel?: string;
  width?: number;
  onClose: () => void;
  children?: JSX.Element;
}) {
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="dialog"
      accessibilityLabel={props.title}
      closeOnEscape
      closeOnBackdropPress={false}
      autoFocus
      animation={reduceMotion() ? "none" : "fade"}
      backdropStyle={{ backgroundColor: p().dialogBackdrop, opacity: 0.45 }}
      style={{
        margin: "auto",
        width: props.width ?? 560,
        maxWidth: "100%",
        maxHeight: "100%",
        gap: SPACE_3,
        padding: SPACE_6,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().dialogSurface,
      }}
      onOpenChange={({ open }) => {
        if (!open) props.onClose();
      }}
    >
      <View
        testID={props.cardTestID}
        style={{
          width: "100%",
          minWidth: 0,
          maxHeight: "100%",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "flex-start",
            gap: SPACE_3,
          }}
        >
          <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
            <Text
              role="header"
              style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
            >
              {props.title}
            </Text>
          </View>
          <Button
            testID={props.closeTestID}
            label={props.closeLabel ?? "关闭"}
            variant="secondary"
            onPress={props.onClose}
          />
        </View>
        {props.children}
      </View>
    </Dialog>
  );
}
