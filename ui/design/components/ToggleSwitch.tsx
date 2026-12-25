import { reduceMotion } from "nsh";
import { Switch as BaseSwitch } from "nsh/base";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";

/** Accessible on/off switch whose test id stays on the coloured track. */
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
        backgroundColor:
          props.checked && !(props.disabled && props.neutralWhenDisabled)
            ? p().switchOnTrack
            : p().switchOffTrack,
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
        backgroundColor:
          props.checked && !(props.disabled && props.neutralWhenDisabled)
            ? p().switchOnThumb
            : p().switchOffThumb,
        transform: `translateX(${
          props.checked && !(props.disabled && props.neutralWhenDisabled) ? travel : 0
        }px)`,
        transitionProperty: "transform",
        transitionDuration: reduceMotion() ? 0 : 150,
      }}
      disabledStyle={{ opacity: 0.55 }}
    />
  );
}
