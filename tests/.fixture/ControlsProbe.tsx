//! Isolated fixture for shared control accessibility and keyboard contracts.
import { Text, View, mount, reduceMotion, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  Button,
  DisclosureSection,
  EmptyState,
  IconButton,
  ModalDialog,
  SegmentedControl,
  SelectControl,
  TextInput,
} from "../../ui/design/components";
import { ICON_INFO } from "../../ui/design/icons";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function ControlsFixture() {
  const selected = signal("b");
  const level = signal("1");
  const segment = signal("a");
  const disclosureOpen = signal(false);
  const dialogOpen = signal(false);
  const query = signal("");
  const iconCount = signal(0);
  const levels = Array.from({ length: 90 }, (_, index) => {
    const value = String(index + 1);
    return { value, label: `${value} 级`, testID: `probe-level-${value}` };
  });
  return (
    <View
      testID="controls-fixture"
      style={{
        flex: 1,
        minWidth: 0,
        padding: SPACE_4,
        gap: SPACE_2,
        alignItems: "flex-start",
        backgroundColor: p().paper,
      }}
    >
      <TextInput
        testID="controls-anchor"
        accessibilityLabel="控制探针锚点"
        value={query()}
        onChange={({ value }) => query.set(value)}
        style={{ width: 200 }}
      />
      <SelectControl
        label="探针选项"
        testID="probe-select"
        menuTestID="probe-select-menu"
        value={selected()}
        options={[
          { value: "a", label: "选项 A", testID: "probe-option-a" },
          { value: "b", label: "选项 B", testID: "probe-option-b" },
          { value: "c", label: "选项 C", testID: "probe-option-c" },
          { value: "d", label: "选项 D", testID: "probe-option-d" },
        ]}
        onChange={(value) => selected.set(value)}
        style={{ width: 160 }}
      />
      <View testID="probe-select-value">
        <Text>{selected()}</Text>
      </View>
      <SelectControl
        label="探针等级"
        testID="probe-level-select"
        menuTestID="probe-level-menu"
        value={level()}
        options={levels}
        onChange={(value) => level.set(value)}
        style={{ width: 160 }}
      />
      <View testID="probe-level-value">
        <Text>{level()}</Text>
      </View>
      <SegmentedControl
        label="探针分段"
        testID="probe-segment"
        value={segment()}
        options={[
          { value: "a", label: "甲", testID: "probe-segment-a" },
          { value: "b", label: "乙", testID: "probe-segment-b" },
          { value: "c", label: "丙", testID: "probe-segment-c" },
        ]}
        onChange={(value) => segment.set(value)}
      />
      <View testID="probe-segment-value">
        <Text>{segment()}</Text>
      </View>
      <IconButton
        testID="probe-icon-pressed"
        icon={ICON_INFO}
        label="已按压图标"
        pressed
        onPress={() => iconCount.update((value) => value + 1)}
      />
      <IconButton
        testID="probe-icon-unpressed"
        icon={ICON_INFO}
        label="未按压图标"
        pressed={false}
        onPress={() => iconCount.update((value) => value + 1)}
      />
      <View testID="probe-icon-count">
        <Text>{String(iconCount())}</Text>
      </View>
      <DisclosureSection
        testID="probe-disclosure"
        title="折叠探针"
        open={disclosureOpen()}
        toggleTestID="probe-disclosure-toggle"
        contentTestID="probe-disclosure-content"
        onToggle={() => disclosureOpen.update((value) => !value)}
      >
        <Text testID="probe-disclosure-body">折叠内容</Text>
      </DisclosureSection>
      <EmptyState testID="probe-empty" title="空态探针" />
      <Button
        testID="probe-dialog-open"
        label="打开探针弹窗"
        variant="secondary"
        onPress={() => dialogOpen.set(true)}
      />
      <ModalDialog
        open={dialogOpen()}
        title="弹窗标题探针"
        testID="probe-dialog"
        cancelTestID="probe-dialog-cancel"
        onCancel={() => dialogOpen.set(false)}
      >
        <Text>弹窗正文探针</Text>
      </ModalDialog>
      <Text testID="probe-motion">{reduceMotion() ? "reduced" : "normal"}</Text>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ControlsFixture />
  </Window>
));
