import type { StyleProp, ViewStyle } from "nsh";
import { Text, View } from "nsh";
import { LABEL_SPINE, SPACE_1, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL, META } from "../typography";

/**
 * Shared label/value property row.
 * - `regular`: 13px muted label on the 96px label spine, 14px value.
 * - `compact`: 12px muted label, 13px value for dense detail summaries.
 * - `layout="stacked"` renders the compact label above the value for narrow card grids.
 * Values use tabular numerals unless `tabular={false}`; `emphasis` promotes the value to 600.
 */
export function PropertyRow(props: {
  label: string;
  value: string;
  variant?: "regular" | "compact";
  layout?: "row" | "stacked";
  align?: "center" | "top";
  tabular?: boolean;
  emphasis?: boolean;
  color?: string;
  testID?: string;
  labelTestID?: string;
  valueTestID?: string;
  style?: StyleProp<ViewStyle>;
}) {
  const compact = () => props.variant === "compact";
  const tabular = () => props.tabular !== false;
  if (props.layout === "stacked") {
    return (
      <View
        testID={props.testID}
        style={[{ width: "100%", minWidth: 0, gap: SPACE_1 }, props.style]}
      >
        <View testID={props.labelTestID} style={{ minWidth: 0 }}>
          <Text
            style={{
              fontSize: compact() ? META : BODY,
              color: p().mutedInk,
            }}
          >
            {props.label}
          </Text>
        </View>
        <Text
          testID={props.valueTestID}
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: compact() ? BODY : CONTROL,
            fontWeight: props.emphasis ? "600" : "400",
            color: props.color ?? p().ink,
            fontVariant: tabular() ? ["tabular-nums"] : undefined,
          }}
        >
          {props.value}
        </Text>
      </View>
    );
  }
  return (
    <View
      testID={props.testID}
      style={[
        {
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: props.align === "top" ? "flex-start" : "center",
          gap: SPACE_3,
        },
        props.style,
      ]}
    >
      <View testID={props.labelTestID} style={{ width: LABEL_SPINE, flexShrink: 0 }}>
        <Text
          style={{
            fontSize: compact() ? META : BODY,
            color: p().mutedInk,
          }}
        >
          {props.label}
        </Text>
      </View>
      <View style={{ flex: 1, minWidth: 0 }}>
        <Text
          testID={props.valueTestID}
          style={{
            fontSize: compact() ? BODY : CONTROL,
            fontWeight: props.emphasis ? "600" : "400",
            color: props.color ?? p().ink,
            fontVariant: tabular() ? ["tabular-nums"] : undefined,
            minWidth: 0,
          }}
        >
          {props.value}
        </Text>
      </View>
    </View>
  );
}
