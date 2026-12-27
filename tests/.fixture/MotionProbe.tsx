//! Isolated probe for issue 309 motion contracts: shared tooltip grace,
//! interruptible popovers/selects/dialogs, keyboard vs pointer switch, and
//! Collapsible disclosure.
import type { ViewRef } from "nsh";
import { Text, View, effect, keymap, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  Button,
  DisclosureSection,
  DragHandle,
  IconButton,
  ModalDialog,
  Popover,
  SelectControl,
  ToggleSwitch,
} from "../../ui/design/components";
import { ICON_INFO } from "../../ui/design/icons";
import { SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function MotionProbe() {
  const popoverOpen = signal(false);
  const popoverAnchor = signal<ViewRef | null>(null);
  const dialogOpen = signal(false);
  const dialogTrigger = signal<ViewRef | null>(null);
  const selectValue = signal("a");
  const toggle = signal(false);
  const switchRef = signal<ViewRef | null>(null);
  const gripRef = signal<ViewRef | null>(null);
  const gripKeys = signal(0);
  const disclosureOpen = signal(false);
  effect(() => {
    const remove = keymap.bind(
      "mod+shift+r",
      () => dialogOpen.set(true),
      { when: "always", scope: "app" },
    );
    return () => remove();
  });
  return (
    <View
      testID="motion-probe"
      style={{
        flex: 1,
        padding: SPACE_4,
        gap: SPACE_4,
        backgroundColor: p().paper,
        alignItems: "flex-start",
      }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_4 }}>
        <Button
          testID="probe-popover-open"
          label="打开浮层"
          variant="outline"
          controlRef={(node) => popoverAnchor.set(node)}
          onPress={() => popoverOpen.set(true)}
        />
        <Button
          testID="probe-popover-close"
          label="关闭浮层"
          variant="outline"
          onPress={() => popoverOpen.set(false)}
        />
      </View>
      <Popover
        open={popoverOpen()}
        onOpenChange={(open) => popoverOpen.set(open)}
        anchor={popoverAnchor()}
        label="动效浮层"
        testID="probe-popover-panel"
        placement="bottom"
        align="start"
      >
        <Text testID="probe-popover-body">浮层正文</Text>
      </Popover>
      <Button
        testID="probe-dialog-open"
        label="打开弹窗"
        variant="outline"
        controlRef={(node) => dialogTrigger.set(node)}
        onPress={() => dialogOpen.set(true)}
      />
      <ModalDialog
        open={dialogOpen()}
        title="动效弹窗"
        testID="probe-motion-dialog"
        cardTestID="probe-motion-dialog-card"
        cancelTestID="probe-motion-dialog-cancel"
        restoreFocus={() => dialogTrigger()?.focus()}
        onCancel={() => dialogOpen.set(false)}
      >
        <Text testID="probe-dialog-body">弹窗正文</Text>
      </ModalDialog>
      <SelectControl
        label="动效选项"
        testID="probe-motion-select"
        menuTestID="probe-motion-select-menu"
        value={selectValue()}
        options={[
          { value: "a", label: "选项 A", testID: "probe-motion-option-a" },
          { value: "b", label: "选项 B", testID: "probe-motion-option-b" },
        ]}
        onChange={(value) => selectValue.set(value)}
        style={{ width: 160 }}
      />
      <View testID="probe-select-value">
        <Text>{selectValue()}</Text>
      </View>
      <ToggleSwitch
        testID="probe-motion-switch"
        label="动效开关"
        checked={toggle()}
        onChange={(checked) => toggle.set(checked)}
        controlRef={(node) => switchRef.set(node)}
      />
      <Button
        testID="probe-switch-focus"
        label="聚焦开关"
        variant="outline"
        onPress={() => switchRef()?.focus()}
      />
      <View testID="probe-switch-value">
        <Text>{String(toggle())}</Text>
      </View>
      <DragHandle
        testID="probe-grip"
        label="探针拖柄"
        controlRef={(node) => gripRef.set(node)}
        onKeyDown={(event) => {
          if (event.key === "ArrowRight") gripKeys.update((value) => value + 1);
        }}
      />
      <Button
        testID="probe-grip-focus"
        label="聚焦拖柄"
        variant="outline"
        onPress={() => gripRef()?.focus()}
      />
      <View testID="probe-grip-key-count">
        <Text>{String(gripKeys())}</Text>
      </View>
      <DisclosureSection
        testID="probe-motion-disclosure"
        title="动效折叠"
        open={disclosureOpen()}
        toggleTestID="probe-motion-disclosure-toggle"
        contentTestID="probe-motion-disclosure-content"
        onToggle={() => disclosureOpen.set(!disclosureOpen())}
      >
        <Text testID="probe-disclosure-body">折叠正文</Text>
      </DisclosureSection>
      <IconButton testID="probe-tip-a" icon={ICON_INFO} label="提示甲" />
      <IconButton testID="probe-tip-b" icon={ICON_INFO} label="提示乙" />
    </View>
  );
}

mount(() => (
  <Window id="main">
    <MotionProbe />
  </Window>
));
