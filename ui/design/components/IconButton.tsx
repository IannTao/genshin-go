import type { ViewRef } from "nsh";
import { Text, reduceMotion } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import { Icon, ICON_MEDIUM, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/**
 * Icon-only button with a required accessible label and tooltip. The default
 * ghost form is 36x36; `outline` adds a flat 1px BORDER card surface, and
 * `compact` is the 32x32 close/small affordance with a 16px icon. `size` can
 * request the explicit 28px dense affordance beside inline identity text or
 * the 30px inline row action used by compact settings rows.
 */
export function IconButton(props: {
  icon: string;
  label: string;
  tooltip?: string;
  variant?: "ghost" | "outline";
  compact?: boolean;
  size?: 28 | 30 | 32 | 36;
  testID?: string;
  pressed?: boolean;
  selected?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  controlRef?: (node: ViewRef | null) => void;
  onPress?: () => void;
}) {
  const hint = props.tooltip ?? props.label;
  const compact = () => props.compact === true;
  const outlined = () => props.variant === "outline";
  const isSelected = () => props.selected === true;
  const side = () => props.size ?? (compact() ? 32 : 36);
  const colors = () => {
    const c = p();
    if (isSelected()) {
      return {
        background: c.navActiveBg,
        border: c.navActiveBg,
        hoverBackground: c.navActiveBg,
        hoverBorder: c.navActiveBg,
        activeBackground: c.navActiveBg,
        icon: c.navActiveInk,
      };
    }
    return outlined()
      ? {
          background: c.card,
          border: c.border,
          hoverBackground: c.buttonHoverBg,
          hoverBorder: c.mutedInk,
          activeBackground: c.buttonPressBg,
          icon: c.ink,
        }
      : {
          background: "transparent",
          border: "transparent",
          hoverBackground: c.navHoverBg,
          hoverBorder: "transparent",
          activeBackground: c.buttonPressBg,
          icon: c.ink,
        };
  };
  return (
    <BaseButton
      ref={props.controlRef}
      testID={props.testID}
      disabled={props.disabled}
      expanded={props.expanded}
      selected={props.selected}
      accessibilityLabel={props.label}
      accessibilityHint={hint}
      accessibilityState={
        props.pressed === undefined && props.selected === undefined
          ? undefined
          : {
              ...(props.pressed === undefined ? {} : { pressed: props.pressed }),
              ...(props.selected === undefined ? {} : { selected: props.selected }),
            }
      }
      onPress={props.onPress}
      tooltip={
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
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{hint}</Text>
        </Tooltip>
      }
      style={{
        width: side(),
        height: side(),
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: colors().border,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: colors().background,
        transitionProperty: "background-color, border-color, transform",
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{
        backgroundColor: colors().hoverBackground,
        borderColor: colors().hoverBorder,
      }}
      activeStyle={{
        backgroundColor: colors().activeBackground,
        transform: reduceMotion() ? undefined : "scale(0.95)",
      }}
      focusVisibleStyle={focusRing()}
      disabledStyle={{ opacity: 0.5 }}
    >
      <Icon
        markup={props.icon}
        color={colors().icon}
        size={compact() || side() <= 30 ? ICON_SMALL : ICON_MEDIUM}
      />
    </BaseButton>
  );
}
