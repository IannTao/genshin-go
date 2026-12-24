import { Text, View } from "nsh";
import { RADIUS_CAPSULE, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

export type BadgeTone =
  | "neutral"
  | "accent"
  | "positive"
  | "negative"
  | "info"
  | "warning"
  | "highlight"
  | "danger";

function badgeColors(tone: BadgeTone) {
  const c = p();
  switch (tone) {
    case "accent":
      return { background: c.navActiveBg, border: c.border, foreground: c.navActiveInk };
    case "positive":
      return { background: c.positiveBadgeBg, border: c.border, foreground: c.positiveBadgeInk };
    case "negative":
      return { background: c.negativeBadgeBg, border: c.border, foreground: c.negativeBadgeInk };
    case "info":
      return { background: c.infoBadgeBg, border: c.infoBorder, foreground: c.infoBadgeInk };
    case "warning":
      return { background: c.warningBadgeBg, border: c.warningBorder, foreground: c.warningBadgeInk };
    case "highlight":
      return { background: c.highlightBadgeBg, border: c.border, foreground: c.highlightBadgeInk };
    case "danger":
      return { background: c.dangerBg, border: c.dangerBorder, foreground: c.dangerInk };
    default:
      return { background: c.subtleBadgeBg, border: c.border, foreground: c.mutedInk };
  }
}

/** Capsule status badge; the shared primitive owns the 999px capsule radius. */
export function PillBadge(props: {
  label: string;
  tone?: BadgeTone;
  testID?: string;
  textTestID?: string;
}) {
  const colors = () => badgeColors(props.tone ?? "neutral");
  return (
    <View
      testID={props.testID}
      style={{
        borderRadius: RADIUS_CAPSULE,
        paddingHorizontal: SPACE_2,
        paddingVertical: 2,
        borderWidth: 1,
        borderColor: colors().border,
        backgroundColor: colors().background,
      }}
    >
      <Text
        testID={props.textTestID}
        style={{
          fontSize: META,
          fontWeight: "500",
          color: colors().foreground,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
    </View>
  );
}
