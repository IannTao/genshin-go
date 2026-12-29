import { Text, View, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon } from "./Icon";
import { focusRing } from "./internal";
import {
  CHIP_GAP,
  CHIP_HEIGHT,
  CHIP_ICON_SIZE,
  CHIP_PADDING_X,
  RADIUS_CONTROL,
  TOOLBAR_PILL_GAP,
  TOOLBAR_PILL_HEIGHT,
  TOOLBAR_PILL_PADDING_X,
} from "../spacing";
import { p } from "../tokens";
import { BODY, META } from "../typography";

export type FilterChipVariant = "chip" | "pill";

/**
 * Compact 28px toggle chip for filters and views. The default `variant="chip"`
 * matches the shared `.chip` design spec: 28px height, 10px horizontal
 * padding, 6px radius, 12px/500 label, 5px icon gap, `card` surface with 1px
 * `border`, and tokens `navActiveBg`/`navActiveInk` when selected (kept on
 * hover so hover never erases selection). Optional leading icon uses the same
 * ink as the label.
 *
 * `variant="pill"` matches the wishes W-06 `.gg-pill-btn` spec: 28px height,
 * 10px horizontal padding, 6px radius, 1px transparent border, transparent
 * surface, 13px/400 `mutedInk` label and 4px gap; selected uses `navActiveBg`
 * + `navActiveInk` + 1px `border` + 500 weight, non-selected hover uses
 * `navHoverBg` + `ink`. Both variants support `disabled`.
 */
export function FilterChip(props: {
  label: string;
  selected?: boolean;
  onPress: () => void;
  icon?: string;
  variant?: FilterChipVariant;
  disabled?: boolean;
  testID?: string;
  accessibilityLabel?: string;
}) {
  const selected = () => props.selected === true;
  const pill = () => props.variant === "pill";
  const hovered = signal(false);
  const hoverLift = () =>
    pill() && !selected() && hovered() && props.disabled !== true;
  const ink = () =>
    selected()
      ? p().navActiveInk
      : pill()
        ? hoverLift()
          ? p().ink
          : p().mutedInk
        : p().bodyInk;
  const background = () =>
    selected() ? p().navActiveBg : pill() ? "transparent" : p().card;
  return (
    <BaseButton
      testID={props.testID}
      role="button"
      selected={props.selected}
      disabled={props.disabled}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      accessibilityState={
        props.selected === undefined ? undefined : { selected: props.selected }
      }
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        height: pill() ? TOOLBAR_PILL_HEIGHT : CHIP_HEIGHT,
        flexShrink: 0,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "center",
        gap: pill() ? TOOLBAR_PILL_GAP : CHIP_GAP,
        paddingHorizontal: pill() ? TOOLBAR_PILL_PADDING_X : CHIP_PADDING_X,
        paddingVertical: 0,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: selected()
          ? p().border
          : pill()
            ? "transparent"
            : p().border,
        backgroundColor: background(),
      }}
      hoverStyle={{
        backgroundColor: selected()
          ? p().navActiveBg
          : pill()
            ? p().navHoverBg
            : p().controlHoverBg,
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
          fontSize: pill() ? BODY : META,
          fontWeight: pill() ? (selected() ? "500" : "400") : "500",
          color: ink(),
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}
