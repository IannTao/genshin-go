import { Text, View } from "nsh";
import { Icon, ICON_SMALL } from "./Icon";
import {
  ICON_ALERT_CIRCLE,
  ICON_ALERT_TRIANGLE,
  ICON_CHECK_CIRCLE,
  ICON_CIRCLE_DASHED,
} from "../icons";
import { RADIUS_CAPSULE, SPACE_1, SPACE_2 } from "../spacing";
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
  | "danger"
  | "pending"
  | "limited"
  | "offBanner";

interface BadgeLook {
  background: string;
  border: string;
  foreground: string;
  icon?: string;
  iconColor?: string;
  dashed?: boolean;
}

function badgeLook(tone: BadgeTone): BadgeLook {
  const c = p();
  switch (tone) {
    case "accent":
      return { background: c.navActiveBg, border: c.border, foreground: c.navActiveInk };
    case "positive":
      return {
        background: c.card,
        border: c.border,
        foreground: c.ink,
        icon: ICON_CHECK_CIRCLE,
        iconColor: c.positiveBadgeInk,
      };
    case "pending":
      return {
        background: "transparent",
        border: c.border,
        foreground: c.mutedInk,
        icon: ICON_CIRCLE_DASHED,
        iconColor: c.mutedInk,
        dashed: true,
      };
    case "negative":
      return { background: c.negativeBadgeBg, border: c.border, foreground: c.negativeBadgeInk };
    case "info":
      return { background: c.infoBadgeBg, border: c.infoBorder, foreground: c.infoBadgeInk };
    case "warning":
      return {
        background: c.warningBg,
        border: c.warningBorder,
        foreground: c.warningInk,
        icon: ICON_ALERT_TRIANGLE,
        iconColor: c.warningBadgeInk,
      };
    case "highlight":
      return { background: c.highlightBadgeBg, border: c.border, foreground: c.highlightBadgeInk };
    case "limited":
      return { background: c.upBadgeBg, border: c.upBadgeBorder, foreground: c.upBadgeInk };
    case "offBanner":
      return { background: c.lossBadgeBg, border: c.lossBadgeBorder, foreground: c.lossBadgeInk };
    case "danger":
      return {
        background: c.dangerBg,
        border: c.dangerBorder,
        foreground: c.dangerInk,
        icon: ICON_ALERT_CIRCLE,
        iconColor: c.dangerInk,
      };
    default:
      return { background: c.subtleBadgeBg, border: "transparent", foreground: c.bodyInk };
  }
}

/**
 * Capsule status badge/label at a unified 24px height with tabular numerals.
 * Positive states keep the neutral CARD surface and tint only the check icon;
 * pending states use a dashed outline with a dashed ring; warning/danger keep
 * semantic light surfaces and icons. The shared primitive owns the 999px
 * capsule radius.
 */
export function PillBadge(props: {
  label: string;
  tone?: BadgeTone;
  icon?: string;
  testID?: string;
  textTestID?: string;
}) {
  const look = () => badgeLook(props.tone ?? "neutral");
  const icon = () => props.icon ?? look().icon;
  return (
    <View
      testID={props.testID}
      style={{
        height: 24,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
        borderRadius: RADIUS_CAPSULE,
        paddingHorizontal: SPACE_2,
        borderWidth: 1,
        borderStyle: look().dashed ? "dashed" : "solid",
        borderColor: look().border,
        backgroundColor: look().background,
      }}
    >
      {icon() ? (
        <Icon
          markup={icon() ?? ""}
          color={look().iconColor ?? look().foreground}
          size={ICON_SMALL}
        />
      ) : null}
      <Text
        testID={props.textTestID}
        style={{
          fontSize: META,
          fontWeight: "500",
          color: look().foreground,
          fontVariant: ["tabular-nums"],
          numberOfLines: 1,
        }}
      >
        {props.label}
      </Text>
    </View>
  );
}
