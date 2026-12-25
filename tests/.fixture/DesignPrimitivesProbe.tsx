//! Isolated probe entry for shared PropertyRow, NoticeBanner, SelectableButton,
//! Card, Button and SelectControl contracts.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  Button,
  Card,
  NoticeBanner,
  Pagination,
  PropertyRow,
  SelectControl,
  SelectableButton,
} from "../../ui/design/components";
import { ICON_CHEVRON_DOWN } from "../../ui/design/icons";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function Probe() {
  const selected = signal("a");
  const actionCount = signal(0);
  const selectValue = signal("a");
  const pagerPage = signal(49);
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
      <Card testID="card-default" style={{ width: 260 }}>
        <Text>默认卡片</Text>
      </Card>
      <Card nested testID="card-nested" style={{ width: 260 }}>
        <Text>卡内分组</Text>
      </Card>
      <Card
        testID="card-action"
        accessibilityLabel="可点击卡片"
        onPress={() => actionCount.update((value) => value + 1)}
        style={{ width: 260 }}
      >
        <Text testID="card-action-text">{`点击卡片 ${actionCount()}`}</Text>
      </Card>
      <Button
        testID="button-trailing"
        label="筛选"
        variant="secondary"
        trailingIcon={ICON_CHEVRON_DOWN}
        expanded={false}
        onPress={() => actionCount.update((value) => value + 1)}
      />
      <SelectControl
        dense
        label="设置项"
        testID="dense-select"
        menuTestID="dense-menu"
        value={selectValue()}
        options={[
          { value: "a", label: "选项 A", testID: "dense-option-a" },
          { value: "b", label: "选项 B", testID: "dense-option-b" },
        ]}
        onChange={(value) => selectValue.set(value)}
        style={{ width: 140 }}
        menuWidth={180}
      />
      <View testID="pagination-wide" style={{ width: "100%", maxWidth: 720, minWidth: 0 }}>
        <Pagination
          testID="probe-pager"
          page={pagerPage()}
          pageCount={100}
          status={`第 ${pagerPage() + 1}/100 页`}
          statusTestID="probe-pager-status"
          onChange={(next) => pagerPage.set(next)}
        />
      </View>
      <View testID="pagination-narrow" style={{ width: 280, minWidth: 0 }}>
        <Pagination
          testID="probe-narrow-pager"
          page={pagerPage()}
          pageCount={100}
          prevTestID="probe-narrow-prev"
          nextTestID="probe-narrow-next"
          status="窄窗"
          statusTestID="probe-narrow-status"
          onChange={(next) => pagerPage.set(next)}
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Probe />
  </Window>
));
