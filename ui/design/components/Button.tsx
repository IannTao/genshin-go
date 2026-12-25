import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Text, reduceMotion } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import { Icon, ICON_MEDIUM } from "./Icon";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { CONTROL, META } from "../typography";

type ButtonVariant = "primary" | "secondary" | "danger" | "dangerQuiet" | "ghost";

function buttonColors(variant: ButtonVariant) {
  const c = p();
  switch (variant) {
    case "primary":
      return {
        background: c.primaryBg,
        border: c.primaryBg,
        text: c.primaryInk,
        hover: c.primaryHoverBg,
        active: c.primaryPressBg,
      };
    case "danger":
      return {
        background: c.dangerSolidBg,
        border: c.dangerSolidBg,
        text: c.dangerSolidInk,
        hover: c.dangerHoverBg,
        active: c.dangerPressBg,
      };
    case "dangerQuiet":
      return {
        background: "transparent",
        border: "transparent",
        text: c.dangerInk,
        hover: c.dangerBg,
        active: c.dangerBg,
      };
    case "ghost":
      return {
        background: "transparent",
        border: "transparent",
        text: c.ink,
        hover: c.navHoverBg,
        active: c.buttonPressBg,
      };
    default:
      return {
        background: c.card,
        border: c.border,
        text: c.ink,
        hover: c.buttonHoverBg,
        active: c.buttonPressBg,
      };
  }
}

/** Standard 36px desktop button (`primary`, `secondary`, `danger`, `dangerQuiet` or `ghost`). */
export function Button(props: {
  label?: string;
  icon?: string;
  trailingIcon?: string;
  variant?: ButtonVariant;
  disabled?: boolean;
  selected?: boolean;
  expanded?: boolean;
  testID?: string;
  accessibilityLabel?: string;
  tooltip?: string;
  controlRef?: (node: ViewRef | null) => void;
  onPress?: () => void;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <BaseButton
      ref={props.controlRef}
      testID={props.testID}
      disabled={props.disabled}
      selected={props.selected}
      expanded={props.expanded}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      accessibilityState={
        props.expanded === undefined ? undefined : { expanded: props.expanded }
      }
      tooltip={
        props.tooltip ? (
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
            <Text style={{ fontSize: META, color: p().tooltipInk }}>{props.tooltip}</Text>
          </Tooltip>
        ) : undefined
      }
      onPress={props.onPress}
      style={[
        {
          minHeight: CONTROL_HEIGHT,
          paddingHorizontal: SPACE_4,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: buttonColors(props.variant ?? "secondary").border,
          backgroundColor: buttonColors(props.variant ?? "secondary").background,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "center",
          gap: SPACE_2,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        },
        props.style,
      ]}
      hoverStyle={{
        backgroundColor: buttonColors(props.variant ?? "secondary").hover,
        borderColor: buttonColors(props.variant ?? "secondary").border,
      }}
      activeStyle={{
        backgroundColor: buttonColors(props.variant ?? "secondary").active,
        transform: reduceMotion() ? undefined : "scale(0.97)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      {props.icon ? (
        <Icon
          markup={props.icon}
          color={buttonColors(props.variant ?? "secondary").text}
          size={ICON_MEDIUM}
        />
      ) : null}
      {props.label ? (
        <Text
          style={{
            fontSize: CONTROL,
            fontWeight: "500",
            color: buttonColors(props.variant ?? "secondary").text,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.label}
        </Text>
      ) : (
        props.children
      )}
      {props.trailingIcon ? (
        <Icon
          markup={props.trailingIcon}
          color={buttonColors(props.variant ?? "secondary").text}
          size={ICON_MEDIUM}
        />
      ) : null}
    </BaseButton>
  );
}
