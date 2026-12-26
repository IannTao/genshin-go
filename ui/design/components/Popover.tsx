import type { JSX, StyleProp, ViewRef, ViewStyle } from "nsh";
import { Overlay, View, createMotion, effect, reduceMotion, signal } from "nsh";
import { MICRO, RADIUS_CONTROL, SPACE_2, SPACE_3 } from "../spacing";
import { p } from "../tokens";

const ENTER_MS = 150;
const EXIT_MS = 120;
const ENTER_SCALE = 0.95;
const EASE_OUT = [0.23, 1, 0.32, 1] as [number, number, number, number];

/**
 * Shared anchor-positioned popover built on the native NSH `Overlay`. The
 * panel enters from `scale(0.95) + opacity 0` in 150ms and exits faster in
 * 120ms, both guarded by `reduceMotion()`. It stays flat with a 1px `BORDER`
 * and no shadow; Escape and presses outside close it and restore focus to the
 * anchor (or an explicit `restoreFocus` callback). Deliberately has no
 * commentary copy slots: `label` is the accessible dialog name only.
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
  /** Optional enter animation duration in ms; defaults to 150ms. */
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
  const motion = createMotion(
    reduced()
      ? {}
      : {
          initial: { opacity: 0, scale: ENTER_SCALE },
        },
  );
  let generation = 0;
  const placement = () => props.placement ?? "bottom";
  const align = () => props.align ?? "start";
  const enterMs = () => props.enterMs ?? ENTER_MS;
  const exitMs = () => props.exitMs ?? EXIT_MS;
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
    } else {
      motion.play({
        keyframes: [
          { opacity: 0, scale: ENTER_SCALE },
          { opacity: 1, scale: 1 },
        ],
        duration: enterMs(),
        easing: EASE_OUT,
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
            { opacity: 1, scale: 1 },
            { opacity: 0, scale: ENTER_SCALE },
          ],
          duration: exitMs(),
          easing: EASE_OUT,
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
        offset={props.offset ?? 4}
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
