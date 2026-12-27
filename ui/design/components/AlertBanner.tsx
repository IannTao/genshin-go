import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_ALERT_CIRCLE, ICON_CHECK_CIRCLE, ICON_INFO } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { MICRO, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../spacing";
import { alertColors, p, type Tone } from "../tokens";
import { BODY } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

const ACTION_HEIGHT = 28;

/**
 * Inline alert banner for failures, warnings and contextual feedback.
 * The leading icon aligns with the compact trailing action on a 32px first
 * row. Positive feedback (`accent`) stays restrained: neutral CARD surface,
 * INK body and only the semantic green check icon. Keep text to a concise
 * actionable reason; never use it for tutorials or implementation notes.
 */
export function AlertBanner(props: {
  tone: Tone;
  title?: string;
  message: string;
  testID?: string;
  actionLabel?: string;
  onAction?: () => void;
  actionTestID?: string;
  actionVariant?: "outline" | "primary";
}) {
  const colors = () => alertColors(p(), props.tone);
  const primaryAction = () => props.actionVariant === "primary";
  const positive = () => props.tone === "accent";
  const icon = () => {
    if (props.tone === "danger" || props.tone === "warning") return ICON_ALERT_CIRCLE;
    if (positive()) return ICON_CHECK_CIRCLE;
    return ICON_INFO;
  };
  const iconColor = () => {
    if (positive()) return p().positiveBadgeInk;
    if (props.tone === "warning") return p().warningBadgeInk;
    if (props.tone === "danger") return p().dangerInk;
    return colors().foreground;
  };
  const titleColor = () => (positive() ? p().ink : colors().foreground);
  const messageColor = () => (positive() ? p().bodyInk : colors().foreground);
  return (
    <View
      testID={props.testID}
      role="alert"
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: colors().border,
        backgroundColor: colors().background,
        minWidth: 0,
      }}
    >
      <View
        testID={props.testID ? `${props.testID}-icon` : undefined}
        style={{
          width: 32,
          height: 32,
          alignItems: "center",
          justifyContent: "center",
          flexShrink: 0,
        }}
      >
        <Icon markup={icon()} color={iconColor()} size={ICON_SMALL} />
      </View>
      <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
        {props.title ? (
          <Text
            style={{ fontSize: BODY, fontWeight: "600", color: titleColor() }}
          >
            {props.title}
          </Text>
        ) : null}
        <Text style={{ fontSize: BODY, color: messageColor() }}>{props.message}</Text>
      </View>
      {props.actionLabel && props.onAction ? (
        <BaseButton
          testID={props.actionTestID}
          role="button"
          accessibilityLabel={props.actionLabel}
          onPress={props.onAction}
          style={{
            minHeight: ACTION_HEIGHT,
            flexShrink: 0,
            paddingHorizontal: SPACE_3,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: primaryAction() ? "transparent" : p().border,
            backgroundColor: primaryAction() ? p().primaryBg : p().card,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "center",
            transitionProperty: "background-color, border-color, transform",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
          }}
          hoverStyle={{
            backgroundColor: primaryAction() ? p().primaryHoverBg : p().buttonHoverBg,
            borderColor: primaryAction() ? "transparent" : p().mutedInk,
          }}
          activeStyle={{
            backgroundColor: primaryAction() ? p().primaryPressBg : p().buttonPressBg,
            borderColor: primaryAction() ? "transparent" : p().mutedInk,
            transform: reduceMotion() ? undefined : "scale(0.97)",
          }}
          focusVisibleStyle={focusRing()}
        >
          <Text
            style={{
              fontSize: BODY,
              fontWeight: "500",
              color: primaryAction() ? p().primaryInk : p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.actionLabel}
          </Text>
        </BaseButton>
      ) : null}
    </View>
  );
}
