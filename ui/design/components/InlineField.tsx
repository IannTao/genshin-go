import type { JSX, StyleProp, ViewStyle } from "nsh";
import { Text, View } from "nsh";
import { INLINE_FIELD_GAP } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/**
 * Inline label + control pair for filter toolbars: the 12px medium label sits
 * on the same row as the control, vertically centered with a 6px gap. Use this
 * inside `ToolbarCard` / `FilterBar`; `CompactField`'s stacked layout remains
 * for dense non-toolbar rows.
 */
export function InlineField(props: {
  label: string;
  testID?: string;
  labelTestID?: string;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={[
        {
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: INLINE_FIELD_GAP,
        },
        props.style,
      ]}
    >
      <View testID={props.labelTestID} style={{ minWidth: 0, flexShrink: 0 }}>
        <Text
          style={{
            fontSize: META,
            fontWeight: "500",
            color: p().mutedInk,
            numberOfLines: 1,
          }}
        >
          {props.label}
        </Text>
      </View>
      {props.children}
    </View>
  );
}
