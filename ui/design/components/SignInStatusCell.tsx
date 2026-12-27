import type { StyleProp, ViewStyle } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  ICON_ALERT_CIRCLE,
  ICON_CHECK_CIRCLE,
  ICON_CIRCLE_DASHED,
} from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";
import { META } from "../typography";

export type SignInStatusCellState = "complete" | "pending" | "failed" | "unchecked";

/**
 * Compact seven-day sign-in status cell. Completed days keep a neutral card
 * surface with a solid hairline border and only the check-circle icon tinted
 * positive; unchecked days use a dashed border, the subtle cell surface and a
 * muted dashed ring icon. Selection adds only the shared outer focus ring and
 * never replaces the day's own status surface or icon.
 */
export function SignInStatusCell(props: {
  testID?: string;
  date: string;
  status: string;
  state: SignInStatusCellState;
  today: boolean;
  selected: boolean;
  onPress?: () => void;
}) {
  const look = () => {
    const c = p();
    switch (props.state) {
      case "complete":
        return {
          background: c.card,
          border: c.border,
          dashed: false,
          icon: ICON_CHECK_CIRCLE,
          iconColor: c.positiveBadgeInk,
          text: c.ink,
        };
      case "failed":
        return {
          background: c.dangerBg,
          border: c.dangerBorder,
          dashed: false,
          icon: ICON_ALERT_CIRCLE,
          iconColor: c.dangerInk,
          text: c.dangerInk,
        };
      case "pending":
        return {
          background: c.subtleCellBg,
          border: c.border,
          dashed: true,
          icon: ICON_CIRCLE_DASHED,
          iconColor: c.mutedInk,
          text: c.bodyInk,
        };
      default:
        return {
          background: c.subtleCellBg,
          border: c.border,
          dashed: true,
          icon: ICON_CIRCLE_DASHED,
          iconColor: c.mutedInk,
          text: c.mutedInk,
        };
    }
  };
  const dateLabel = () =>
    props.today ? "今日" : props.date.length >= 10 ? props.date.slice(5) : props.date;
  const cell = (): StyleProp<ViewStyle> => [
    {
      width: "100%",
      minWidth: 0,
      minHeight: 56,
      paddingHorizontal: SPACE_2,
      paddingVertical: SPACE_2,
      borderRadius: RADIUS_CONTROL,
      borderWidth: 1,
      borderStyle: look().dashed ? "dashed" : "solid",
      borderColor: look().border,
      backgroundColor: look().background,
      flexDirection: "column",
      alignItems: "center",
      justifyContent: "center",
      gap: SPACE_1,
      transitionProperty: "background-color, border-color",
      transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
    },
    props.selected ? focusRing() : null,
  ];
  const content = (
    <>
      <Text
        style={{
          fontSize: META,
          fontWeight: props.today ? "600" : "400",
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {dateLabel()}
      </Text>
      <Icon markup={look().icon} color={look().iconColor} size={ICON_SMALL} />
    </>
  );
  if (!props.onPress) {
    return (
      <View testID={props.testID} style={cell()}>
        {content}
      </View>
    );
  }
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={props.selected}
      accessibilityLabel={`${props.date}${props.today ? " 今日" : ""} ${props.status}`}
      accessibilityState={{ selected: props.selected }}
      onPress={props.onPress}
      style={cell()}
      hoverStyle={{
        backgroundColor: props.state === "complete" ? p().cardHoverBg : p().navHoverBg,
        borderColor: p().mutedInk,
      }}
      activeStyle={{
        backgroundColor: p().buttonPressBg,
        borderColor: p().mutedInk,
      }}
      focusVisibleStyle={focusRing()}
    >
      {content}
    </BaseButton>
  );
}
