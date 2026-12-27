import { Text, reduceMotion } from "nsh";
import { Tooltip as BaseTooltip } from "nsh/base";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import {
  EASE_OUT_STRONG_CSS,
  MOTION_HOVER_MS,
  MOTION_NONE_MS,
  MOTION_SCALE_FROM,
  MOTION_TOOLTIP_DELAY_MS,
  MOTION_TOOLTIP_SLIDE,
} from "../motion";
import { META } from "../typography";

type TooltipPlacement = "top" | "bottom" | "left" | "right";

/**
 * Shared flat tooltip bubble for every workbench tooltip. `nsh/base` `Tooltip`
 * already provides the native 300ms sibling-hover grace period (sliding to an
 * adjacent trigger skips both the 150ms delay and the entrance). The bubble
 * fades and slides 4px from its trigger with `scale(0.96)`, guarded by
 * `reduceMotion()`; see `MOTION_TOOLTIP_GRACE_MS`.
 */
export function HintTooltip(props: {
  label: string;
  placement?: TooltipPlacement;
  disabled?: boolean;
  delay?: number;
  maxWidth?: number;
  tabular?: boolean;
  testID?: string;
}) {
  const placement = () => props.placement ?? "top";
  const transform = () => {
    switch (placement()) {
      case "bottom":
        return `translateY(-${MOTION_TOOLTIP_SLIDE}px) scale(${MOTION_SCALE_FROM})`;
      case "left":
        return `translateX(${MOTION_TOOLTIP_SLIDE}px) scale(${MOTION_SCALE_FROM})`;
      case "right":
        return `translateX(-${MOTION_TOOLTIP_SLIDE}px) scale(${MOTION_SCALE_FROM})`;
      default:
        return `translateY(${MOTION_TOOLTIP_SLIDE}px) scale(${MOTION_SCALE_FROM})`;
    }
  };
  const transformOrigin = () => {
    switch (placement()) {
      case "bottom":
        return "center top";
      case "left":
        return "right center";
      case "right":
        return "left center";
      default:
        return "center bottom";
    }
  };
  const stateStyle = () => ({
    opacity: 0,
    transform: transform(),
  });
  return (
    <BaseTooltip
      testID={props.testID}
      delay={reduceMotion() ? MOTION_NONE_MS : props.delay ?? MOTION_TOOLTIP_DELAY_MS}
      placement={placement()}
      disabled={props.disabled}
      startingStyle={reduceMotion() ? undefined : stateStyle()}
      endingStyle={reduceMotion() ? undefined : stateStyle()}
      style={{
        maxWidth: props.maxWidth,
        backgroundColor: p().tooltipBg,
        borderRadius: RADIUS_CONTROL,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderWidth: 1,
        borderColor: p().border,
        transformOrigin: transformOrigin(),
        transitionProperty: "opacity, transform",
        transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        transitionTimingFunction: EASE_OUT_STRONG_CSS,
      }}
    >
      <Text
        style={{
          fontSize: META,
          color: p().tooltipInk,
          fontVariant: props.tabular ? ["tabular-nums"] : undefined,
        }}
      >
        {props.label}
      </Text>
    </BaseTooltip>
  );
}
