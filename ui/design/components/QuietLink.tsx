import { Text, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_CHEVRON_RIGHT } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { MICRO, RADIUS_CONTROL, SPACE_1 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

const INLINE_PADDING_X = SPACE_1 + MICRO;

/**
 * Borderless inline navigation link with a right arrow and 28/32px hit area.
 * The inline size matches metadata rows (22px high, 1px/6px padding) while
 * keeping the same hover/focus surface. Replaces repeated outlined list-row
 * buttons; hover lifts onto the shared nav-active surface with accent ink
 * while staying flat.
 */
export function QuietLink(props: {
  label: string;
  onPress: () => void;
  testID?: string;
  accessibilityLabel?: string;
  size?: "compact" | "regular" | "inline";
  icon?: string;
  hideChevron?: boolean;
}) {
  const inline = props.size === "inline";
  const compact = props.size !== "regular";
  const hovered = signal(false);
  return (
    <BaseButton
      testID={props.testID}
      role="link"
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        alignSelf: "flex-start",
        flexShrink: 0,
        minHeight: inline ? 22 : compact ? 28 : 32,
        paddingHorizontal: inline ? INLINE_PADDING_X : SPACE_1,
        paddingVertical: inline ? 1 : SPACE_1,
        marginLeft: inline ? MICRO : 0,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
      }}
      hoverStyle={{ backgroundColor: p().navActiveBg }}
      activeStyle={{ backgroundColor: p().navActiveBg }}
      focusVisibleStyle={focusRing()}
    >
      {props.icon ? (
        <Icon
          markup={props.icon}
          color={hovered() ? p().navActiveInk : p().mutedInk}
          size={ICON_SMALL}
        />
      ) : null}
      <Text
        style={{
          fontSize: META,
          fontWeight: "500",
          color: hovered() ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.label}
      </Text>
      {props.hideChevron ? null : (
        <Icon
          markup={ICON_CHEVRON_RIGHT}
          color={hovered() ? p().navActiveInk : p().mutedInk}
          size={ICON_SMALL}
        />
      )}
    </BaseButton>
  );
}
