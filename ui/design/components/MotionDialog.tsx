import type { JSX, StyleProp, ViewStyle } from "nsh";
import { createMotion, effect, reduceMotion, signal } from "nsh";
import { Dialog } from "nsh/base";
import {
  EASE_OUT_STRONG,
  MOTION_DIALOG_ENTER_MS,
  MOTION_DIALOG_EXIT_MS,
  MOTION_SCALE_FROM,
} from "../motion";

/**
 * Shared modal frame for ConfirmDialog / ContentDialog / ModalDialog. NSH
 * `Dialog` only offers `slide`/`fade`/`none`, so it runs with
 * `animation="none"` and this wrapper drives the card's opacity + `scale
 * (0.96 -> 1)` through `createMotion`: 200ms enter, 150ms exit, interruptible
 * from the current value on rapid reopen. Escape is captured through
 * `closeOnEscape={false}` + `onCancel` so the exit animation always runs
 * before the native modal unmounts. Every channel is guarded by
 * `reduceMotion()`.
 */
export function MotionDialog(props: {
  open: boolean;
  testID?: string;
  role: "dialog" | "alertdialog";
  accessibilityLabel: string;
  accessibilityDescription?: string;
  closeOnBackdropPress?: boolean;
  autoFocus?: boolean;
  backdropTestID?: string;
  backdropStyle?: StyleProp<ViewStyle>;
  style?: StyleProp<ViewStyle>;
  onCancel: () => void;
  /** Called after the native dialog opens (for initial focus when the caller uses a delayed open). */
  onOpened?: () => void;
  children?: JSX.Element;
}) {
  const rendered = signal(props.open);
  const closing = signal(false);
  const reduced = () => reduceMotion();
  const scale = MOTION_SCALE_FROM;
  const motion = createMotion(
    reduced() ? {} : { initial: { opacity: 0, scale } },
  );
  let generation = 0;
  let wasOpen = false;
  effect(() => {
    const open = props.open;
    if (open === wasOpen) return;
    wasOpen = open;
    const token = ++generation;
    if (open) {
      closing.set(false);
      rendered.set(true);
      if (reduced()) {
        motion.opacity.set(1);
        motion.scale.set(1);
      } else {
        motion.play({
          keyframes: [{ opacity: 1, scale: 1 }],
          duration: MOTION_DIALOG_ENTER_MS,
          easing: EASE_OUT_STRONG,
        });
      }
      return;
    }
    if (!rendered()) return;
    if (reduced()) {
      closing.set(false);
      rendered.set(false);
      return;
    }
    closing.set(true);
    motion
      .play({
        keyframes: [{ opacity: 0, scale }],
        duration: MOTION_DIALOG_EXIT_MS,
        easing: EASE_OUT_STRONG,
      })
      .then(() => {
        if (token !== generation) return;
        closing.set(false);
        rendered.set(false);
      });
  });
  return (
    <Dialog
      testID={props.testID}
      open={rendered()}
      role={props.role}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityDescription={props.accessibilityDescription}
      closeOnEscape={false}
      closeOnBackdropPress={props.closeOnBackdropPress ?? false}
      autoFocus={props.autoFocus ?? true}
      animation="none"
      backdropTestID={props.backdropTestID}
      backdropStyle={[
        props.backdropStyle,
        closing() ? { pointerEvents: "none" } : null,
      ]}
      style={[
        props.style,
        motion.style as StyleProp<ViewStyle>,
        closing() ? { pointerEvents: "none" } : null,
      ]}
      onCancel={props.onCancel}
      onOpen={props.onOpened}
    >
      {props.children}
    </Dialog>
  );
}
