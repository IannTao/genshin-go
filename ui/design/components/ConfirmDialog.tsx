import type { JSX, ViewRef } from "nsh";
import { Text, View, effect, keymap, reduceMotion } from "nsh";
import { Dialog } from "nsh/base";
import { Button } from "./Button";
import { RADIUS_CONTROL, SPACE_2, SPACE_4, SPACE_6 } from "../spacing";
import { p } from "../tokens";
import { BODY, CARD_HEADING } from "../typography";

/**
 * High-risk confirmation dialog that traps focus, focuses Cancel first,
 * cancels on Escape/Enter by default, and restores trigger focus on close.
 * `description` is reserved for irreversible consequences, exact targets
 * (such as full UIDs), and retained-data guarantees; never use it to restate
 * the title or explain obvious controls.
 */
export function ConfirmDialog(props: {
  open: boolean;
  title: string;
  description?: string;
  confirmLabel: string;
  cancelLabel?: string;
  destructive?: boolean;
  testID?: string;
  cardTestID?: string;
  bodyTestID?: string;
  cancelTestID?: string;
  confirmTestID?: string;
  confirmDisabled?: boolean;
  width?: number;
  children?: JSX.Element;
  restoreFocus?: () => void;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const cancelLabel = props.cancelLabel ?? "取消";
  const refs: Array<ViewRef | null> = [];
  effect(() => {
    if (!props.open) return;
    let active = 0;
    const focusActive = () => {
      const target = refs[active];
      if (target) target.focus();
    };
    focusActive();
    const cycle = () => {
      active = props.confirmDisabled ? 0 : active === 0 ? 1 : 0;
      focusActive();
    };
    const removeTab = keymap.bind("tab", cycle, {
      when: "notEditing",
      repeat: true,
      scope: "app",
    });
    const removeShiftTab = keymap.bind("shift+tab", cycle, {
      when: "notEditing",
      repeat: true,
      scope: "app",
    });
    return () => {
      removeTab();
      removeShiftTab();
      props.restoreFocus?.();
    };
  });
  const body = (
    <>
      <View style={{ gap: SPACE_2, minWidth: 0 }}>
        <Text
          role="header"
          style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
        >
          {props.title}
        </Text>
        {props.description ? (
          <View testID={props.bodyTestID}>
            <Text style={{ fontSize: BODY, color: p().bodyInk }}>{props.description}</Text>
          </View>
        ) : null}
        {props.children}
      </View>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          justifyContent: "flex-end",
          gap: SPACE_2,
        }}
      >
        <Button
          label={cancelLabel}
          variant="secondary"
          testID={
            props.cancelTestID ?? (props.testID ? `${props.testID}-cancel` : undefined)
          }
          controlRef={(node) => {
            refs[0] = node;
          }}
          onPress={props.onCancel}
        />
        <Button
          label={props.confirmLabel}
          variant={props.destructive === false ? "primary" : "danger"}
          disabled={props.confirmDisabled}
          testID={
            props.confirmTestID ?? (props.testID ? `${props.testID}-confirm` : undefined)
          }
          controlRef={(node) => {
            refs[1] = node;
          }}
          onPress={props.onConfirm}
        />
      </View>
    </>
  );
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="alertdialog"
      accessibilityLabel={props.title}
      accessibilityDescription={props.description}
      closeOnEscape
      closeOnBackdropPress={false}
      autoFocus
      animation={reduceMotion() ? "none" : "fade"}
      backdropStyle={{ backgroundColor: p().dialogBackdrop, opacity: 0.45 }}
      style={{
        margin: "auto",
        width: props.width ?? 420,
        maxWidth: "100%",
        gap: SPACE_4,
        padding: SPACE_6,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().dialogSurface,
      }}
      onOpenChange={({ open }) => {
        if (!open) props.onCancel();
      }}
    >
      <If
        when={props.cardTestID}
        else={body}
      >
        {(cardTestID) => (
          <View
            testID={cardTestID()}
            style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
          >
            {body}
          </View>
        )}
      </If>
    </Dialog>
  );
}
