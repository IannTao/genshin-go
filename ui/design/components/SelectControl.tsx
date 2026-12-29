import type { KeyEvent, ScrollRef, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Overlay, Scroll, Text, View, createMotion, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_CHECK, ICON_CHEVRON_DOWN } from "../icons";
import { Hairline } from "./Hairline";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import {
  CONTROL_HEIGHT,
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_CONTROL_PADDING_X,
} from "../spacing";
import { p } from "../tokens";
import { BODY, CONTROL, EYEBROW, META } from "../typography";
import {
  EASE_OUT_SOFT_CSS,
  EASE_OUT_STRONG,
  MOTION_HOVER_MS,
  MOTION_NONE_MS,
  MOTION_POPOVER_ENTER_MS,
  MOTION_POPOVER_EXIT_MS,
  MOTION_POPOVER_OFFSET,
  MOTION_SCALE_FROM,
  MOTION_TOGGLE_MS,
} from "../motion";

const DENSE_HEIGHT = 28;

/**
 * Compact single-choice dropdown built on the shared overlay focus contract.
 * The trigger exposes a combobox with a listbox popup; options are keyboard
 * navigable with ArrowUp/ArrowDown/Home/End, activated with Enter/Space, and
 * Escape or selection closes the menu and restores focus to the trigger.
 * `dense` matches the unified 28px inline setting control used inside plugin
 * setting rows, `size="sm"` is the 32px/12px toolbar trigger; `style` only
 * adjusts layout constraints such as trigger width.
 * Options may declare a `group` title; the selected row shows the 14px check
 * and the chevron rotates 180 degrees while open (skipped with reduced motion).
 */
export function SelectControl(props: {
  label: string;
  testID?: string;
  menuTestID?: string;
  value: string;
  options: readonly {
    value: string;
    label: string;
    testID?: string;
    group?: string;
  }[];
  onChange: (value: string) => void;
  dense?: boolean;
  size?: "md" | "sm";
  style?: StyleProp<ViewStyle>;
  menuWidth?: number;
}) {
  const open = signal(false);
  const menuVisible = signal(false);
  const closing = signal(false);
  const trigger = signal<ViewRef | null>(null);
  const menu = signal<ViewRef | null>(null);
  const scroller = signal<ScrollRef | null>(null);
  const optionRefs: Array<ViewRef | null> = [];
  let activeIndex = 0;
  let focusPending = false;
  let generation = 0;
  const reduced = () => reduceMotion();
  const motion = createMotion(
    reduced()
      ? {}
      : {
          initial: {
            opacity: 0,
            scale: MOTION_SCALE_FROM,
            translateY: -MOTION_POPOVER_OFFSET,
          },
        },
  );
  const dense = () => props.dense === true;
  const small = () => !dense() && props.size === "sm";
  const current = () => props.options.find((item) => item.value === props.value)?.label ?? props.value;
  const selectedIndex = () => {
    const index = props.options.findIndex((item) => item.value === props.value);
    return index >= 0 ? index : 0;
  };
  const optionTestID = (option: { value: string; testID?: string }) =>
    option.testID ?? (props.testID ? `${props.testID}-${option.value}` : undefined);
  const closeMenu = () => {
    if (!open()) return;
    focusPending = false;
    open.set(false);
    trigger()?.focus();
    const token = ++generation;
    if (reduced()) {
      closing.set(false);
      menuVisible.set(false);
      return;
    }
    closing.set(true);
    motion
      .play({
        keyframes: [
          {
            opacity: 0,
            scale: MOTION_SCALE_FROM,
            translateY: -MOTION_POPOVER_OFFSET,
          },
        ],
        duration: MOTION_POPOVER_EXIT_MS,
        easing: EASE_OUT_STRONG,
      })
      .then(() => {
        if (token !== generation) return;
        closing.set(false);
        menuVisible.set(false);
      });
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
    const token = ++generation;
    closing.set(false);
    menuVisible.set(true);
    open.set(true);
    if (reduced()) {
      motion.opacity.set(1);
      motion.scale.set(1);
      motion.translateY.set(0);
    } else {
      motion.play({
        keyframes: [{ opacity: 1, scale: 1, translateY: 0 }],
        duration: MOTION_POPOVER_ENTER_MS,
        easing: EASE_OUT_STRONG,
      });
    }
    return token;
  };
  const choose = (value: string) => {
    focusPending = false;
    closeMenu();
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
            minHeight: dense()
              ? DENSE_HEIGHT
              : small()
                ? TOOLBAR_CONTROL_HEIGHT
                : CONTROL_HEIGHT,
            height: small() ? TOOLBAR_CONTROL_HEIGHT : undefined,
            minWidth: dense() || small() ? 0 : 112,
            paddingLeft: dense()
              ? SPACE_2
              : small()
                ? TOOLBAR_CONTROL_PADDING_X
                : SPACE_3,
            paddingRight: SPACE_2,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_2,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: open()
              ? p().focusRing
              : dense()
                ? p().subtleCellBorder
                : p().border,
            backgroundColor: dense() ? p().subtleCellBg : p().card,
            transitionProperty: "background-color, border-color",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
          },
          props.style,
        ]}
        hoverStyle={{
          backgroundColor: dense() ? p().secondaryHoverBg : p().buttonHoverBg,
          borderColor: open() ? p().focusRing : p().mutedInk,
        }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: small() ? META : dense() ? BODY : CONTROL,
            fontWeight: dense() ? "400" : "500",
            color: p().ink,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {current()}
        </Text>
        <View
          testID={props.testID ? `${props.testID}-chevron` : undefined}
          style={{
            alignItems: "center",
            justifyContent: "center",
            flexShrink: 0,
            transform: `rotate(${open() ? 180 : 0}deg)`,
            transitionProperty: "transform",
            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_TOGGLE_MS,
            transitionTimingFunction: EASE_OUT_SOFT_CSS,
          }}
        >
          <Icon
            markup={ICON_CHEVRON_DOWN}
            color={dense() ? p().ink : p().mutedInk}
            size={ICON_SMALL}
          />
        </View>
      </BaseButton>
      <If when={menuVisible()}>
        <Overlay
          anchor={trigger()}
          placement="bottom"
          align="start"
          offset={MOTION_POPOVER_OFFSET}
          closing={closing()}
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
            style={[
              {
                minWidth: props.menuWidth ?? 210,
                maxHeight: 320,
                padding: SPACE_1,
                gap: MICRO,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().dialogSurface,
                transformOrigin: "left top",
                pointerEvents: closing() ? "none" : "auto",
              },
              motion.style,
            ]}
          >
            <Scroll
              ref={(node) => {
                scroller.set(node);
              }}
              style={{ maxHeight: 304 }}
            >
              <View style={{ width: "100%", minWidth: 0, gap: MICRO }}>
                <Each of={props.options} key={(option) => option.value}>
                  {(option, index) => {
                    const item = option();
                    const itemIndex = index();
                    const previous = itemIndex > 0 ? props.options[itemIndex - 1] : undefined;
                    const showGroup = item.group != null && item.group !== previous?.group;
                    const showDivider = showGroup && previous?.group != null;
                    const selected = () => props.value === item.value;
                    const testID = optionTestID(item);
                    return (
                      <>
                        <If when={showDivider}>
                          <Hairline style={{ marginVertical: MICRO }} />
                        </If>
                        <If when={showGroup}>
                          <Text
                            testID={
                              props.testID ? `${props.testID}-group-${itemIndex}` : undefined
                            }
                            style={{
                              fontSize: EYEBROW,
                              fontWeight: "600",
                              color: p().mutedInk,
                              paddingHorizontal: SPACE_2,
                              paddingTop: SPACE_1,
                              paddingBottom: MICRO,
                            }}
                          >
                            {item.group}
                          </Text>
                        </If>
                        <BaseButton
                          ref={(node) => {
                            optionRefs[itemIndex] = node;
                          }}
                          testID={testID}
                          role="option"
                          accessibilityLabel={item.label}
                          selected={selected()}
                          accessibilityState={{ selected: selected() }}
                          onPress={() => choose(item.value)}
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
                            justifyContent: "space-between",
                            gap: SPACE_2,
                            transitionProperty: "background-color",
                            transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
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
                              flexShrink: 1,
                            }}
                          >
                            {item.label}
                          </Text>
                          <If when={selected()}>
                            <View
                              testID={testID ? `${testID}-check` : undefined}
                              style={{
                                width: 14,
                                height: 14,
                                alignItems: "center",
                                justifyContent: "center",
                                flexShrink: 0,
                              }}
                            >
                              <Icon
                                markup={ICON_CHECK}
                                color={p().navActiveInk}
                                size={14}
                              />
                            </View>
                          </If>
                        </BaseButton>
                      </>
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
