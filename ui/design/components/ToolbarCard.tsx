import type { JSX, StyleProp, ViewStyle } from "nsh";
import { View } from "nsh";
import {
  FILTER_BAR_GAP,
  FILTER_BAR_PADDING_X,
  FILTER_BAR_PADDING_Y,
  RADIUS_CONTROL,
  TOOLBAR_CARD_GAP,
  TOOLBAR_CARD_PADDING_X,
  TOOLBAR_CARD_PADDING_Y,
  TOOLBAR_GROUP_GAP,
} from "../spacing";
import { p } from "../tokens";

export type ToolbarCardVariant = "default" | "compact";

/**
 * Card-style filter toolbar aligned with the design `.toolbar-card` (10px
 * 14px padding, 10px gap) and the inventory `.filter-bar` compact variant
 * (10px 12px padding, 8px gap). The card owns the surface, 1px border and 6px
 * radius; children compose `ToolbarGroup` left/right clusters.
 */
export function ToolbarCard(props: {
  testID?: string;
  variant?: ToolbarCardVariant;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  const compact = () => props.variant === "compact";
  return (
    <View
      testID={props.testID}
      style={[
        {
          width: "100%",
          minWidth: 0,
          flexShrink: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: compact() ? FILTER_BAR_GAP : TOOLBAR_CARD_GAP,
          paddingVertical: compact() ? FILTER_BAR_PADDING_Y : TOOLBAR_CARD_PADDING_Y,
          paddingHorizontal: compact() ? FILTER_BAR_PADDING_X : TOOLBAR_CARD_PADDING_X,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
        },
        props.style,
      ]}
    >
      {props.children}
    </View>
  );
}

/** Inventory B-05 `.filter-bar` alias: compact 10px 12px padding, 8px gap. */
export function FilterBar(props: {
  testID?: string;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <ToolbarCard testID={props.testID} variant="compact" style={props.style}>
      {props.children}
    </ToolbarCard>
  );
}

/**
 * Left/right cluster inside a toolbar card. `align="end"` pins the cluster to
 * the trailing edge with `margin-left: auto` so wrappers stay single-row on
 * wide screens and wrap cleanly below it on narrow screens.
 */
export function ToolbarGroup(props: {
  testID?: string;
  align?: "start" | "end";
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={[
        {
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: TOOLBAR_GROUP_GAP,
        },
        props.align === "end" ? { marginLeft: "auto" } : null,
        props.style,
      ]}
    >
      {props.children}
    </View>
  );
}
