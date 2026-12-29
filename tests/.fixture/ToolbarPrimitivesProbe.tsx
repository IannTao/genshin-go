//! Isolated probe entry for Phase 1 filter-toolbar primitives:
//! ToolbarCard/FilterBar/ToolbarGroup, InlineField, FilterChip icons and the
//! xs ghost toolbar reset button.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  Button,
  CompactField,
  FilterBar,
  FilterChip,
  InlineField,
  SelectControl,
  TextInput,
  ToolbarCard,
  ToolbarGroup,
} from "../../ui/design/components";
import { ICON_COMMISSION, ICON_EYE_OFF } from "../../ui/design/icons";
import {
  SPACE_4,
  TOOLBAR_SEARCH_WIDTH,
  TOOLBAR_SORT_WIDTH,
} from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function Probe() {
  const hidden = signal(false);
  const query = signal("");
  const sort = signal("catalog");
  return (
    <View
      testID="toolbar-probe"
      style={{
        width: "100%",
        padding: SPACE_4,
        gap: SPACE_4,
        backgroundColor: p().paper,
        alignItems: "stretch",
      }}
    >
      <ToolbarCard testID="probe-toolbar">
        <ToolbarGroup testID="probe-toolbar-left">
          <FilterChip
            testID="probe-chip"
            label="仅隐藏"
            icon={ICON_EYE_OFF}
            selected={hidden()}
            onPress={() => hidden.set(!hidden())}
          />
          <FilterChip
            testID="probe-chip-selected"
            label="仅委托任务"
            icon={ICON_COMMISSION}
            selected
            onPress={() => {}}
          />
          <InlineField
            label="排序"
            testID="probe-inline-field"
            labelTestID="probe-inline-label"
          >
            <SelectControl
              label="排序"
              size="sm"
              testID="probe-select"
              value={sort()}
              options={[
                { value: "catalog", label: "默认目录序" },
                { value: "rewardDesc", label: "原石从高到低" },
              ]}
              onChange={(value) => sort.set(value)}
              style={{ width: TOOLBAR_SORT_WIDTH }}
            />
          </InlineField>
        </ToolbarGroup>
        <ToolbarGroup align="end" testID="probe-toolbar-right">
          <InlineField
            label="搜索"
            testID="probe-search-field"
            labelTestID="probe-search-label"
          >
            <TextInput
              testID="probe-search"
              size="sm"
              accessibilityLabel="搜索"
              placeholder="名称、描述或编号"
              value={query()}
              onChange={({ value }) => query.set(value)}
              style={{ width: TOOLBAR_SEARCH_WIDTH }}
            />
          </InlineField>
          <Button
            testID="probe-reset"
            label="重置"
            variant="ghost"
            size="xs"
            onPress={() => {}}
          />
        </ToolbarGroup>
      </ToolbarCard>

      <FilterBar testID="probe-filter-bar">
        <ToolbarGroup testID="probe-filter-bar-left">
          <FilterChip testID="probe-filter-bar-chip" label="5 星" selected onPress={() => {}} />
        </ToolbarGroup>
        <ToolbarGroup align="end" testID="probe-filter-bar-right">
          <Button testID="probe-filter-bar-reset" label="重置" variant="ghost" size="xs" onPress={() => {}} />
        </ToolbarGroup>
      </FilterBar>

      <CompactField
        label="堆叠标签"
        testID="probe-compact-stacked"
        labelTestID="probe-compact-label"
      >
        <View
          testID="probe-compact-control"
          style={{ height: 32, backgroundColor: p().card }}
        >
          <Text>堆叠控件</Text>
        </View>
      </CompactField>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Probe />
  </Window>
));
