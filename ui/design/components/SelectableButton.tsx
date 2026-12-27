import type { StyleProp, ViewStyle } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { CONTROL, META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Standard 36px selectable button for candidate pickers, data-space switches
 * and list options. Selection uses the shared navActive surface, exposes
 * `accessibilityState.selected`, and keeps the selected background on hover.
 */
export function SelectableButton(props: {
  label: string;
  meta?: string;
  selected: boolean;
  onPress: () => void;
  testID?: string;
  accessibilityLabel?: string;
  disabled?: boolean;
  fullWidth?: boolean;
  align?: "center" | "start";
  style?: StyleProp<ViewStyle>;
}) {
  const selected = () => props.selected === true;
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={selected()}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      accessibilityState={{ selected: selected() }}
      disabled={props.disabled}
      onPress={props.onPress}
      style={[
        {
          width: props.fullWidth ? "100%" : undefined,
          minWidth: 0,
          minHeight: CONTROL_HEIGHT,
          flexShrink: props.fullWidth ? 1 : 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: props.align === "start" ? "flex-start" : "center",
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: selected() ? p().navActiveBg : p().card,
          transitionProperty: "background-color",
          transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
        },
        props.style,
      ]}
      hoverStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().controlHoverBg,
      }}
      activeStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <View
        style={{
          flex: props.meta ? 1 : undefined,
          minWidth: 0,
          flexDirection: "column",
          alignItems: props.align === "start" ? "flex-start" : "center",
          gap: SPACE_1,
        }}
      >
        <Text
          style={{
            minWidth: 0,
            flexShrink: 1,
            fontSize: CONTROL,
            fontWeight: selected() ? "500" : "400",
            color: selected() ? p().navActiveInk : p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.label}
        </Text>
        {props.meta ? (
          <Text
            style={{
              minWidth: 0,
              flexShrink: 1,
              fontSize: META,
              color: selected() ? p().navActiveInk : p().mutedInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {props.meta}
          </Text>
        ) : null}
      </View>
    </BaseButton>
  );
}
