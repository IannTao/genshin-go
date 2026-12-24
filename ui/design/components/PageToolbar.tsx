import type { JSX, StyleProp, ViewStyle } from "nsh";
import { View } from "nsh";
import { SPACE_2 } from "../spacing";

/** Shared horizontal toolbar row for filters, search and secondary page actions. */
export function PageToolbar(props: {
  testID?: string;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={[
        {
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        },
        props.style,
      ]}
    >
      {props.children}
    </View>
  );
}
