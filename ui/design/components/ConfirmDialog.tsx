import type { JSX, ViewRef } from "nsh";
import { Text, View, computed, effect, keymap, platform, reduceMotion } from "nsh";
import { Dialog } from "nsh/base";
import { Button } from "./Button";
import { Icon, ICON_MEDIUM } from "./Icon";
import { Hairline } from "./Hairline";
import { ICON_ALERT_TRIANGLE } from "../icons";
import { RADIUS_CAPSULE, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6 } from "../spacing";
import { p } from "../tokens";
import { BODY, CARD_HEADING } from "../typography";

/**
 * High-risk confirmation dialog that traps focus in the native dialog modal
 * scope, focuses Cancel first, cancels on Escape/Enter by default, and restores
 * trigger focus on close. Tab/Shift+Tab cycle every enabled control inside the
 * dialog (Cancel, any interactive children, then Confirm) in both directions,
 * skipping hidden/disabled stops and revealing the focused control in scroll
 * content; with no interactive children this keeps the Cancel↔Confirm loop.
 * The grid places Cancel first in tree order and Confirm last while keeping
 * the button row visually bottom-right, so Tab starts with Cancel and reaches
 * children before the confirming action. `destructive` is explicit at every
 * call site: only irreversible delete/clear/injection actions use Danger;
 * maintenance, import and channel/settings changes use Primary.
 * `description` is reserved for irreversible consequences, exact targets
 * (such as full UIDs), and retained-data guarantees; never use it to restate
 * the title or explain obvious controls.
 */
export function ConfirmDialog(props: {
  open: boolean;
  title: string;
  description?: string;
  details?: string[];
  confirmLabel: string;
  cancelLabel?: string;
  destructive: boolean;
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
  const accessibilityDescription = () => {
    const lines = [
      props.description ?? "",
      ...(props.details ?? []),
    ].filter((line) => line.length > 0);
    return lines.length > 0 ? lines.join("；") : undefined;
  };
  const isOpen = computed(() => props.open);
  const cancelRef: Array<ViewRef | null> = [];
  const confirmRef: Array<ViewRef | null> = [];
  effect(() => {
    if (!isOpen()) return;
    if (platform.desktop) {
      // The native dialog modal scope keeps Tab/Shift+Tab across every
      // enabled control in tree order, skipping disabled or hidden stops.
      cancelRef[0]?.focus();
      return () => {
        props.restoreFocus?.();
      };
    }
    // Non-desktop hosts (including NSH's phone-like headless test engine)
    // do not stop Tab on pressable views, so keep the explicit two-button
    // safe loop there; the product target is Windows desktop.
    let active = 0;
    const focusActive = () => {
      if (active === 0) cancelRef[0]?.focus();
      else confirmRef[0]?.focus();
    };
    const step = (delta: number) => {
      active = props.confirmDisabled ? 0 : (active + delta + 2) % 2;
      focusActive();
    };
    focusActive();
    const removeTab = keymap.bind("tab", () => step(1), {
      when: "notEditing",
      repeat: true,
      scope: "app",
    });
    const removeShiftTab = keymap.bind("shift+tab", () => step(-1), {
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
    <View
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: "minmax(0, 1fr) auto auto",
        alignItems: "center",
        columnGap: SPACE_2,
        rowGap: SPACE_2,
      }}
    >
      <Button
        label={cancelLabel}
        variant="outline"
        testID={
          props.cancelTestID ?? (props.testID ? `${props.testID}-cancel` : undefined)
        }
        style={{ gridRowStart: 3, gridColumnStart: 2, justifySelf: "end" }}
        controlRef={(node) => {
          cancelRef[0] = node;
        }}
        onPress={props.onCancel}
      />
      <View
        style={{
          gridColumn: "1 / -1",
          gridRowStart: 1,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_3,
          minWidth: 0,
        }}
      >
        {props.destructive ? (
          <View
            testID={props.testID ? `${props.testID}-danger-icon` : undefined}
            style={{
              width: 36,
              height: 36,
              borderRadius: RADIUS_CAPSULE,
              backgroundColor: p().dangerIconBg,
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
            }}
          >
            <Icon markup={ICON_ALERT_TRIANGLE} color={p().dangerInk} size={ICON_MEDIUM} />
          </View>
        ) : null}
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_2 }}>
          <Text
            role="header"
            accessibilityLevel={2}
            style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
          >
            {props.title}
          </Text>
          {props.description || (props.details?.length ?? 0) > 0 ? (
            <View
              testID={props.bodyTestID}
              style={{ gap: SPACE_1, minWidth: 0 }}
            >
              {props.description ? (
                <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                  {props.description}
                </Text>
              ) : null}
              <Each of={props.details ?? []} key="index">
                {(line) => (
                  <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                    {line()}
                  </Text>
                )}
              </Each>
            </View>
          ) : null}
          {props.children}
        </View>
      </View>
      <View
        testID={props.testID ? `${props.testID}-footer-hairline` : undefined}
        style={{ gridColumn: "1 / -1", gridRowStart: 2 }}
      >
        <Hairline />
      </View>
      <Button
        label={props.confirmLabel}
        variant={props.destructive ? "danger" : "primary"}
        disabled={props.confirmDisabled}
        testID={
          props.confirmTestID ?? (props.testID ? `${props.testID}-confirm` : undefined)
        }
        style={{ gridRowStart: 3, gridColumnStart: 3, justifySelf: "end" }}
        controlRef={(node) => {
          confirmRef[0] = node;
        }}
        onPress={props.onConfirm}
      />
    </View>
  );
  return (
    <Dialog
      testID={props.testID}
      open={props.open}
      role="alertdialog"
      accessibilityLabel={props.title}
      accessibilityDescription={accessibilityDescription()}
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
