import { View } from "nsh";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";

/** Linear 8px capsule progress bar using the shared semantic track and fill colors. */
export function ProgressBar(props: {
  value: number;
  tone?: "accent" | "warning" | "muted";
  label?: string;
  testID?: string;
}) {
  const clamped = () =>
    Math.min(1, Math.max(0, Number.isFinite(props.value) ? props.value : 0));
  const fill = () => {
    const c = p();
    switch (props.tone) {
      case "warning":
        return c.warningBadgeInk;
      case "muted":
        return c.mutedInk;
      default:
        return c.accent;
    }
  };
  return (
    <View
      testID={props.testID}
      role="progressbar"
      accessibilityLabel={props.label ?? "进度"}
      accessibilityValue={{
        min: 0,
        max: 100,
        now: Math.round(clamped() * 100),
      }}
      style={{
        width: "100%",
        height: 8,
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: p().progressTrack,
        overflow: "hidden",
      }}
    >
      <View
        style={{
          width: `${clamped() * 100}%`,
          height: "100%",
          borderRadius: RADIUS_CAPSULE,
          backgroundColor: fill(),
        }}
      />
    </View>
  );
}
