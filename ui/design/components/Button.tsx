import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Text, View, reduceMotion, signal } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CAPSULE, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { CONTROL, META } from "../typography";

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
 * Loading locks the measured width while showing a spinning 16px indicator,
 * blocks repeated presses and exposes `busy`; embedded icons use 16px and all
 * states stay flat with no shadows.
 */
export function Button(props: {
  label?: string;
  icon?: string;
  trailingIcon?: string;
  variant?: ButtonVariant;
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
      onLayout={(event) => {
        const width = event.bounds.size.width;
        if (!isBusy() && width > 0 && Math.abs(width - measuredWidth()) > 0.5) {
          measuredWidth.set(width);
        }
      }}
      style={[
        {
          minHeight: CONTROL_HEIGHT,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: colors().border,
          backgroundColor: colors().background,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "center",
          gap: SPACE_2,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? 0 : 120,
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
        <Icon markup={props.icon} color={colors().text} size={ICON_SMALL} />
      ) : null}
      {props.label ? (
        <Text
          style={{
            fontSize: CONTROL,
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
        <Icon markup={props.trailingIcon} color={colors().text} size={ICON_SMALL} />
      ) : null}
    </BaseButton>
  );
}
