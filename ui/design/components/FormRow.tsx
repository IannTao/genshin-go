import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Text, View } from "nsh";
import { LABEL_SPINE, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { BODY, META } from "../typography";

/**
 * Labeled form row with a fixed 96px label spine and bounded control area.
 * Do not add tutorial/hint copy here; use field labels, format placeholders,
 * or a short actionable `error` only.
 */
export function FormRow(props: {
  label: string;
  error?: string;
  testID?: string;
  labelTestID?: string;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={[{ width: "100%", gap: SPACE_1, minWidth: 0 }, props.style]}
    >
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
          minWidth: 0,
        }}
      >
        <View testID={props.labelTestID} style={{ width: LABEL_SPINE, flexShrink: 0 }}>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.label}</Text>
        </View>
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
