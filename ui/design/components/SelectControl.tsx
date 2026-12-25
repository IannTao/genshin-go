import type { KeyEvent, ScrollRef, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Overlay, Scroll, Text, View, effect, reduceMotion, signal } from "nsh";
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
 * The trigger exposes a combobox with a listbox popup; options are keyboard
 * navigable with ArrowUp/ArrowDown/Home/End, activated with Enter/Space, and
 * Escape or selection closes the menu and restores focus to the trigger.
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
  const trigger = signal<ViewRef | null>(null);
  const menu = signal<ViewRef | null>(null);
  const scroller = signal<ScrollRef | null>(null);
  const optionRefs: Array<ViewRef | null> = [];
  let activeIndex = 0;
  let focusPending = false;
  const dense = () => props.dense === true;
  const current = () => props.options.find((item) => item.value === props.value)?.label ?? props.value;
  const selectedIndex = () => {
    const index = props.options.findIndex((item) => item.value === props.value);
    return index >= 0 ? index : 0;
  };
  const closeMenu = () => {
    focusPending = false;
    open.set(false);
    trigger()?.focus();
  };
  const revealOption = (index: number) => {
    const itemHeight = dense() ? 28 : 32;
    const step = itemHeight + 2;
    const viewport = 304;
    const total = Math.max(0, props.options.length * step - 2);
    const maximum = Math.max(0, total - viewport);
    const centered = index * step - Math.max(0, (viewport - itemHeight) / 2);
    scroller()?.scrollTo({
      y: Math.max(0, Math.min(maximum, centered)),
      animated: false,
    });
  };
  const focusOption = (index: number) => {
    const count = props.options.length;
    if (count === 0) return;
    const normalized = ((index % count) + count) % count;
    activeIndex = normalized;
    optionRefs[normalized]?.focus();
    revealOption(normalized);
  };
  const openMenu = () => {
    activeIndex = selectedIndex();
    focusPending = true;
    open.set(true);
  };
  const choose = (value: string) => {
    focusPending = false;
    open.set(false);
    trigger()?.focus();
    props.onChange(value);
  };
  effect(() => {
    if (!open()) return;
    if (focusPending) {
      focusPending = false;
      focusOption(selectedIndex());
    }
  });
  const onMenuKeyDown = (event: KeyEvent) => {
    if (!open() || props.options.length === 0) return;
    if (event.key === "ArrowDown") {
      focusOption(activeIndex + 1);
    } else if (event.key === "ArrowUp") {
      focusOption(activeIndex - 1);
    } else if (event.key === "Home") {
      focusOption(0);
    } else if (event.key === "End") {
      focusOption(props.options.length - 1);
    } else if (event.key === "Escape") {
      closeMenu();
    } else if (event.key === "Tab") {
      closeMenu();
    }
  };
  return (
    <View
      style={{ minWidth: 0, flexShrink: 0 }}
      onKeyDown={(event) => {
        if (!open()) {
          if (
            event.key === "ArrowDown" ||
            event.key === "ArrowUp" ||
            event.key === "Home" ||
            event.key === "End"
          ) {
            openMenu();
          }
        } else if (event.key === "Escape") {
          closeMenu();
        }
      }}
    >
      <BaseButton
        ref={(node) => {
          trigger.set(node);
        }}
        testID={props.testID}
        role="combobox"
        accessibilityLabel={props.label}
        expanded={open()}
        hasPopup
        accessibilityControls={menu()}
        accessibilityState={{ expanded: open(), hasPopup: true }}
        onPress={() => {
          if (open()) closeMenu();
          else openMenu();
        }}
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
          anchor={trigger()}
          placement="bottom"
          align="start"
          offset={4}
          onPressOutside={closeMenu}
          onCancel={closeMenu}
        >
          <View
            ref={(node) => {
              menu.set(node);
            }}
            testID={props.menuTestID}
            role="listbox"
            accessibilityLabel={props.label}
            onKeyDown={onMenuKeyDown}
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
            <Scroll
              ref={(node) => {
                scroller.set(node);
              }}
              style={{ maxHeight: 304 }}
            >
              <View style={{ width: "100%", minWidth: 0, gap: 2 }}>
              <Each of={props.options} key={(option) => option.value}>
                {(option, index) => {
                  const selected = () => props.value === option().value;
                  return (
                    <BaseButton
                      ref={(node) => {
                        optionRefs[index()] = node;
                      }}
                      testID={
                        option().testID ??
                        (props.testID ? `${props.testID}-${option().value}` : undefined)
                      }
                      role="option"
                      accessibilityLabel={option().label}
                      selected={selected()}
                      accessibilityState={{ selected: selected() }}
                      onPress={() => choose(option().value)}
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
