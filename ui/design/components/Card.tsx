import type { JSX, StyleProp, ViewStyle } from "nsh";
import { View } from "nsh";
import { RADIUS_CONTROL, SPACE_2, SPACE_4 } from "../spacing";
import { p } from "../tokens";

/** Flat card with a 1px hairline border and <= 6px radius. */
export function Card(props: { testID?: string; children?: JSX.Element; style?: StyleProp<ViewStyle> }) {
  return (
    <View
      testID={props.testID}
      style={[
        {
          backgroundColor: p().card,
          borderWidth: 1,
          borderColor: p().border,
          borderRadius: RADIUS_CONTROL,
          padding: SPACE_4,
          gap: SPACE_2,
          alignItems: "flex-start",
          minWidth: 0,
        },
        props.style,
      ]}
    >
      {props.children}
    </View>
  );
}
