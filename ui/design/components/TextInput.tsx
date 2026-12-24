import type { StyleProp, ViewStyle } from "nsh";
import { Input } from "nsh/base";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL } from "../typography";

/**
 * Shared text input: 1px `BORDER` field surface plus the single 2px
 * `FOCUS_RING` with 1px offset on keyboard focus. Fields keep their 1px
 * border while focused (no second border color swap).
 *
 * `dense` is the 26px compact setting-input variant; everything else uses
 * the standard 36px control height.
 */
export function TextInput(props: {
  testID?: string;
  accessibilityLabel: string;
  placeholder?: string;
  value: string;
  onChange: (event: { value: string }) => void;
  dense?: boolean;
  style?: StyleProp<ViewStyle>;
}) {
  return (
    <Input
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      placeholder={props.placeholder}
      value={props.value}
      onChange={props.onChange}
      style={[
        {
          width: "100%",
          height: props.dense ? 26 : 36,
          minWidth: 0,
          paddingHorizontal: props.dense ? SPACE_2 : SPACE_3,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          color: p().ink,
          fontSize: props.dense ? BODY : CONTROL,
          placeholderColor: p().mutedInk,
          caretColor: p().ink,
        },
        props.style,
      ]}
      focusVisibleStyle={focusRing()}
    />
  );
}
