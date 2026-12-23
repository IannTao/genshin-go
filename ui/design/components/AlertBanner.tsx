import { Text, View } from "nsh";
import { ICON_ALERT_CIRCLE, ICON_CHECK_CIRCLE, ICON_INFO } from "../icons";
import { Icon, ICON_MEDIUM } from "./Icon";
import { RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../spacing";
import { alertColors, p, type Tone } from "../tokens";
import { BODY } from "../typography";

/**
 * Inline alert banner for failures, warnings and contextual feedback.
 * Keep text to a concise actionable reason; never use it for tutorials or
 * implementation notes.
 */
export function AlertBanner(props: {
  tone: Tone;
  title?: string;
  message: string;
  testID?: string;
}) {
  const colors = () => alertColors(p(), props.tone);
  return (
    <View
      testID={props.testID}
      role="alert"
      style={{
        flexDirection: "row",
        alignItems: "flex-start",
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
      <Icon
        markup={
          props.tone === "danger" || props.tone === "warning"
            ? ICON_ALERT_CIRCLE
            : props.tone === "accent"
              ? ICON_CHECK_CIRCLE
              : ICON_INFO
        }
        color={colors().foreground}
        size={ICON_MEDIUM}
      />
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
        {props.title ? (
          <Text style={{ fontSize: BODY, fontWeight: "600", color: colors().foreground }}>
            {props.title}
          </Text>
        ) : null}
        <Text style={{ fontSize: BODY, color: colors().foreground }}>{props.message}</Text>
      </View>
    </View>
  );
}
