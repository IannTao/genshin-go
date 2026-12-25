//! Isolated probe entry for shared PropertyRow, NoticeBanner and SelectableButton contracts.
import { View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  NoticeBanner,
  PropertyRow,
  SelectableButton,
} from "../../ui/design/components";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function Probe() {
  const selected = signal("a");
  const notice = signal<{ tone: string; message: string } | null>({
    tone: "warning",
    message: "警告提示",
  });
  return (
    <View
      testID="design-probe"
      style={{
        flex: 1,
        padding: SPACE_4,
        gap: SPACE_2,
        backgroundColor: p().paper,
        alignItems: "flex-start",
      }}
    >
      <PropertyRow
        testID="property-regular"
        label="规则标签"
        labelTestID="property-regular-label"
        value="12345"
        valueTestID="property-regular-value"
      />
      <PropertyRow
        variant="compact"
        testID="property-compact"
        label="紧凑标签"
        labelTestID="property-compact-label"
        value="67890"
        valueTestID="property-compact-value"
      />
      <PropertyRow
        variant="compact"
        layout="stacked"
        emphasis
        testID="property-stacked"
        label="堆叠标签"
        labelTestID="property-stacked-label"
        value="42"
        valueTestID="property-stacked-value"
      />
      <NoticeBanner testID="notice-warning" notice={notice()} />
      <NoticeBanner testID="notice-empty" notice={null} />
      <SelectableButton
        testID="selectable-a"
        label="候选 A"
        selected={selected() === "a"}
        fullWidth
        align="start"
        onPress={() => selected.set("a")}
      />
      <SelectableButton
        testID="selectable-b"
        label="候选 B"
        selected={selected() === "b"}
        fullWidth
        align="start"
        onPress={() => selected.set("b")}
      />
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Probe />
  </Window>
));
