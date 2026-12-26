import type { JSX } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_CHEVRON_RIGHT } from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { PillBadge } from "./PillBadge";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { CONTROL } from "../typography";

/**
 * Controlled disclosure section with a CARD-surface title bar, hover border
 * lift, a left chevron rotating 90 degrees while open (0ms with reduced
 * motion) and a right-aligned tabular-nums summary badge. `summary` is only
 * for compact metadata such as counts or timestamps, never for descriptions
 * of what the section does.
 */
export function DisclosureSection(props: {
  testID?: string;
  title: string;
  summary?: string;
  open: boolean;
  onToggle: () => void;
  toggleTestID?: string;
  summaryTestID?: string;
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
          justifyContent: "space-between",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg, borderColor: p().mutedInk }}
        activeStyle={{ backgroundColor: p().buttonPressBg, borderColor: p().border }}
        focusVisibleStyle={focusRing()}
        disabledStyle={{ opacity: 0.5 }}
      >
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View
            testID={props.toggleTestID ? `${props.toggleTestID}-chevron` : undefined}
            style={{
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
              transform: `rotate(${props.open ? 90 : 0}deg)`,
              transformOrigin: "center",
              transitionProperty: "transform",
              transitionDuration: reduceMotion() ? 0 : 150,
              transitionTimingFunction: "cubic-bezier(0.22, 1, 0.36, 1)",
            }}
          >
            <Icon markup={ICON_CHEVRON_RIGHT} color={p().mutedInk} size={ICON_SMALL} />
          </View>
          <Text
            style={{
              fontSize: CONTROL,
              fontWeight: "500",
              color: p().ink,
              flexShrink: 1,
              minWidth: 0,
            }}
          >
            {props.title}
          </Text>
        </View>
        {props.summary ? (
          <PillBadge
            testID={
              props.summaryTestID ??
              (props.toggleTestID ? `${props.toggleTestID}-summary` : undefined)
            }
            label={props.summary}
            tone="neutral"
          />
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
