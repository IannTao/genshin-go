import { View } from "nsh";
import { RADIUS_CAPSULE } from "../spacing";
import { p, toneColors, type Tone } from "../tokens";

/** Compact semantic status dot (never the only signal of state). */
export function StatusDot(props: { tone?: Tone; size?: number; testID?: string }) {
  return (
    <View
      testID={props.testID}
      style={{
        width: props.size ?? 8,
        height: props.size ?? 8,
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: toneColors(p(), props.tone ?? "neutral").foreground,
      }}
    />
  );
}
