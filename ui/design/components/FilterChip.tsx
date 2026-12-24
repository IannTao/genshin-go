import { Text, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { BODY } from "../typography";

/**
 * Compact 28px toggle chip for filters and views. Selected state uses the
 * shared navActive surface and keeps it on hover so hover never erases selection.
 */
export function FilterChip(props: {
  label: string;
  selected?: boolean;
  onPress: () => void;
  testID?: string;
  accessibilityLabel?: string;
}) {
  const selected = () => props.selected === true;
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={props.selected}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      accessibilityState={
        props.selected === undefined ? undefined : { selected: props.selected }
      }
      onPress={props.onPress}
      style={{
        minHeight: 28,
        flexShrink: 0,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: selected() ? p().navActiveBg : p().card,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().controlHoverBg,
      }}
      activeStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <Text
        style={{
          fontSize: BODY,
          fontWeight: selected() ? "500" : "400",
          color: selected() ? p().navActiveInk : p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}
