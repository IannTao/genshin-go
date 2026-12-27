import type { KeyEvent, PanEvent, ViewRef } from "nsh";
import { View, reduceMotion, signal } from "nsh";
import { HintTooltip } from "./Tooltip";
import { ICON_GRIP } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { RADIUS_CONTROL } from "../spacing";
import { p } from "../tokens";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Compact 6-dot drag grip with drag source payload, optional keyboard handler
 * and the shared focus ring. Used by reorderable card headings and lists.
 */
export function DragHandle(props: {
  label: string;
  testID?: string;
  dragValue?: unknown;
  controlRef?: (node: ViewRef | null) => void;
  onKeyDown?: (event: KeyEvent) => void;
  onPressDown?: () => void;
  onPanStart?: (event: PanEvent) => void;
  onPanEnd?: (event: PanEvent) => void;
  onPress?: () => void;
}) {
  const node = signal<ViewRef | null>(null);
  return (
    <View
      ref={(value) => {
        node.set(value);
        props.controlRef?.(value);
      }}
      testID={props.testID}
      role="button"
      focusable
      accessibilityLabel={props.label}
      accessibilityHint={props.label}
      dragValue={props.dragValue}
      onPressDown={() => props.onPressDown?.()}
      onPanStart={props.onPanStart}
      onPanEnd={props.onPanEnd}
      onPress={() => {
        props.onPress?.();
        node()?.focus();
      }}
      onKeyDown={props.onKeyDown}
      tooltip={<HintTooltip label={props.label} placement="bottom" />}
      style={{
        width: 20,
        height: 24,
        flexShrink: 0,
        borderRadius: RADIUS_CONTROL,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: "transparent",
        cursor: "grab",
        transitionProperty: "background-color",
        transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
      }}
      hoverStyle={{ backgroundColor: p().navHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Icon markup={ICON_GRIP} color={p().mutedInk} size={ICON_SMALL} />
    </View>
  );
}
