//! Inventory workspace: QueryState-driven browser, page shell and modal flows.

import { Scroll, Text, View, computed, signal } from "nsh";
import {
  AlertBanner,
  Button,
  ConfirmDialog,
  DisclosureSection,
  EmptyState,
  FilterBar,
  FilterChip,
  PageHeader,
  PageTabs,
  Pagination,
  PillBadge,
  PropertyRow,
  SegmentedControl,
  SelectControl,
  TextInput,
  ToolbarGroup,
} from "../design/components";
import { ICON_GRID, ICON_LOCK, ICON_TABLE } from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  FILTER_BAR_SEARCH_WIDTH_220,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
  TOOLBAR_SORT_WIDTH,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { CompareView } from "./compareView";
import { ImportDialog, SyncDialog } from "./dialogs";
import { InventoryEnhanceView } from "./enhanceViews";
import { InventoryTableView, ItemCard } from "./itemViews";
import { ItemInspector, SetFilterPopover } from "./parts";
import {
  RARITY_FILTERS,
  SLOT_FILTERS,
  WEAPON_TYPE_FILTERS,
} from "./query-state";
import { InventoryFilterRules, InventoryTriageView } from "./triageViews";
import {
  createInventoryWorkspaceController,
  type InventoryWorkspaceController,
  type InventoryWorkspaceProps,
} from "./workspace";

const TAB_OPTIONS = [
  { value: "weapons", label: "武器" },
  { value: "artifacts", label: "圣遗物" },
  { value: "materials", label: "材料" },
  { value: "compare", label: "快照对比" },
] as const;
const ARTIFACT_VIEW_OPTIONS = [
  { value: "all", label: "全部圣遗物" },
  { value: "triage", label: "整理清单" },
  { value: "filters", label: "刷本规则" },
  { value: "enhance", label: "强化推荐" },
] as const;
const ITEM_VIEW_OPTIONS = [
  { value: "grid", label: "网格视图", icon: ICON_GRID },
  { value: "table", label: "表格视图", icon: ICON_TABLE },
] as const;

function orderDisplayLabel(key: string): string {
  switch (key) {
    case "name":
      return "按名称";
    case "level":
      return "按等级";
    case "quantity":
      return "按数量";
    default:
      return "按品质";
  }
}

function StatusField(props: { label: string; value: string; relative?: string | null }) {
  return (
    <View
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_1,
        minWidth: 0,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        style={{
          fontSize: BODY,
          fontWeight: "500",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
      {props.relative ? (
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.relative}
        </Text>
      ) : null}
    </View>
  );
}

function InventoryBrowserView(props: {
  workspace: InventoryWorkspaceController;
  columns: number;
  filterColumns: number;
}) {
  const ws = () => props.workspace;
  const data = () => ws().data();
  const diff = () => ws().diff();
  const history = () => data()?.history;
  const status = () => data()?.status;
  const rows = () => data()?.rows ?? [];
  const orders = () => data()?.orders ?? [];
  const historyItems = () => history()?.items ?? [];
  const showList = () =>
    ws().category() !== "artifacts" || ws().artifactView() === "all";
  const summaryText = () => data()?.summary ?? "";
  const setOptions = () => data()?.setOptions ?? [];
  const setTotalCount = () =>
    setOptions().reduce((sum, option) => sum + option.count, 0);
  const hasActiveFilters = () => ws().hasActiveFilters();
  const masterDirection = () => (props.columns >= 4 ? "row" : "column");
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <View style={{ flex: 1, minWidth: 0 }}>
          <PageTabs
            label="背包分类"
            testIDPrefix="inventory-category"
            value={ws().tab()}
            options={TAB_OPTIONS}
            onChange={ws().actions.selectTab}
          />
        </View>
        <If when={ws().tab() === "artifacts"}>
          <SegmentedControl
            label="圣遗物视图"
            testID="inventory-artifact-view"
            value={ws().artifactView()}
            options={ARTIFACT_VIEW_OPTIONS}
            onChange={ws().actions.setArtifactView}
          />
        </If>
      </View>
      <If when={ws().tab() === "compare"}>
        <CompareView
          diff={ws().diff()}
          baseId={ws().compareBaseId()}
          targetId={ws().compareTargetId()}
          onBaseId={ws().actions.setCompareBase}
          onTargetId={ws().actions.setCompareTarget}
          onOpenImport={ws().actions.openImport}
          onOpenDetail={ws().actions.openDetail}
        />
      </If>
      <If when={ws().tab() !== "compare"}>
        <If when={showList()}>
          <FilterBar testID="inventory-toolbar">
            <ToolbarGroup testID="inventory-toolbar-left">
              <TextInput
                testID="inventory-search"
                size="sm"
                accessibilityLabel="查找背包物品"
                placeholder="按名称、词条或角色搜索"
                value={ws().queryText()}
                onChange={({ value }) => ws().actions.setQuery(value)}
                style={{ width: FILTER_BAR_SEARCH_WIDTH_220 }}
              />
              <ToolbarGroup
                testID="inventory-filter-rarity"
                style={{ gap: SPACE_1, flexWrap: "nowrap" }}
              >
                <Each of={RARITY_FILTERS} key={(item) => item.value}>
                  {(item) => (
                    <FilterChip
                      testID={`inventory-filter-rarity-${item().value}`}
                      label={item().label}
                      selected={ws().rarityFilter() === item().value}
                      onPress={() => ((value: string) => ws().actions.setFilter("rarity", value))(item().value)}
                    />
                  )}
                </Each>
              </ToolbarGroup>
              <If when={ws().category() === "weapons"}>
                <ToolbarGroup
                  testID="inventory-filter-weapon-type"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <Each of={WEAPON_TYPE_FILTERS} key={(item) => item.value}>
                    {(item) => (
                      <FilterChip
                        testID={`inventory-filter-weapon-type-${item().value}`}
                        label={item().label}
                        selected={ws().weaponTypeFilter() === item().value}
                        onPress={() => ((value: string) => ws().actions.setFilter("weaponType", value))(item().value)}
                      />
                    )}
                  </Each>
                </ToolbarGroup>
              </If>
              <If when={ws().category() === "artifacts"}>
                <ToolbarGroup
                  testID="inventory-filter-slot"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <Each of={SLOT_FILTERS} key={(item) => item.value}>
                    {(item) => (
                      <FilterChip
                        testID={`inventory-filter-slot-${item().value}`}
                        label={item().label}
                        selected={ws().slotFilter() === item().value}
                        onPress={() => ((value: string) => ws().actions.setFilter("slot", value))(item().value)}
                      />
                    )}
                  </Each>
                </ToolbarGroup>
                <View
                  testID="inventory-filter-set"
                  style={{ minWidth: 0, flexShrink: 0 }}
                >
                  <SetFilterPopover
                    open={ws().setPopoverOpen()}
                    onOpenChange={ws().actions.setPopoverOpen}
                    value={ws().setFilter()}
                    options={setOptions()}
                    totalCount={setTotalCount()}
                    onChange={((value: string) => ws().actions.setFilter("set", value))}
                  />
                </View>
              </If>
              <If when={ws().category() !== "materials"}>
                <ToolbarGroup
                  testID="inventory-filter-locked"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <FilterChip
                    testID="inventory-filter-locked-locked"
                    label="已锁定"
                    icon={ICON_LOCK}
                    selected={ws().lockedFilter() === "locked"}
                    onPress={() =>
                      ((value: string) => ws().actions.setFilter("locked", value))(
                        ws().lockedFilter() === "locked" ? "all" : "locked",
                      )
                    }
                  />
                </ToolbarGroup>
                <ToolbarGroup
                  testID="inventory-filter-equipped"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <FilterChip
                    testID="inventory-filter-equipped-equipped"
                    label="已装备"
                    selected={ws().equippedFilter() === "equipped"}
                    onPress={() =>
                      ((value: string) => ws().actions.setFilter("equipped", value))(
                        ws().equippedFilter() === "equipped" ? "all" : "equipped",
                      )
                    }
                  />
                </ToolbarGroup>
              </If>
            </ToolbarGroup>
            <ToolbarGroup align="end" testID="inventory-toolbar-right">
              <If when={hasActiveFilters()}>
                <Button
                  testID="inventory-filter-reset"
                  label="重置"
                  variant="ghost"
                  size="xs"
                  onPress={ws().actions.resetFilters}
                />
              </If>
              <SelectControl
                label="排序方式"
                size="sm"
                testID="inventory-order"
                menuTestID="inventory-order-menu"
                value={ws().order()}
                options={orders().map((option) => ({
                  value: option.key,
                  label: orderDisplayLabel(option.key),
                  testID: option.testId,
                }))}
                onChange={ws().actions.setOrder}
                style={{ width: TOOLBAR_SORT_WIDTH }}
              />
              <SegmentedControl
                label="物品视图"
                testID="inventory-view"
                value={ws().itemView()}
                options={ITEM_VIEW_OPTIONS}
                onChange={ws().actions.setItemView}
              />
            </ToolbarGroup>
          </FilterBar>
        </If>

        <If when={data()?.categoryRecordsMissing || data()?.missingText != null}>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>
            {data()?.missingText ?? ""}
          </Text>
        </If>

        <If when={status()}>
          {(current) => (
            <View
              testID="inventory-status-strip"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                justifyContent: "space-between",
                gap: SPACE_2,
                paddingHorizontal: SPACE_3,
                paddingVertical: SPACE_1,
                borderRadius: RADIUS_CONTROL,
                backgroundColor: p().subtleCellBg,
              }}
            >
              <View
                style={{
                  flex: 1,
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_3,
                }}
              >
                <If when={current().stale}>
                  <View testID="inventory-stale-badge">
                    <PillBadge label="数据已过期" tone="warning" />
                  </View>
                </If>
                <StatusField label="UID" value={current().uid} />
                <StatusField label="来源" value={current().sourceLabel} />
                <StatusField
                  label="上次采集"
                  value={current().capturedDisplay}
                  relative={current().capturedRelative}
                />
                <StatusField label="快照" value={current().kind} />
              </View>
              <If when={current().stale}>
                <Button
                  testID="inventory-stale-import"
                  label="导入新快照"
                  variant="secondary"
                  onPress={ws().actions.openImport}
                />
              </If>
            </View>
          )}
        </If>

        <If when={data()?.error != null && status() == null}>
          <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包快照"} />
        </If>
        <If when={data()?.error != null && status() != null}>
          <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包快照"} />
        </If>

        <If when={(data()?.historyTotal ?? 0) > 1}>
          <DisclosureSection
            toggleTestID="inventory-history-toggle"
            contentTestID="inventory-history-panel"
            title="背包快照历史"
            summary={`共 ${data()?.historyTotal ?? 0} 份快照`}
            open={ws().historyOpen()}
            onToggle={ws().actions.toggleHistory}
          >
            <View
              style={{
                width: "100%",
                minWidth: 0,
                padding: SPACE_3,
                gap: SPACE_2,
                alignItems: "stretch",
                borderRadius: RADIUS_CONTROL,
                backgroundColor: p().subtleCellBg,
              }}
            >
              <Each of={historyItems()} key={(item) => String(item.index)}>
                {(item) => (
                  <Button
                    testID={`inventory-history-${item().index}`}
                    label={item().label}
                    variant="secondary"
                    onPress={() => ws().actions.selectHistory(item().index)}
                    style={{ alignSelf: "stretch", justifyContent: "flex-start" }}
                  />
                )}
              </Each>
              <If when={(history()?.pageCount ?? 1) > 1}>
                <Pagination
                  testID="inventory-history-pager"
                  page={history()?.page ?? 0}
                  pageCount={history()?.pageCount ?? 1}
                  prevTestID="inventory-history-prev"
                  nextTestID="inventory-history-next"
                  prevLabel="上一页快照"
                  nextLabel="下一页快照"
                  statusTestID="inventory-history-status"
                  status={history()?.status ?? ""}
                  showStatus={(history()?.status ?? "") !== ""}
                  hideDisabled
                  onChange={ws().actions.setHistoryPage}
                />
              </If>
            </View>
          </DisclosureSection>
        </If>

        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: masterDirection(),
            alignItems: "flex-start",
            gap: SPACE_4,
          }}
        >
          <View
            testID="inventory-master"
            style={{ flex: 1, minWidth: 0, width: "100%", gap: SPACE_3 }}
          >
            <If when={ws().category() === "artifacts" && ws().artifactView() === "triage"}>
              <InventoryTriageView
                data={ws().triageData()}
                columns={props.filterColumns}
                filter={ws().triageFilter()}
                selectedIndex={ws().selectedItemValue()}
                uid={data()?.uid ?? null}
                resetRef={(node) => { ws().refs.resetTrigger[0] = node; }}
                onFilter={ws().actions.selectTriageFilter}
                onPage={ws().actions.setTriagePage}
                onSelect={(row) => ws().actions.selectItem(row.index)}
                onSaveSettings={ws().actions.updateTriageSettings}
                onResetSettings={ws().actions.requestResetTriage}
                onOpenImport={ws().actions.openImport}
                onOpenDetail={ws().actions.openDetail}
              />
            </If>

            <If when={ws().category() === "artifacts" && ws().artifactView() === "filters"}>
              <InventoryFilterRules
                data={ws().triageData()}
                columns={props.filterColumns}
              />
            </If>

            <If when={ws().category() === "artifacts" && ws().artifactView() === "enhance"}>
              <InventoryEnhanceView
                data={ws().enhanceData()}
                columns={props.filterColumns}
                selectedIndex={ws().selectedItemValue()}
                targetId={ws().enhanceTarget()}
                sort={ws().enhanceSort()}
                onTarget={ws().actions.selectEnhanceTarget}
                onSort={ws().actions.selectEnhanceSort}
                onPage={ws().actions.setEnhancePage}
                onSelect={(row) => ws().actions.selectItem(row.index)}
                onRemove={ws().actions.removeEnhanceCandidate}
                onRestore={ws().actions.restoreEnhanceCandidates}
                onOpenImport={ws().actions.openImport}
                onOpenDetail={ws().actions.openDetail}
              />
            </If>

            <If when={showList()}>
              <If when={data()?.emptyKind != null}>
                <EmptyState
                  testID={
                    data()?.emptyKind === "no-match"
                      ? "inventory-empty-filter"
                      : "inventory-empty-category"
                  }
                  title={data()?.emptyTitle ?? ""}
                  message={data()?.emptyMessage || undefined}
                  action={
                    data()?.emptyKind === "no-match" ? (
                      <Button
                        testID="inventory-empty-filter-clear"
                        label="清除筛选"
                        variant="primary"
                        onPress={ws().actions.resetFilters}
                      />
                    ) : (
                      <Button
                        testID="inventory-empty-category-import"
                        label="导入背包快照"
                        variant="primary"
                        onPress={ws().actions.openImport}
                      />
                    )
                  }
                />
              </If>

              <If when={(data()?.total ?? 0) > 0}>
                <View
                  testID="inventory-summary"
                  style={{ width: "100%", minWidth: 0 }}
                >
                  <Text
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {summaryText()}
                  </Text>
                </View>
                <If
                  when={ws().itemView() === "table"}
                  else={
                    <View
                      testID="inventory-list"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        display: "grid",
                        gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
                        gap: SPACE_3,
                      }}
                    >
                      <Each of={rows()} key={(row) => `${row.kind}-${row.key}-${row.index}`}>
                        {(row) => (
                          <ItemCard
                            row={row()}
                            selected={row().index === ws().selectedItemValue()}
                            onSelect={(selected) => ws().actions.selectItem(selected.index)}
                            onOpenDetail={ws().actions.openDetail}
                          />
                        )}
                      </Each>
                    </View>
                  }
                >
                  <InventoryTableView
                    data={data()}
                    selectedIndex={ws().selectedItemValue()}
                    onSelect={(row) => ws().actions.selectItem(row.index)}
                    onOrder={ws().actions.setOrder}
                  />
                </If>
                <Pagination
                  testID="inventory-pager"
                  page={data()?.page ?? 0}
                  pageCount={data()?.pageCount ?? 1}
                  prevTestID="inventory-page-prev"
                  nextTestID="inventory-page-next"
                  prevLabel="上一页背包"
                  nextLabel="下一页背包"
                  showStatus={false}
                  hideDisabled
                  onChange={ws().actions.setPage}
                />
              </If>
            </If>
          </View>
          <ItemInspector
            item={ws().inspectorItem()}
            onOpenDetail={ws().actions.openDetail}
          />
        </View>
      </If>
    </View>
  );
}

export function InventoryWorkspace(props: InventoryWorkspaceProps) {
  const width = signal(1040);
  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const mainColumns = computed(() => {
    const current = width();
    if (current < OVERVIEW_ONE_COLUMN_WIDTH) return 1;
    if (current < OVERVIEW_TWO_COLUMN_WIDTH) return 2;
    if (current < 1200) return 3;
    if (current < 1500) return 4;
    return 5;
  });
  const analysisColumns = computed(() => {
    const current = width();
    if (current < OVERVIEW_TWO_COLUMN_WIDTH) return 1;
    if (current < 1500) return 2;
    return 3;
  });
  const controller = createInventoryWorkspaceController(props);
  const ws = () => controller;
  const data = () => controller.data();
  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const exportSummary = () => data()?.exportSummary ?? null;
  return (
    <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
      <Scroll testID="launcher-inventory-scroll" style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <View
          onLayout={(event) => {
            const measured = event.bounds.size.width;
            if (measured > 0 && Math.abs(measured - width()) > 0.5) {
              width.set(measured);
            }
          }}
          style={{ width: "100%", minWidth: 0, alignItems: "center" }}
        >
          <View
            testID="launcher-page-shell"
            style={{
              width: "100%",
              maxWidth: CONTENT_WIDE_MAX_WIDTH,
              minWidth: 0,
              padding: shellPadding(),
              gap: SPACE_3,
            }}
          >
            <PageHeader
              title="背包仓库"
              actions={
                <>
                  <Button
                    testID="inventory-export-snapshot"
                    label="导出背包快照"
                    variant="secondary"
                    disabled={
                      ws().data()?.uid == null ||
                      ws().data()?.hasHistory === false ||
                      ws().exporting()
                    }
                    controlRef={(node) => {
                      ws().refs.exportTrigger[0] = node;
                    }}
                    onPress={ws().actions.openExportConfirm}
                  />
                  <Button
                    testID="inventory-import-toggle"
                    label="导入背包快照"
                    variant={ws().headerImportVariant()}
                    controlRef={(node) => {
                      ws().refs.importToggle[0] = node;
                    }}
                    onPress={ws().actions.openImport}
                  />
                  <Button
                    testID="inventory-sync-toggle"
                    label="材料同步"
                    variant="secondary"
                    disabled={ws().data()?.uid == null}
                    expanded={ws().syncOpen()}
                    controlRef={(node) => {
                      ws().refs.syncToggle[0] = node;
                    }}
                    onPress={ws().actions.openSync}
                  />
                </>
              }
            />

            <If
              when={data()?.available === false && data()?.error}
              else={
                <If
                  when={data()?.uid == null}
                  else={
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                      <If
                        when={data()?.hasHistory === false}
                        else={
                          <InventoryBrowserView
                            workspace={controller}
                            columns={mainColumns()}
                            filterColumns={analysisColumns()}
                          />
                        }
                      >
                        <EmptyState
                          testID="inventory-empty-snapshot"
                          title="暂无背包快照"
                          action={
                            <Button
                              testID="inventory-empty-import"
                              label="导入背包快照"
                              variant="primary"
                              onPress={ws().actions.openImport}
                            />
                          }
                        />
                      </If>
                    </View>
                  }
                >
                  <EmptyState
                    testID="inventory-empty-state"
                    title="尚未选择游戏 UID"
                    action={
                      <Button
                        testID="inventory-empty-cta"
                        label="前往账号管理"
                        variant="primary"
                        onPress={ws().actions.openAccount}
                      />
                    }
                  />
                </If>
              }
            >
              <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包数据"} />
            </If>
          </View>
        </View>
      </Scroll>

      <ImportDialog
        open={ws().importOpen()}
        path={ws().importPath()}
        pending={ws().importPending()}
        message={ws().importMessage()}
        onPathChange={ws().actions.setImportPath}
        onPick={ws().actions.pickFile}
        onRead={ws().actions.readImport}
        onTimestampChange={ws().actions.updateImportTimestamp}
        onToggleOmitted={ws().actions.toggleOmitted}
        onPreview={ws().actions.previewImport}
        onCommit={ws().actions.commitImport}
        onCancel={ws().actions.cancelImport}
        onOpenAccount={ws().actions.openAccount}
      />

      <SyncDialog
        open={ws().syncOpen()}
        uid={props.uid()}
        sync={data()?.sync}
        syncing={ws().syncing()}
        message={ws().syncMessage()}
        onSync={ws().actions.runSync}
        onCancelSync={ws().actions.cancelSync}
        onClose={ws().actions.closeSync}
      />

      <ConfirmDialog
        open={ws().exportConfirmOpen()}
        title={`导出 UID ${data()?.uid ?? ""} 的背包快照？`}
        confirmLabel="选择保存位置"
        destructive={false}
        testID="inventory-export-dialog"
        cancelTestID="inventory-export-cancel"
        confirmTestID="inventory-export-confirm"
        width={460}
        restoreFocus={() => ws().refs.exportTrigger[0]?.focus()}
        onCancel={ws().actions.cancelExportConfirm}
        onConfirm={ws().actions.confirmExport}
      >
        <View
          testID="inventory-export-summary"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          <PropertyRow variant="compact" label="游戏 UID" value={exportSummary()?.uid ?? data()?.uid ?? ""} />
          <PropertyRow variant="compact" label="武器" value={`${exportSummary()?.weapons ?? 0} 件`} />
          <PropertyRow variant="compact" label="圣遗物" value={`${exportSummary()?.artifacts ?? 0} 件`} />
          <PropertyRow variant="compact" label="材料" value={`${exportSummary()?.materials ?? 0} 种`} />
          <PropertyRow
            variant="compact"
            label="快照时间"
            value={exportSummary()?.capturedDisplay ?? ""}
          />
        </View>
      </ConfirmDialog>

      <ConfirmDialog
        open={ws().triageResetOpen()}
        title={`恢复 UID ${data()?.uid ?? ""} 的默认整理保护规则？`}
        description="将重置保护开关与高等级阈值，并重新计算整理清单。"
        confirmLabel="恢复默认"
        destructive={false}
        testID="inventory-triage-reset-dialog"
        cancelTestID="inventory-triage-reset-cancel"
        confirmTestID="inventory-triage-reset-confirm"
        restoreFocus={() => ws().refs.resetTrigger[0]?.focus()}
        onCancel={ws().actions.cancelTriageReset}
        onConfirm={ws().actions.confirmTriageReset}
      />
    </View>
  );
}
