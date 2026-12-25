import type { JSX } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { CONTROL, META } from "../typography";

/**
 * Controlled disclosure section with a chevron header and collapsible content.
 * `summary` is only for compact metadata such as counts or timestamps, never
 * for descriptions of what the section does.
 */
export function DisclosureSection(props: {
  testID?: string;
  title: string;
  summary?: string;
  open: boolean;
  onToggle: () => void;
  toggleTestID?: string;
  contentTestID?: string;
  children?: JSX.Element;
}) {
  return (
    <View testID={props.testID} style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <BaseButton
        testID={props.toggleTestID}
        expanded={props.open}
        accessibilityLabel={props.title}
        accessibilityState={{ expanded: props.open }}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: CONTROL_HEIGHT,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().surface,
          transitionProperty: "background-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
        disabledStyle={{ opacity: 0.5 }}
      >
        <Icon
          markup={props.open ? ICON_CHEVRON_DOWN : ICON_CHEVRON_RIGHT}
          color={p().mutedInk}
          size={ICON_SMALL}
        />
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {props.title}
        </Text>
        {props.summary ? (
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.summary}
          </Text>
        ) : null}
      </BaseButton>
      <If when={props.open}>
        <View testID={props.contentTestID} style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          {props.children}
        </View>
      </If>
    </View>
  );
}
