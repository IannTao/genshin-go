import { Text, reduceMotion } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import { Icon, ICON_MEDIUM } from "./Icon";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/** 36x36 icon-only button with a required accessible label and tooltip. */
export function IconButton(props: {
  icon: string;
  label: string;
  tooltip?: string;
  testID?: string;
  pressed?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  onPress?: () => void;
}) {
  const hint = props.tooltip ?? props.label;
  return (
    <BaseButton
      testID={props.testID}
      disabled={props.disabled}
      expanded={props.expanded}
      accessibilityLabel={props.label}
      accessibilityHint={hint}
      accessibilityState={
        props.pressed === undefined ? undefined : { pressed: props.pressed }
      }
      onPress={props.onPress}
      tooltip={
        <Tooltip
          delay={150}
          placement="bottom"
          style={{
            backgroundColor: p().tooltipBg,
            borderRadius: RADIUS_CONTROL,
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderWidth: 1,
            borderColor: p().border,
          }}
        >
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{hint}</Text>
        </Tooltip>
      }
      style={{
        width: 36,
        height: 36,
        borderRadius: RADIUS_CONTROL,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: "transparent",
        transitionProperty: "background-color, transform",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{ backgroundColor: p().navHoverBg }}
      activeStyle={{
        backgroundColor: p().buttonPressBg,
        transform: reduceMotion() ? undefined : "scale(0.95)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <Icon markup={props.icon} color={p().ink} size={ICON_MEDIUM} />
    </BaseButton>
  );
}
