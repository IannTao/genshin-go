import type { ViewRef } from "nsh";
import { reduceMotion } from "nsh";
import { Switch as BaseSwitch } from "nsh/base";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";

/**
 * Accessible on/off switch whose test id stays on the coloured track.
 * Regular is 40x22 with a 16px thumb and compact is 34x18 with a 14px thumb;
 * both add a 1px hairline edge and keep the flat zero-shadow surface.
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
  const width = () => (props.compact ? 34 : 40);
  const height = () => (props.compact ? 18 : 22);
  const padding = () => (props.compact ? 1 : 2);
  const thumbSize = () => (props.compact ? 14 : 16);
  const travel = () => (props.compact ? 16 : 18);
  const active = () => props.checked && !(props.disabled && props.neutralWhenDisabled);
  return (
    <BaseSwitch
      ref={props.controlRef ?? (() => {})}
      testID={props.testID}
      checked={props.checked}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      onChange={({ checked }) => props.onChange(checked)}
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
        transitionDuration: reduceMotion() ? 0 : 140,
        transitionTimingFunction: "ease-out",
      }}
      trackStyle={{
        width: "100%",
        height: "100%",
        flexDirection: "row",
        alignItems: "center",
      }}
      thumbStyle={{
        width: thumbSize(),
        height: thumbSize(),
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: active() ? p().switchOnThumb : p().switchOffThumb,
        transform: `translateX(${active() ? travel() : 0}px)`,
        transitionProperty: "transform, background-color",
        transitionDuration: reduceMotion() ? 0 : 150,
        transitionTimingFunction: "cubic-bezier(0.22, 1, 0.36, 1)",
      }}
      disabledStyle={{ opacity: 0.55 }}
    />
  );
}
