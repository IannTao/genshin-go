import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Overlay, View, createMotion, effect, reduceMotion, signal } from "nsh";
import { MICRO, RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import {
  EASE_OUT_STRONG,
  MOTION_NONE_MS,
  MOTION_POPOVER_ENTER_MS,
  MOTION_POPOVER_EXIT_MS,
  MOTION_POPOVER_OFFSET,
  MOTION_SCALE_FROM,
} from "../motion";

/**
 * Shared anchor-positioned popover built on the native NSH `Overlay`. The
 * panel enters in 160ms and exits faster in 120ms from `scale(0.96) + opacity
 * 0` plus a 6px trigger-anchored slide, guarded by `reduceMotion()` and
 * interruptible from its current value when reopened mid-exit. It stays flat
 * with a 1px `BORDER` and no shadow; Escape and presses outside close it and
 * restore focus to the anchor (or an explicit `restoreFocus` callback).
 * Deliberately has no commentary copy slots: `label` is the accessible dialog
 * name only.
 */
export function Popover(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  anchor: ViewRef | null;
  label: string;
  placement?: "bottom" | "top" | "left" | "right";
  align?: "start" | "center" | "end";
  offset?: number;
  width?: number;
  padding?: number;
  /** Optional enter animation duration in ms; defaults to 160ms. */
  enterMs?: number;
  /** Optional exit animation duration in ms; defaults to 120ms. */
  exitMs?: number;
  testID?: string;
  restoreFocus?: () => void;
  style?: StyleProp<ViewStyle>;
  children?: JSX.Element;
}) {
  const visible = signal(false);
  const closing = signal(false);
  const reduced = () => reduceMotion();
  const placement = () => props.placement ?? "bottom";
  const align = () => props.align ?? "start";
  const enterMs = () => props.enterMs ?? MOTION_POPOVER_ENTER_MS;
  const exitMs = () => props.exitMs ?? MOTION_POPOVER_EXIT_MS;
  const slideX = () => {
    if (placement() === "left") return MOTION_POPOVER_OFFSET;
    if (placement() === "right") return -MOTION_POPOVER_OFFSET;
    return 0;
  };
  const slideY = () => {
    if (placement() === "top") return MOTION_POPOVER_OFFSET;
    if (placement() === "bottom") return -MOTION_POPOVER_OFFSET;
    return 0;
  };
  const motion = createMotion(
    reduced()
      ? {}
      : {
          initial: {
            opacity: 0,
            scale: MOTION_SCALE_FROM,
            translateX: slideX(),
            translateY: slideY(),
          },
        },
  );
  let generation = 0;
  const transformOrigin = () => {
    const horizontal =
      align() === "end" ? "right" : align() === "start" ? "left" : "center";
    const vertical =
      placement() === "top"
        ? "bottom"
        : placement() === "left"
          ? "right"
          : placement() === "right"
            ? "left"
            : "top";
    return `${horizontal} ${vertical}`;
  };
  const restore = () => {
    if (props.restoreFocus) props.restoreFocus();
    else props.anchor?.focus();
  };
  const requestClose = () => {
    if (!props.open) return;
    props.onOpenChange(false);
  };
  effect(() => {
    const open = props.open;
    if (!open) return;
    const token = ++generation;
    closing.set(false);
    visible.set(true);
    if (reduced()) {
      motion.opacity.set(1);
      motion.scale.set(1);
      motion.translateX.set(0);
      motion.translateY.set(0);
    } else {
      motion.play({
        keyframes: [
          { opacity: 1, scale: 1, translateX: 0, translateY: 0 },
        ],
        duration: enterMs(),
        easing: EASE_OUT_STRONG,
      });
    }
    return () => {
      restore();
      if (reduced()) {
        closing.set(false);
        visible.set(false);
        return;
      }
      closing.set(true);
      motion
        .play({
          keyframes: [
            {
              opacity: 0,
              scale: MOTION_SCALE_FROM,
              translateX: slideX(),
              translateY: slideY(),
            },
          ],
          duration: exitMs(),
          easing: EASE_OUT_STRONG,
        })
        .then(() => {
          if (token !== generation) return;
          closing.set(false);
          visible.set(false);
        });
    };
  });
  return (
    <If when={visible()}>
      <Overlay
        anchor={props.anchor}
        placement={placement()}
        align={align()}
        offset={props.offset ?? MOTION_POPOVER_OFFSET}
        margin={SPACE_2}
        closing={closing()}
        onPressOutside={requestClose}
        onCancel={requestClose}
      >
        <View
          testID={props.testID}
          role="dialog"
          accessibilityLabel={props.label}
          style={[
            {
              width: props.width,
              minWidth: 0,
              padding: props.padding ?? SPACE_3,
              gap: MICRO,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().dialogSurface,
              transformOrigin: transformOrigin(),
              pointerEvents: closing() ? "none" : "auto",
            },
            motion.style,
            props.style,
          ]}
        >
          {props.children}
        </View>
      </Overlay>
    </If>
  );
}
