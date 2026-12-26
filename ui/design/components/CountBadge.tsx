import { Text, View } from "nsh";
import { RADIUS_CAPSULE, SPACE_1 } from "../spacing";
import { p } from "../tokens";
import { EYEBROW } from "../typography";

/**
 * Compact 16px capsule count badge used on icon-button corners. Solid
 * accent/danger fills with high-contrast ink keep tabular counts legible in
 * both themes; the 1px surface edge separates it from the topbar beneath.
 */
export function CountBadge(props: {
  label: string;
  tone?: "accent" | "danger";
  testID?: string;
  textTestID?: string;
}) {
  const danger = () => props.tone === "danger";
  const background = () => (danger() ? p().dangerSolidBg : p().accent);
  const foreground = () => (danger() ? p().dangerSolidInk : p().primaryInk);
  return (
    <View
      testID={props.testID}
      style={{
        minWidth: 16,
        height: 16,
        paddingHorizontal: SPACE_1,
        borderRadius: RADIUS_CAPSULE,
        borderWidth: 1,
        borderColor: p().surface,
        backgroundColor: background(),
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <Text
        testID={props.textTestID}
        style={{
          fontSize: EYEBROW,
          fontWeight: "600",
          lineHeight: 14,
          color: foreground(),
          fontVariant: ["tabular-nums"],
          numberOfLines: 1,
        }}
      >
        {props.label}
      </Text>
    </View>
  );
}
