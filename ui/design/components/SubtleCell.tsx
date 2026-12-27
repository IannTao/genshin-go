import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { CARD_HEADING, META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Borderless in-card flat grouping cell on the shared `SUBTLE_CELL_BG`
 * surface, with an optional metric `label`/`value` pair and flat hover/pressed
 * states when pressable. It is the second surface layer inside a `Card`
 * (PAPER -> CARD -> SUBTLE_CELL_BG) and never adds a second border or shadow,
 * keeping cards free of nested card-in-card frames.
 */
export function SubtleCell(props: {
  testID?: string;
  label?: string;
  value?: string;
  labelTestID?: string;
  valueTestID?: string;
  onPress?: () => void;
  controlRef?: (node: ViewRef | null) => void;
  accessibilityLabel?: string;
  selected?: boolean;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  const selected = () => props.selected === true;
  const selectedColor = () => (selected() ? p().navActiveInk : p().ink);
  const content = (
    <>
      {props.label != null ? (
        <Text
          testID={props.labelTestID}
          style={{
            fontSize: META,
            color: selected() ? p().navActiveInk : p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.label}
        </Text>
      ) : null}
      {props.value != null ? (
        <Text
          testID={props.valueTestID}
          style={{
            fontSize: CARD_HEADING,
            fontWeight: "600",
            color: selectedColor(),
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {props.value}
        </Text>
      ) : null}
      {props.children}
    </>
  );
  const cellStyle = (): ViewStyle => ({
    minWidth: 0,
    padding: SPACE_3,
    gap: props.label != null || props.value != null ? SPACE_1 : SPACE_2,
    borderRadius: RADIUS_CONTROL,
    backgroundColor: selected() ? p().navActiveBg : p().subtleCellBg,
  });
  if (props.onPress) {
    return (
      <BaseButton
        ref={props.controlRef}
        testID={props.testID}
        role="button"
        selected={selected()}
        accessibilityLabel={
          props.accessibilityLabel ??
          [props.label, props.value].filter((part) => part != null && part !== "").join(" ") ??
          "分组"
        }
        accessibilityState={{ selected: selected() }}
        onPress={props.onPress}
        style={[
          {
            ...cellStyle(),
            alignItems: "stretch",
            transitionProperty: "background-color, opacity",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
          },
          props.style,
        ]}
        hoverStyle={{
          backgroundColor: selected() ? p().navActiveBg : p().navHoverBg,
        }}
        activeStyle={{
          backgroundColor: selected() ? p().navActiveBg : p().buttonPressBg,
          transform: reduceMotion() ? undefined : "scale(0.97)",
        }}
        focusVisibleStyle={focusRing()}
      >
        {content}
      </BaseButton>
    );
  }
  return (
    <View testID={props.testID} style={[cellStyle(), props.style]}>
      {content}
    </View>
  );
}
