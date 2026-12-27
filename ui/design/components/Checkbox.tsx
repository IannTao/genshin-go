import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { ICON_CHECK, ICON_MINUS } from "../icons";
import { RADIUS_CONTROL, RADIUS_INNER, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { BODY } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Shared 16x16 checkbox with 4px corners, checked/mixed/error/disabled states
 * and a compact hit area. It renders a semantic checkbox button with the
 * native focus ring; labels stay visible beside the box when supplied.
 */
export function Checkbox(props: {
  checked: boolean | "mixed";
  onChange?: (next: boolean) => void;
  onPress?: () => void;
  label?: string;
  accessibilityLabel?: string;
  disabled?: boolean;
  error?: boolean;
  testID?: string;
}) {
  const checked = () => props.checked !== false;
  const mixed = () => props.checked === "mixed";
  const boxColors = () => {
    if (checked()) {
      return { background: p().primaryBg, border: p().primaryBg };
    }
    if (props.error) {
      return { background: p().dangerBg, border: p().dangerInk };
    }
    return { background: p().card, border: p().border };
  };
  const label = () => props.accessibilityLabel ?? props.label ?? "复选框";
  return (
    <BaseButton
      testID={props.testID}
      role="checkbox"
      disabled={props.disabled}
      accessibilityLabel={label()}
      accessibilityState={{ checked: props.checked }}
      onPress={() => {
        props.onPress?.();
        props.onChange?.(props.checked !== true);
      }}
      style={{
        minWidth: props.label ? undefined : 28,
        minHeight: 28,
        paddingHorizontal: 0,
        paddingVertical: 0,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: props.label ? "flex-start" : "center",
        gap: SPACE_2,
        flexShrink: 0,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
      }}
      hoverStyle={props.label ? undefined : { backgroundColor: p().navHoverBg }}
      activeStyle={props.label ? undefined : { backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <View
        testID={props.testID ? `${props.testID}-box` : undefined}
        style={{
          width: 16,
          height: 16,
          borderRadius: RADIUS_INNER,
          borderWidth: 1,
          borderColor: boxColors().border,
          backgroundColor: boxColors().background,
          alignItems: "center",
          justifyContent: "center",
          flexShrink: 0,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        }}
      >
        <If when={props.checked !== false}>
          <Icon
            markup={mixed() ? ICON_MINUS : ICON_CHECK}
            color={p().primaryInk}
            size={ICON_SMALL}
          />
        </If>
      </View>
      {props.label ? (
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "500",
            color: props.disabled ? p().disabledInk : p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.label}
        </Text>
      ) : null}
    </BaseButton>
  );
}
