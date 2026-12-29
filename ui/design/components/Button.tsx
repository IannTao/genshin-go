import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Text, View, reduceMotion, signal } from "nsh";

import { Button as BaseButton } from "nsh/base";
import { HintTooltip } from "./Tooltip";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import {
  BUTTON_SM_HEIGHT,
  BUTTON_SM_PADDING_X,
  BUTTON_XS_HEIGHT,
  BUTTON_XS_PADDING_X,
  CONTROL_HEIGHT,
  RADIUS_CAPSULE,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_4,
} from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL, META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

export type ButtonVariant =
  | "primary"
  | "secondary"
  | "outline"
  | "ghost"
  | "danger"
  | "dangerQuiet";

function buttonColors(variant: ButtonVariant) {
  const c = p();
  switch (variant) {
    case "primary":
      return {
        background: c.primaryBg,
        border: "transparent",
        hoverBorder: "transparent",
        text: c.primaryInk,
        hover: c.primaryHoverBg,
        active: c.primaryPressBg,
      };
    case "outline":
      return {
        background: c.card,
        border: c.border,
        hoverBorder: c.mutedInk,
        text: c.ink,
        hover: c.buttonHoverBg,
        active: c.buttonPressBg,
      };
    case "danger":
      return {
        background: c.dangerSolidBg,
        border: "transparent",
        hoverBorder: "transparent",
        text: c.dangerSolidInk,
        hover: c.dangerHoverBg,
        active: c.dangerPressBg,
      };
    case "dangerQuiet":
      return {
        background: "transparent",
        border: "transparent",
        hoverBorder: c.dangerBorder,
        text: c.dangerInk,
        hover: c.dangerBg,
        active: c.dangerBg,
      };
    case "ghost":
      return {
        background: "transparent",
        border: "transparent",
        hoverBorder: "transparent",
        text: c.ink,
        hover: c.navHoverBg,
        active: c.buttonPressBg,
      };
    default:
      return {
        background: c.subtleBadgeBg,
        border: c.subtleCellBorder,
        hoverBorder: c.border,
        text: c.ink,
        hover: c.secondaryHoverBg,
        active: c.controlHoverBg,
      };
  }
}

/**
 * Standard 36px desktop button with six semantic variants: primary, soft-fill
 * secondary, bordered outline, ghost, solid danger and quiet dangerQuiet.
 * `size="sm"` matches profile `.gg-btn.is-sm` (28px height, 10px horizontal
 * padding, 13px/500 label); `size="xs"` keeps the 28px / 12px compact action
 * used for toolbar resets. Loading locks the measured width while showing a
 * spinning 16px indicator, blocks repeated presses and exposes `busy`;
 * embedded icons use 14px for compact sizes and 16px for md, and all states
 * stay flat with no shadows.
 */
export function Button(props: {
  label?: string;
  icon?: string;
  trailingIcon?: string;
  variant?: ButtonVariant;
  size?: "md" | "sm" | "xs";
  loading?: boolean;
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
  const measuredWidth = signal(0);
  const isBusy = () => props.loading === true;
  const isXs = () => props.size === "xs";
  const isSm = () => props.size === "sm";
  const isCompact = () => isXs() || isSm();
  const colors = () => buttonColors(props.variant ?? "secondary");
  const accessibilityState = () => {
    if (props.expanded === undefined && !isBusy()) return undefined;
    return {
      ...(props.expanded === undefined ? {} : { expanded: props.expanded }),
      ...(isBusy() ? { busy: true } : {}),
    };
  };
  const spinner = (
    <View
      testID={props.testID ? `${props.testID}-spinner` : undefined}
      style={{
        width: 16,
        height: 16,
        borderRadius: RADIUS_CAPSULE,
        borderWidth: 2,
        borderColor: colors().text,
        borderRightColor: "transparent",
        flexShrink: 0,
        animationName: reduceMotion() ? "none" : "spin",
        animationDuration: 700,
        animationTimingFunction: "linear",
        animationIterationCount: "infinite",
      }}
    />
  );
  return (
    <BaseButton
      ref={props.controlRef}
      testID={props.testID}
      disabled={props.disabled || isBusy()}
      selected={props.selected}
      expanded={props.expanded}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      accessibilityState={accessibilityState()}
      tooltip={
        props.tooltip ? (
          <HintTooltip label={props.tooltip} placement="bottom" />
        ) : undefined
      }
      onPress={props.onPress}
      onLayout={(event) => {
        const width = event.bounds.size.width;
        if (!isBusy() && width > 0 && Math.abs(width - measuredWidth()) > 0.5) {
          measuredWidth.set(width);
        }
      }}
      style={[
        {
          minHeight: isXs()
            ? BUTTON_XS_HEIGHT
            : isSm()
              ? BUTTON_SM_HEIGHT
              : CONTROL_HEIGHT,
          height: isXs()
            ? BUTTON_XS_HEIGHT
            : isSm()
              ? BUTTON_SM_HEIGHT
              : undefined,
          paddingHorizontal: isXs()
            ? BUTTON_XS_PADDING_X
            : isSm()
              ? BUTTON_SM_PADDING_X
              : SPACE_4,
          paddingVertical: isCompact() ? 0 : SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: colors().border,
          backgroundColor: colors().background,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "center",
          gap: isCompact() ? SPACE_1 : SPACE_2,
          transitionProperty: "background-color, border-color, transform",
          transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        },
        isBusy() && measuredWidth() > 0 ? { minWidth: measuredWidth() } : null,
        props.style,
      ]}
      hoverStyle={{
        backgroundColor: colors().hover,
        borderColor: colors().hoverBorder,
      }}
      activeStyle={{
        backgroundColor: colors().active,
        borderColor: colors().hoverBorder,
        transform: reduceMotion() ? undefined : "scale(0.97)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: props.disabled ? 0.5 : isBusy() ? 1 : 0.5 }}
    >
      {isBusy() ? spinner : null}
      {!isBusy() && props.icon ? (
        <Icon
          markup={props.icon}
          color={colors().text}
          size={isCompact() ? 14 : ICON_SMALL}
        />
      ) : null}
      {props.label ? (
        <Text
          style={{
            fontSize: isXs() ? META : isSm() ? BODY : CONTROL,
            fontWeight: "500",
            color: colors().text,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.label}
        </Text>
      ) : (
        props.children
      )}
      {props.trailingIcon ? (
        <Icon
          markup={props.trailingIcon}
          color={colors().text}
          size={isCompact() ? 14 : ICON_SMALL}
        />
      ) : null}
    </BaseButton>
  );
}
