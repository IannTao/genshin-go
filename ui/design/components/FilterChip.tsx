import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon } from "./Icon";
import { focusRing } from "./internal";
import {
  CHIP_GAP,
  CHIP_HEIGHT,
  CHIP_ICON_SIZE,
  CHIP_PADDING_X,
  RADIUS_CONTROL,
} from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/**
 * Compact 28px toggle chip for filters and views, matching the shared `.chip`
 * design spec: 28px height, 10px horizontal padding, 6px radius, 12px/500
 * label, 5px icon gap and tokens `navActiveBg`/`navActiveInk` when selected
 * (kept on hover so hover never erases selection). Optional leading icon uses
 * the same ink as the label.
 */
export function FilterChip(props: {
  label: string;
  selected?: boolean;
  onPress: () => void;
  icon?: string;
  testID?: string;
  accessibilityLabel?: string;
}) {
  const selected = () => props.selected === true;
  const ink = () => (selected() ? p().navActiveInk : p().bodyInk);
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
        height: CHIP_HEIGHT,
        flexShrink: 0,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "center",
        gap: CHIP_GAP,
        paddingHorizontal: CHIP_PADDING_X,
        paddingVertical: 0,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: selected() ? p().navActiveBg : p().card,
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
      {props.icon ? (
        <View
          testID={props.testID ? `${props.testID}-icon` : undefined}
          style={{
            width: CHIP_ICON_SIZE,
            height: CHIP_ICON_SIZE,
            alignItems: "center",
            justifyContent: "center",
            flexShrink: 0,
          }}
        >
          <Icon markup={props.icon} color={ink()} size={CHIP_ICON_SIZE} />
        </View>
      ) : null}
      <Text
        style={{
          fontSize: META,
          fontWeight: "500",
          color: ink(),
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}
