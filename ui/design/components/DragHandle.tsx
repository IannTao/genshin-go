import type { KeyEvent, PanEvent, ViewRef } from "nsh";
import { Text, View, reduceMotion, signal } from "nsh";
import { Tooltip } from "nsh/base";
import { ICON_GRIP } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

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
          <Text style={{ fontSize: META, color: p().tooltipInk }}>{props.label}</Text>
        </Tooltip>
      }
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
        transitionDuration: reduceMotion() ? 0 : 120,
      }}
      hoverStyle={{ backgroundColor: p().navHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Icon markup={ICON_GRIP} color={p().mutedInk} size={ICON_SMALL} />
    </View>
  );
}
