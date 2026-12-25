import type { JSX } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Dialog } from "nsh/base";
import { Button } from "./Button";
import { RADIUS_CONTROL, SPACE_1, SPACE_3, SPACE_6 } from "../spacing";
import { p } from "../tokens";
import { CARD_HEADING } from "../typography";

/**
 * Content dialog shell for import and acquisition forms. It traps focus in the
 * native dialog scope, focuses the safe close button first, closes on Escape
 * and restores focus to the trigger when dismissed. Deliberately has no
 * description/subtitle slot; titles and form labels must stand on their own.
 */
export function ContentDialog(props: {
  open: boolean;
  title: string;
  testID?: string;
  cardTestID?: string;
  closeTestID?: string;
  closeLabel?: string;
  width?: number;
  onClose: () => void;
  children?: JSX.Element;
}) {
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
        width: props.width ?? 560,
        maxWidth: "100%",
        maxHeight: "100%",
        gap: SPACE_3,
        padding: SPACE_6,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().dialogSurface,
      }}
      onOpenChange={({ open }) => {
        if (!open) props.onClose();
      }}
    >
      <View
        testID={props.cardTestID}
        style={{
          width: "100%",
          minWidth: 0,
          maxHeight: "100%",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "flex-start",
            gap: SPACE_3,
          }}
        >
          <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
            <Text
              role="header"
              accessibilityLevel={2}
              style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
            >
              {props.title}
            </Text>
          </View>
          <Button
            testID={props.closeTestID}
            label={props.closeLabel ?? "关闭"}
            variant="secondary"
            onPress={props.onClose}
          />
        </View>
        {props.children}
      </View>
    </Dialog>
  );
}
