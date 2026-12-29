import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Text, View } from "nsh";
import { SPACE_1 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/**
 * Registered compact label row exception to the 96px `FormRow` label spine:
 * used for dense non-toolbar rows whose width cannot spare a label column. The
 * visible label sits directly above the control and the control's
 * `accessibilityLabel` matches it. Filter toolbars must use `InlineField`
 * instead so the label and control share one line.
 */
export function CompactField(props: {
  label: string;
  testID?: string;
  labelTestID?: string;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={[{ gap: SPACE_1, minWidth: 0 }, props.style]}
    >
      <View testID={props.labelTestID} style={{ minWidth: 0 }}>
        <Text style={{ fontSize: META, color: p().mutedInk }}>
          {props.label}
        </Text>
      </View>
      {props.children}
    </View>
  );
}
