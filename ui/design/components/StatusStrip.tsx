import { Text, View } from "nsh";
import { StatusDot } from "./StatusDot";
import { RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p, type Tone } from "../tokens";
import { BODY, META } from "../typography";

/** Inline status strip with a label and value, using tabular numerals for values. */
export function StatusStrip(props: { label: string; value: string; tone?: Tone; testID?: string }) {
  return (
    <View
      testID={props.testID}
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().control,
      }}
    >
      <StatusDot tone={props.tone ?? "neutral"} />
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        style={{
          fontSize: BODY,
          fontWeight: "600",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}
