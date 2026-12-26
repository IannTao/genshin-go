import type { JSX, StyleProp, ViewStyle } from "nsh";
import { View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { SubtleCell } from "./SubtleCell";
import { RADIUS_CONTROL, SPACE_2, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { focusRing } from "./internal";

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
  onPress?: () => void;
  accessibilityLabel?: string;
}) {
  const baseStyle = (): ViewStyle => ({
    backgroundColor: p().card,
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
        testID={props.testID}
        role="button"
        accessibilityLabel={props.accessibilityLabel}
        onPress={props.onPress}
        style={[
          {
            ...baseStyle(),
            transitionProperty: "background-color",
            transitionDuration: reduceMotion() ? 0 : 120,
          },
          props.style,
        ]}
        hoverStyle={{
          backgroundColor: p().cardHoverBg,
        }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        {props.children}
      </BaseButton>
    );
  }

  return (
    <View testID={props.testID} style={[baseStyle(), props.style]}>
      {props.children}
    </View>
  );
}
