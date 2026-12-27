import type { ViewRef } from "nsh";
import { View, reduceMotion, signal } from "nsh";
import { focusRing } from "./internal";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";
import {
  EASE_OUT_SOFT_CSS,
  MOTION_NONE_MS,
  MOTION_TOGGLE_MS,
} from "../motion";

/**
 * Accessible on/off switch whose test id stays on the coloured track.
 * Regular is 40x22 with a 16px thumb and compact is 34x18 with a 14px thumb;
 * both add a 1px hairline edge and keep the flat zero-shadow surface. Pointer
 * toggles slide in 150ms with `EASE_OUT_SOFT`; keyboard activation
 * (`clickCount === 0`) and `reduceMotion()` switch in 0ms.
 */
export function ToggleSwitch(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  /**
   * Render a disabled switch with the neutral off track/thumb instead of a
   * faded on track, for switches whose effect is gated by a master control.
   */
  neutralWhenDisabled?: boolean;
  compact?: boolean;
  testID?: string;
  controlRef?: (node: ViewRef | null) => void;
}) {
  const keyboard = signal(false);
  const width = () => (props.compact ? 34 : 40);
  const height = () => (props.compact ? 18 : 22);
  const padding = () => (props.compact ? 1 : 2);
  const thumbSize = () => (props.compact ? 14 : 16);
  const travel = () => (props.compact ? 16 : 18);
  const active = () => props.checked && !(props.disabled && props.neutralWhenDisabled);
  const duration = () =>
    reduceMotion() || keyboard() ? MOTION_NONE_MS : MOTION_TOGGLE_MS;
  return (
    <View
      ref={(node) => {
        props.controlRef?.(node);
      }}
      testID={props.testID}
      role="switch"
      focusable={!props.disabled}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      accessibilityState={{ checked: props.checked }}
      onPress={(event) => {
        if (props.disabled) return;
        keyboard.set(event.clickCount === 0);
        props.onChange(!props.checked);
      }}
      style={{
        width: width(),
        height: height(),
        padding: padding(),
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        borderWidth: 1,
        borderColor: active() ? p().switchOnTrack : p().border,
        flexDirection: "row",
        alignItems: "center",
        backgroundColor: active() ? p().switchOnTrack : p().switchOffTrack,
        transitionProperty: "background-color, border-color",
        transitionDuration: duration(),
        transitionTimingFunction: EASE_OUT_SOFT_CSS,
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.55 }}
    >
      <View
        testID={props.testID ? `${props.testID}-thumb` : undefined}
        style={{
          width: thumbSize(),
          height: thumbSize(),
          borderRadius: RADIUS_CAPSULE,
          backgroundColor: active() ? p().switchOnThumb : p().switchOffThumb,
          transform: `translateX(${active() ? travel() : 0}px)`,
          transitionProperty: "transform, background-color",
          transitionDuration: duration(),
          transitionTimingFunction: EASE_OUT_SOFT_CSS,
        }}
      />
    </View>
  );
}
