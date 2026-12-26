import type { JSX, ViewRef } from "nsh";
import { Scroll, Text, View, effect, reduceMotion } from "nsh";
import { Dialog } from "nsh/base";
import { Button } from "./Button";
import { Hairline } from "./Hairline";
import { RADIUS_CONTROL, SPACE_2, SPACE_3, SPACE_4, SPACE_6 } from "../spacing";
import { p } from "../tokens";
import { CARD_HEADING } from "../typography";

/** Shared modal shell for content dialogs outside the high-risk confirm flow. */
export function ModalDialog(props: {
  open: boolean;
  title: string;
  testID?: string;
  cardTestID?: string;
  cancelLabel?: string;
  cancelTestID?: string;
  maxWidth?: number;
  restoreFocus?: () => void;
  onCancel: () => void;
  children?: JSX.Element;
  footer?: JSX.Element;
}) {
  const cancelLabel = props.cancelLabel ?? "取消";
  const refs: Array<ViewRef | null> = [];
  effect(() => {
    if (!props.open) return;
    const cancel = refs[0];
    if (cancel) cancel.focus();
    return () => {
      props.restoreFocus?.();
    };
  });
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="dialog"
      accessibilityLabel={props.title}
      closeOnEscape
      closeOnBackdropPress={false}
      autoFocus
      animation={reduceMotion() ? "none" : "fade"}
      backdropStyle={{ backgroundColor: p().dialogBackdrop, opacity: 0.45 }}
      style={{
        margin: "auto",
        width: props.maxWidth ?? 560,
        maxWidth: "100%",
        maxHeight: "92%",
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
      <View
        testID={props.cardTestID}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: 0,
          flexShrink: 1,
          gap: SPACE_3,
        }}
      >
        <Text
          role="header"
          accessibilityLevel={2}
          style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
        >
          {props.title}
        </Text>
        <Scroll
          testID={props.cardTestID ? `${props.cardTestID}-scroll` : undefined}
          style={{ width: "100%", minWidth: 0, minHeight: 0, flexShrink: 1 }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>{props.children}</View>
        </Scroll>
        <Hairline />
        <View
          style={{
            width: "100%",
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "flex-end",
            gap: SPACE_2,
          }}
        >
          <Button
            label={cancelLabel}
            variant="outline"
            testID={props.cancelTestID}
            controlRef={(node) => {
              refs[0] = node;
            }}
            onPress={props.onCancel}
          />
          {props.footer}
        </View>
      </View>
    </Dialog>
  );
}
