import type { JSX, StyleProp, ViewStyle } from "nsh";
import { View } from "nsh";
import { SPACE_2 } from "../spacing";

/**
 * Legacy bare horizontal toolbar row kept for not-yet-migrated pages. New and
 * migrated filter toolbars compose `ToolbarCard` / `FilterBar` with
 * `ToolbarGroup`, `InlineField` and shared `FilterChip` / `Button size="xs"`.
 */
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
