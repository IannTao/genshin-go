import type { StyleProp, ViewStyle, ViewRef } from "nsh";
import { Overlay, Scroll, Text, View, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import { ICON_CHEVRON_DOWN } from "../icons";
import {
  CONTROL_HEIGHT,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
} from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL, META } from "../typography";

/**
 * Compact single-choice dropdown built on the shared overlay focus contract.
 * `dense` matches the 28px inline setting control used inside plugin setting
 * rows; `style` only adjusts layout constraints such as trigger width.
 */
export function SelectControl(props: {
  label: string;
  testID?: string;
  menuTestID?: string;
  value: string;
  options: readonly { value: string; label: string; testID?: string }[];
  onChange: (value: string) => void;
  dense?: boolean;
  style?: StyleProp<ViewStyle>;
  menuWidth?: number;
}) {
  const open = signal(false);
  const anchor = signal<ViewRef | null>(null);
  const dense = () => props.dense === true;
  const current = () => props.options.find((item) => item.value === props.value)?.label ?? props.value;
  return (
    <View style={{ minWidth: 0, flexShrink: 0 }}>
      <BaseButton
        ref={(node) => {
          anchor.set(node);
        }}
        testID={props.testID}
        role="button"
        accessibilityLabel={props.label}
        expanded={open()}
        accessibilityState={{ expanded: open() }}
        onPress={() => open.update((value) => !value)}
        style={[
          {
            minHeight: dense() ? 28 : CONTROL_HEIGHT,
            minWidth: dense() ? 0 : 112,
            paddingHorizontal: SPACE_2,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_2,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: dense() ? p().subtleCellBorder : p().border,
            backgroundColor: dense() ? p().subtleCellBg : p().card,
            transitionProperty: "background-color",
            transitionDuration: reduceMotion() ? 0 : 120,
          },
          props.style,
        ]}
        hoverStyle={{ backgroundColor: p().controlHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: dense() ? BODY : CONTROL,
            fontWeight: dense() ? "400" : "500",
            color: p().ink,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {current()}
        </Text>
        <Icon
          markup={ICON_CHEVRON_DOWN}
          color={dense() ? p().ink : p().mutedInk}
          size={ICON_SMALL}
        />
      </BaseButton>
      <If when={open()}>
        <Overlay
          anchor={anchor()}
          placement="bottom"
          align="start"
          offset={4}
          onPressOutside={() => open.set(false)}
          onCancel={() => {
            if (open()) open.set(false);
          }}
        >
          <View
            testID={props.menuTestID}
            style={{
              minWidth: props.menuWidth ?? 148,
              maxHeight: 320,
              padding: SPACE_1,
              gap: 2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().dialogSurface,
            }}
          >
            <Scroll style={{ maxHeight: 304 }}>
              <View style={{ width: "100%", minWidth: 0, gap: 2 }}>
              <Each of={props.options} key={(option) => option.value}>
                {(option) => {
                  const selected = () => props.value === option().value;
                  return (
                    <BaseButton
                      testID={
                        option().testID ??
                        (props.testID ? `${props.testID}-${option().value}` : undefined)
                      }
                      role="button"
                      accessibilityLabel={option().label}
                      selected={selected()}
                      accessibilityState={{ selected: selected() }}
                      onPress={() => {
                        open.set(false);
                        props.onChange(option().value);
                      }}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        minHeight: dense() ? 28 : 32,
                        paddingHorizontal: SPACE_2,
                        paddingVertical: SPACE_1,
                        borderRadius: RADIUS_INNER,
                        backgroundColor: selected() ? p().navActiveBg : "transparent",
                        flexDirection: "row",
                        alignItems: "center",
                        transitionProperty: "background-color",
                        transitionDuration: reduceMotion() ? 0 : 120,
                      }}
                      hoverStyle={{
                        backgroundColor: selected() ? p().navActiveBg : p().controlHoverBg,
                      }}
                      activeStyle={{ backgroundColor: p().buttonPressBg }}
                      focusVisibleStyle={focusRing()}
                    >
                      <Text
                        style={{
                          fontSize: dense() ? META : BODY,
                          fontWeight: selected() ? "500" : "400",
                          color: selected() ? p().navActiveInk : p().ink,
                          fontVariant: ["tabular-nums"],
                          minWidth: 0,
                        }}
                      >
                        {option().label}
                      </Text>
                    </BaseButton>
                  );
                }}
              </Each>
              </View>
            </Scroll>
          </View>
        </Overlay>
      </If>
    </View>
  );
}
