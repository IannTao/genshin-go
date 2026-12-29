import type { ViewRef } from "nsh";
import { Text, View, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon, ICON_SMALL } from "./Icon";
import { HintTooltip } from "./Tooltip";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, RADIUS_INNER, SPACE_1, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY } from "../typography";
import {
  EASE_OUT_SOFT_CSS,
  MOTION_NONE_MS,
  MOTION_SEGMENT_MS,
} from "../motion";

/**
 * Segmented single-choice radio group with a flat CONTROL track and a raised
 * CARD-face thumb (1px subtle border, zero shadow). Pointer selection slides
 * the thumb over 160ms ease-out; keyboard arrow selection and reduced-motion
 * environments switch in 0ms. Roving focus, roles and states are unchanged.
 * Options may declare an optional 16px `icon` for icon-only segmented actions
 * (the label stays the accessible name and tooltip).
 */
export function SegmentedControl(props: {
  label: string;
  options: readonly { value: string; label: string; testID?: string; icon?: string }[];
  value: string;
  onChange: (value: string) => void;
  testID?: string;
  fullWidth?: boolean;
  /** Optional access to each option control, used to restore trigger focus. */
  optionRef?: (value: string, node: ViewRef | null) => void;
  /** Let programmatic focus reach a non-selected option after a dialog closes. */
  allOptionsFocusable?: boolean;
}) {
  const refs: Array<ViewRef | null> = [];
  const geometry = props.options.map(() => ({ x: signal(0), width: signal(0) }));
  const hovered = props.options.map(() => signal(false));
  const keyboard = signal(false);
  const activeIndex = () => {
    const index = props.options.findIndex((option) => option.value === props.value);
    return index >= 0 ? index : 0;
  };
  const thumbX = () => geometry[activeIndex()]?.x() ?? 0;
  const thumbWidth = () => geometry[activeIndex()]?.width() ?? 0;
  const thumbVisible = () => thumbWidth() > 0;
  const select = (index: number) => {
    const count = props.options.length;
    if (count === 0) return;
    const normalized = ((index % count) + count) % count;
    const target = props.options[normalized];
    refs[normalized]?.focus();
    if (target && target.value !== props.value) {
      keyboard.set(true);
      props.onChange(target.value);
    }
  };
  return (
    <View
      testID={props.testID}
      role="radiogroup"
      accessibilityLabel={props.label}
      style={{
        alignSelf: props.fullWidth ? "stretch" : "flex-start",
        position: "relative",
        flexDirection: "row",
        alignItems: "center",
        gap: 2,
        padding: 2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().control,
      }}
    >
      <View
        testID={props.testID ? `${props.testID}-thumb` : undefined}
        style={{
          position: "absolute",
          top: 2,
          bottom: 2,
          left: 0,
          width: thumbVisible() ? thumbWidth() : 0,
          transform: `translateX(${thumbX()}px)`,
          borderRadius: RADIUS_INNER,
          borderWidth: thumbVisible() ? 1 : 0,
          borderColor: p().segmentedThumbBorder,
          backgroundColor: thumbVisible() ? p().segmentedThumbBg : "transparent",
          transitionProperty: "transform, background-color, border-color",
          transitionDuration: reduceMotion() || keyboard() ? MOTION_NONE_MS : MOTION_SEGMENT_MS,
          transitionTimingFunction: EASE_OUT_SOFT_CSS,
        }}
      />
      {props.options.map((option, index) => (
        <View
          onLayout={(event) => {
            const measuredX = event.bounds.origin.x;
            const measuredWidth = event.bounds.size.width;
            if (Math.abs(measuredX - geometry[index].x()) > 0.5) {
              geometry[index].x.set(measuredX);
            }
            if (Math.abs(measuredWidth - geometry[index].width()) > 0.5) {
              geometry[index].width.set(measuredWidth);
            }
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
              select(index - 1);
            } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
              select(index + 1);
            } else if (event.key === "Home") {
              select(0);
            } else if (event.key === "End") {
              select(props.options.length - 1);
            }
          }}
          style={{
            position: "relative",
            zIndex: 1,
            flexDirection: "row",
            flex: props.fullWidth ? 1 : undefined,
            minWidth: props.fullWidth ? 0 : undefined,
          }}
        >
          <BaseButton
            ref={(node) => {
              refs[index] = node;
              props.optionRef?.(option.value, node);
            }}
            testID={
              option.testID ??
              (props.testID ? `${props.testID}-${option.value}` : undefined)
            }
            role="radio"
            selected={props.value === option.value}
            focusable={props.allOptionsFocusable === true || props.value === option.value}
            accessibilityLabel={option.label}
            accessibilityState={{
              checked: props.value === option.value,
              selected: props.value === option.value,
            }}
            tooltip={
              option.icon ? <HintTooltip label={option.label} placement="bottom" /> : undefined
            }
            onMouseEnter={() => hovered[index].set(true)}
            onMouseLeave={() => hovered[index].set(false)}
            onPress={() => {
              keyboard.set(false);
              props.onChange(option.value);
            }}
            style={{
              minHeight: 28,
              flex: props.fullWidth ? 1 : undefined,
              alignItems: option.icon ? "center" : undefined,
              justifyContent: props.fullWidth || option.icon ? "center" : undefined,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_1,
              borderRadius: RADIUS_INNER,
              backgroundColor: "transparent",
            }}
            focusVisibleStyle={focusRing()}
          >
            {option.icon ? (
              <Icon
                markup={option.icon}
                color={
                  props.value === option.value || hovered[index]()
                    ? p().ink
                    : p().mutedInk
                }
                size={ICON_SMALL}
              />
            ) : (
              <Text
                style={{
                  fontSize: BODY,
                  fontWeight: props.value === option.value ? "500" : "400",
                  color:
                    props.value === option.value || hovered[index]()
                      ? p().ink
                      : p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {option.label}
              </Text>
            )}
          </BaseButton>
        </View>
      ))}
    </View>
  );
}
