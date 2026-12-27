import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { SubtleCell } from "./SubtleCell";
import { RADIUS_CONTROL, SPACE_2, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { focusRing } from "./internal";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Flat card with a 1px hairline border and <= 6px radius.
 *
 * - Default: `CARD` surface + `BORDER` + `SPACE_4` padding.
 * - `nested`: borderless in-card subgroup on the shared subtle cell surface.
 * - `onPress`: keyboard-focusable clickable card surface with shared hover,
 *   pressed and focus-ring states.
 */
export function Card(props: {
  testID?: string;
  children?: JSX.Element;
  style?: StyleProp<ViewStyle>;
  nested?: boolean;
  selected?: boolean;
  onPress?: () => void;
  controlRef?: (node: ViewRef | null) => void;
  accessibilityLabel?: string;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  onMouseUp?: () => void;
  onLayout?: (event: {
    bounds: {
      origin: { x: number; y: number };
      size: { width: number; height: number };
    };
  }) => void;
  canDrop?: (value: unknown) => boolean;
  onDragEnter?: (event: { value: unknown }) => void;
  onDragLeave?: (event: { value: unknown }) => void;
  onDrop?: (event: { value: unknown; x: number; y: number; width: number; height: number }) => void;
}) {
  const selected = () => props.selected === true;
  const baseStyle = (): ViewStyle => ({
    backgroundColor: selected() ? p().navActiveBg : p().card,
    borderWidth: 1,
    borderColor: p().border,
    borderRadius: RADIUS_CONTROL,
    padding: SPACE_4,
    gap: SPACE_2,
    alignItems: "flex-start",
    minWidth: 0,
  });

  if (props.nested) {
    return (
      <SubtleCell
        testID={props.testID}
        controlRef={props.controlRef}
        style={[{ width: "100%", minWidth: 0, alignItems: "stretch" }, props.style]}
        onPress={props.onPress}
        accessibilityLabel={props.accessibilityLabel}
      >
        {props.children}
      </SubtleCell>
    );
  }

  if (props.onPress) {
    return (
      <BaseButton
        ref={props.controlRef}
        testID={props.testID}
        role="button"
        selected={props.selected}
        accessibilityLabel={props.accessibilityLabel}
        accessibilityState={
          props.selected === undefined ? undefined : { selected: props.selected }
        }
        onPress={props.onPress}
        style={[
          {
            ...baseStyle(),
            transitionProperty: "background-color",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
          },
          props.style,
        ]}
        hoverStyle={{
          backgroundColor: selected() ? p().navActiveBg : p().cardHoverBg,
        }}
        activeStyle={{
          backgroundColor: selected() ? p().navActiveBg : p().buttonPressBg,
        }}
        focusVisibleStyle={focusRing()}
      >
        {props.children}
      </BaseButton>
    );
  }

  return (
    <View
      testID={props.testID}
      style={[baseStyle(), props.style]}
      onMouseEnter={props.onMouseEnter}
      onMouseLeave={props.onMouseLeave}
      onMouseUp={props.onMouseUp}
      onLayout={props.onLayout}
      canDrop={props.canDrop}
      onDragEnter={props.onDragEnter}
      onDragLeave={props.onDragLeave}
      onDrop={props.onDrop}
    >
      {props.children}
    </View>
  );
}
