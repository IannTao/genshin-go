import type { InputRef, StyleProp, ViewStyle } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Input, Button as BaseButton } from "nsh/base";
import { HintTooltip } from "./Tooltip";
import { ICON_DISMISS } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import {
  CONTROL_HEIGHT,
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_2,
  SPACE_3,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_CONTROL_PADDING_X,
} from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL, META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

const DENSE_HEIGHT = 28;
const CLEAR_SIDE = 22;

/**
 * Shared text input: 1px `BORDER` field surface plus the single 2px
 * `FOCUS_RING` drawn around the field shell on keyboard focus. Optional
 * leading icons, a compact clear button and the `invalid` error boundary stay
 * inside the flat shell with no shadow. `dense` is the unified 28px compact
 * variant, `size="sm"` is the 32px/12px toolbar control; everything else uses
 * the standard 36px control height.
 */
export function TextInput(props: {
  testID?: string;
  accessibilityLabel: string;
  placeholder?: string;
  value: string;
  onChange: (event: { value: string }) => void;
  onClear?: () => void;
  clearTestID?: string;
  invalid?: boolean;
  icon?: string;
  iconSize?: number;
  dense?: boolean;
  size?: "md" | "sm";
  controlRef?: (node: InputRef | null) => void;
  style?: StyleProp<ViewStyle>;
}) {
  const inputRef: Array<InputRef | null> = [];
  const dense = () => props.dense === true;
  const small = () => !dense() && props.size === "sm";
  const invalid = () => props.invalid === true;
  const clearSide = () => (dense() ? 20 : CLEAR_SIDE);
  return (
    <View
      testID={props.testID ? `${props.testID}-shell` : undefined}
      accessibilityState={props.invalid ? { invalid: true } : undefined}
      style={[
        {
          width: "100%",
          minWidth: 0,
          height: dense()
            ? DENSE_HEIGHT
            : small()
              ? TOOLBAR_CONTROL_HEIGHT
              : CONTROL_HEIGHT,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: dense()
            ? SPACE_2
            : small()
              ? TOOLBAR_CONTROL_PADDING_X
              : SPACE_3,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: invalid() ? p().dangerInk : p().border,
          backgroundColor: p().card,
          transitionProperty: "border-color",
          transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        },
        props.style,
      ]}
      focusWithinStyle={focusRing()}
      hoverStyle={{ borderColor: invalid() ? p().dangerInk : p().mutedInk }}
    >
      {props.icon ? (
        <View
          testID={props.testID ? `${props.testID}-icon` : undefined}
          style={{ alignItems: "center", justifyContent: "center", flexShrink: 0 }}
        >
          <Icon
            markup={props.icon}
            color={p().mutedInk}
            size={props.iconSize ?? ICON_SMALL}
          />
        </View>
      ) : null}
      <Input
        ref={(node) => {
          inputRef[0] = node;
          props.controlRef?.(node);
        }}
        testID={props.testID}
        accessibilityLabel={props.accessibilityLabel}
        accessibilityState={props.invalid ? { invalid: true } : undefined}
        placeholder={props.placeholder}
        value={props.value}
        autoCorrect={false}
        onChange={props.onChange}
        style={{
          flex: 1,
          minWidth: 1,
          alignSelf: "stretch",
          paddingHorizontal: 0,
          paddingVertical: 0,
          borderWidth: 0,
          backgroundColor: "transparent",
          color: p().ink,
          fontSize: small() ? META : dense() ? BODY : CONTROL,
          placeholderColor: p().mutedInk,
          caretColor: p().ink,
        }}
        focusVisibleStyle={{ outlineWidth: 0, outlineStyle: "none" }}
      />
      {props.onClear && props.value.length > 0 ? (
        <BaseButton
          testID={props.clearTestID ?? (props.testID ? `${props.testID}-clear` : undefined)}
          role="button"
          accessibilityLabel="清空输入"
          accessibilityHint="清空输入"
          tooltip={<HintTooltip label="清空输入" placement="bottom" />}
          onPress={() => {
            props.onClear?.();
            inputRef[0]?.focus();
          }}
          style={{
            width: clearSide(),
            height: clearSide(),
            flexShrink: 0,
            borderRadius: RADIUS_INNER,
            alignItems: "center",
            justifyContent: "center",
            backgroundColor: "transparent",
            transitionProperty: "background-color",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
            marginRight: dense() ? undefined : -MICRO,
          }}
          hoverStyle={{ backgroundColor: p().navHoverBg }}
          activeStyle={{ backgroundColor: p().buttonPressBg }}
          focusVisibleStyle={focusRing()}
        >
          <Icon markup={ICON_DISMISS} color={p().mutedInk} size={14} />
        </BaseButton>
      ) : null}
    </View>
  );
}
