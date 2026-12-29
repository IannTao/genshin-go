//! TSX inventory warehouse page: scheme A master-detail inspector, grid/table
//! dual view, illustrated artifact set popover, snapshot compare tab, secure
//! modal import/export/sync flows, triage, enhance and farm-rule views.

import type { ViewRef } from "nsh";
import {
  Scroll,
  Text,
  View,
  computed,
  effect,
  linkedSignal,
  signal,
} from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  DataTable,
  DisclosureSection,
  EmptyState,
  FilterBar,
  FilterChip,
  FormRow,
  Hairline,
  InlineField,
  LoadingNote,
  ModalDialog,
  NoticeBanner,
  PageHeader,
  PageTabs,
  Pagination,
  PillBadge,
  ProgressBar,
  PropertyRow,
  QuietLink,
  RarityBadge,
  SegmentedControl,
  SelectControl,
  SwitchRow,
  TextInput,
  ToolbarCard,
  ToolbarGroup,
  type DataTableColumn,
} from "../design/components";
import { ICON_GRID, ICON_LOCK, ICON_TABLE } from "../design/icons";
import { noticeTone } from "../design/components/internal";
import {
  CONTENT_WIDE_MAX_WIDTH,
  FILTER_BAR_SEARCH_WIDTH_220,
  INVENTORY_SNAPSHOT_SELECT_WIDTH,
  MICRO,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
  TOOLBAR_SORT_WIDTH,
} from "../design/spacing";
import { p } from "../design/tokens";
import {
  BODY,
  CARD_HEADING,
  CONTROL,
  META,
} from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { LinkRef } from "../encyclopedia/types";
import { pushNotification } from "../shell/notifications";
import {
  browseInventory,
  cancelInventoryImport,
  cancelInventorySync,
  commitInventoryImport,
  diffInventorySnapshots,
  exportInventorySnapshot,
  loadInventoryEnhance,
  loadInventoryIcon,
  loadInventoryTriage,
  pickInventoryFile,
  previewInventoryImport,
  readInventoryImport,
  resetInventoryTriageSettings,
  saveInventoryTriageSettings,
  syncInventoryMaterials,
} from "./bridge";
import {
  ItemIcon,
  ItemInspector,
  OwnerBadge,
  SetFilterPopover,
} from "./parts";
import type {
  InventoryArtifactAnalysisResponse,
  InventoryArtifactViewKey,
  InventoryBrowseResponse,
  InventoryCategoryKey,
  InventoryDiffArtifact,
  InventoryDiffResponse,
  InventoryEnhanceResponse,
  InventoryEnhanceRow,
  InventoryIconRequest,
  InventoryImportMetadata,
  InventoryImportPreviewResponse,
  InventoryInspectorItem,
  InventoryItemViewKey,
  InventoryNotice,
  InventoryRow,
  InventorySetOption,
  InventorySnapshotSummary,
  InventoryTabKey,
  InventoryTriageConclusion,
  InventoryTriageRow,
  InventoryTriageSettings,
} from "./types";

export interface InventoryPageProps {
  active: () => boolean;
  uid: () => string | null;
  onOpenAccount: () => void;
}

interface PendingImportState {
  metadata: InventoryImportMetadata;
  timestamp: string;
  omittedConfirmed: boolean;
  preview: InventoryImportPreviewResponse | null;
}

interface SyncOutcome {
  uid: string;
  notice: InventoryNotice;
}

const PAGE_SIZE = 30;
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
const RARITY_FILTERS = [
  { value: "all", label: "全部星级" },
  { value: "5", label: "5 星" },
  { value: "4", label: "4 星" },
  { value: "3", label: "3 星" },
] as const;
const SLOT_FILTERS = [
  { value: "all", label: "全部位" },
  { value: "flower", label: "生之花" },
  { value: "plume", label: "死之羽" },
  { value: "sands", label: "时之沙" },
  { value: "goblet", label: "空之杯" },
  { value: "circlet", label: "理之冠" },
] as const;
const WEAPON_TYPE_FILTERS = [
  { value: "all", label: "全类型", query: "all" },
  { value: "sword", label: "单手剑", query: "单手剑" },
  { value: "polearm", label: "长柄武器", query: "长柄武器" },
  { value: "bow", label: "弓", query: "弓" },
  { value: "catalyst", label: "法器", query: "法器" },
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

function rowMatchesQuery(row: InventoryRow, rawQuery: string): boolean {
  const query = rawQuery.trim();
  if (query === "") return true;
  const lowered = query.toLowerCase();
  return (
    row.name.toLowerCase().includes(lowered) ||
    row.key.toLowerCase().includes(lowered) ||
    row.typeLabel.includes(query) ||
    "武器".includes(query) ||
    row.subtitle.includes(query) ||
    row.detail.includes(query) ||
    String(row.rarity) === query ||
    `${row.rarity}星` === query
  );
}

function pushReceipt(
  notice: InventoryNotice,
  successTitle: string,
  failureTitle: string,
  testID: string,
) {
  pushNotification({
    tone: noticeTone(notice.tone),
    title: notice.tone === "danger" || notice.tone === "warning" ? failureTitle : successTitle,
    message: notice.message,
    source: "inventory",
    testID,
  });
}

function formatNumber(value: number): string {
  const raw = String(Math.trunc(Math.abs(value)));
  const grouped = raw.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return value < 0 ? `-${grouped}` : grouped;
}

function formatDelta(delta: number): string {
  const sign = delta > 0 ? "+" : "";
  return `${sign}${formatNumber(delta)}`;
}

function deltaTone(delta: number): "positive" | "negative" | "neutral" {
  if (delta > 0) return "positive";
  if (delta < 0) return "negative";
  return "neutral";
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

function ItemCard(props: {
  row: InventoryRow;
  selected: boolean;
  onSelect: (row: InventoryRow) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const selected = () => props.selected;
  const linkText = () => (selected() ? p().navActiveInk : p().ink);
  const mutedText = () => (selected() ? p().navActiveInk : p().mutedInk);
  const bodyText = () => (selected() ? p().navActiveInk : p().bodyInk);
  return (
    <Card
      testID={row().cardTestId}
      accessibilityLabel={row().name}
      selected={selected()}
      onPress={() => props.onSelect(row())}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind={row().kind}
          rarity={row().rarity}
          size={40}
          accessibilityLabel={`${row().name}${row().rarity > 0 ? ` · ${row().rarity} 星` : ""}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: linkText(),
                minWidth: 0,
                numberOfLines: 2,
                textOverflow: "ellipsis",
              }}
            >
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: META,
                color: bodyText(),
                fontVariant: ["tabular-nums"],
                minWidth: 0,
                numberOfLines: 2,
                textOverflow: "ellipsis",
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Text
          style={{
            fontSize: META,
            color: mutedText(),
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {`${row().tag} · ${row().typeLabel}`}
        </Text>
        <If when={row().rarity > 0}>
          <RarityBadge rarity={row().rarity} />
        </If>
      </View>
      <If when={row().ownerName}>
        <OwnerBadge
          name={row().ownerName ?? ""}
          icon={row().ownerIcon ?? null}
          testID={`${row().cardTestId}-owner`}
          size={20}
        />
      </If>
      <View testID={row().detailTestId} style={{ width: "100%", minWidth: 0 }}>
        <Text
          style={{
            fontSize: META,
            color: mutedText(),
            fontVariant: ["tabular-nums"],
            minWidth: 0,
            numberOfLines: 2,
            textOverflow: "ellipsis",
          }}
        >
          {row().detail}
        </Text>
      </View>
      <If
        when={row().link}
        else={
          <Text style={{ fontSize: META, color: mutedText() }}>
            {row().missingText ?? "暂无对应资料"}
          </Text>
        }
      >
        {(link) => (
          <QuietLink
            testID={link().testId}
            label="查看资料"
            onPress={() => props.onOpenDetail(link())}
          />
        )}
      </If>
    </Card>
  );
}

function InventoryTableView(props: {
  data: InventoryBrowseResponse | null;
  selectedIndex: number;
  onSelect: (row: InventoryRow) => void;
  onOrder: (order: string) => void;
}) {
  const data = () => props.data;
  const rows = () => data()?.rows ?? [];
  const category = () => data()?.category ?? "weapons";
  const columns = (): DataTableColumn<InventoryRow>[] => {
    const nameColumn: DataTableColumn<InventoryRow> = {
      key: "name",
      label: "物品",
      sortable: true,
      flex: 2.2,
      minWidth: 168,
      render: (row) => (
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <ItemIcon
            icon={row.icon}
            testId={`${row.iconTestId}-table`}
            kind={row.kind}
            rarity={row.rarity}
            size={24}
            accessibilityLabel={row.name}
          />
          <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
            <Text
              testID={`${row.titleTestId}-table`}
              style={{
                fontSize: BODY,
                fontWeight: "600",
                color: p().ink,
                minWidth: 0,
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {row.name}
            </Text>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
                minWidth: 0,
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {row.subtitle}
            </Text>
          </View>
        </View>
      ),
    };
    const ownerColumn: DataTableColumn<InventoryRow> = {
      key: "owner",
      label: "装备者",
      flex: 1.1,
      minWidth: 96,
      render: (row) =>
        row.ownerName ? (
          <OwnerBadge
            name={row.ownerName}
            icon={row.ownerIcon ?? null}
            size={20}
          />
        ) : (
          <Text style={{ fontSize: META, color: p().mutedInk }}>未装备</Text>
        ),
    };
    const rarityColumn: DataTableColumn<InventoryRow> = {
      key: "rarity",
      label: "品质",
      sortable: true,
      numeric: true,
      flex: 0.7,
      minWidth: 72,
      render: (row) => (
        <If when={row.rarity > 0} else={<Text style={{ fontSize: META, color: p().mutedInk }}>—</Text>}>
          <RarityBadge rarity={row.rarity} />
        </If>
      ),
    };
    if (category() === "weapons") {
      return [
        nameColumn,
        {
          key: "typeLabel",
          label: "类型",
          flex: 0.8,
          minWidth: 80,
          value: (row) => row.typeLabel,
        },
        {
          key: "level",
          label: "等级",
          numeric: true,
          sortable: true,
          flex: 0.6,
          minWidth: 64,
          value: (row) => String(row.level),
        },
        {
          key: "detail",
          label: "状态",
          flex: 1.4,
          minWidth: 112,
          value: (row) => row.detail,
        },
        ownerColumn,
        rarityColumn,
      ];
    }
    if (category() === "artifacts") {
      return [
        nameColumn,
        {
          key: "slotLabel",
          label: "部位",
          flex: 0.8,
          minWidth: 76,
          value: (row) => row.slotLabel ?? row.typeLabel,
        },
        rarityColumn,
        {
          key: "level",
          label: "等级",
          numeric: true,
          sortable: true,
          flex: 0.55,
          minWidth: 60,
          value: (row) => `+${row.level}`,
        },
        {
          key: "mainStatText",
          label: "主词条",
          flex: 1.1,
          minWidth: 96,
          value: (row) => row.mainStatText ?? "",
        },
        {
          key: "locked",
          label: "锁定",
          flex: 0.55,
          minWidth: 60,
          value: (row) => (row.locked ? "已锁定" : "未锁定"),
        },
        ownerColumn,
      ];
    }
    return [
      nameColumn,
      {
        key: "typeLabel",
        label: "分类",
        flex: 0.9,
        minWidth: 88,
        value: (row) => row.typeLabel,
      },
      rarityColumn,
      {
        key: "quantity",
        label: "数量",
        numeric: true,
        sortable: true,
        flex: 0.8,
        minWidth: 84,
        value: (row) => String(row.quantity),
      },
    ];
  };
  return (
    <DataTable
      testID="inventory-table"
      label="背包物品表格"
      columns={columns()}
      rows={rows()}
      rowKey={(row) => row.index}
      selectedKey={props.selectedIndex >= 0 ? props.selectedIndex : null}
      rowTestID={(row) => `inventory-${row.kind}-row-${row.position}`}
      onRowPress={(row) => props.onSelect(row)}
      sort={{ key: data()?.order ?? "rarity", direction: "desc" }}
      onSortChange={(sort) => props.onOrder(sort.key)}
    />
  );
}

function TriageCard(props: {
  row: InventoryTriageRow;
  selected: boolean;
  onSelect: (row: InventoryTriageRow) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const selected = () => props.selected;
  const metaText = () =>
    [row().targetLabel ?? "", row().scoreText ?? ""]
      .filter((part) => part !== "")
      .join(" · ");
  const ink = () => (selected() ? p().navActiveInk : p().ink);
  const bodyInk = () => (selected() ? p().navActiveInk : p().bodyInk);
  const mutedInk = () => (selected() ? p().navActiveInk : p().mutedInk);
  return (
    <Card
      testID={row().cardTestId}
      accessibilityLabel={row().name}
      selected={selected()}
      onPress={() => props.onSelect(row())}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind={row().kind}
          rarity={row().rarity}
          size={40}
          accessibilityLabel={`${row().name} · ${row().categoryLabel}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: ink(), minWidth: 0 }}>
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: bodyInk(),
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <PillBadge label={row().categoryLabel} tone={row().categoryTone} />
        <RarityBadge rarity={row().rarity} />
        <If when={row().equipped}>
          <OwnerBadge
            name={row().ownerName ?? ""}
            icon={row().ownerIcon ?? null}
            size={20}
            testID={`${row().cardTestId}-owner`}
          />
        </If>
      </View>
      <If when={metaText() !== ""}>
        <Text
          style={{
            fontSize: META,
            color: mutedInk(),
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {metaText()}
        </Text>
      </If>
      <If when={row().artifact}>
        {(detail) => (
          <View
            testID={`${row().cardTestId}-substats`}
            style={{
              width: "100%",
              minWidth: 0,
              gap: MICRO,
              padding: SPACE_2,
              borderRadius: RADIUS_INNER,
              backgroundColor: selected() ? p().navActiveBg : p().subtleCellBg,
            }}
          >
            <If when={detail().initialLabel !== null}>
              <Text
                testID={`${row().cardTestId}-initial`}
                style={{
                  fontSize: META,
                  fontWeight: "500",
                  color: bodyInk(),
                  fontVariant: ["tabular-nums"],
                }}
              >
                {detail().initialLabel ?? ""}
              </Text>
            </If>
            <Each of={detail().substats} key={(stat) => stat.key}>
              {(stat) => (
                <Text
                  style={{
                    fontSize: META,
                    color: bodyInk(),
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {stat().text}
                </Text>
              )}
            </Each>
            <Each of={detail().unactivated} key={(stat) => stat.key}>
              {(stat) => (
                <Text
                  style={{
                    fontSize: META,
                    color: mutedInk(),
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {stat().text}
                </Text>
              )}
            </Each>
          </View>
        )}
      </If>
      <View
        testID={row().rulesTestId}
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_2,
          gap: SPACE_1,
          borderRadius: RADIUS_INNER,
          backgroundColor: selected() ? p().navActiveBg : p().subtleCellBg,
        }}
      >
        <Each of={row().rules} key={(rule) => `${rule.kind}-${rule.text}`}>
          {(rule) => (
            <Text style={{ fontSize: BODY, color: bodyInk(), minWidth: 0 }}>
              {rule().text}
            </Text>
          )}
        </Each>
      </View>
      <If
        when={row().link}
        else={
          <Text style={{ fontSize: META, color: mutedInk() }}>
            {row().missingText ?? "暂无对应资料"}
          </Text>
        }
      >
        {(link) => (
          <QuietLink
            testID={link().testId}
            label="查看资料"
            onPress={() => props.onOpenDetail(link())}
          />
        )}
      </If>
    </Card>
  );
}

function TriageControlBar(props: {
  settings: InventoryTriageSettings;
  summary: readonly {
    key: string;
    label: string;
    count: number;
  }[];
  filter: string;
  onFilter: (filter: string) => void;
  onSave: (patch: Partial<InventoryTriageSettings>) => void;
  onReset: () => void;
  resetRef: (node: ViewRef | null) => void;
  uid: string | null;
}) {
  const thresholdOptions = () => {
    const preset = [4, 8, 12, 16, 20];
    const current = props.settings.highLevelMin;
    const values = preset.includes(current)
      ? preset
      : [...preset, current].sort((left, right) => left - right);
    return values.map((value) => ({
      value: String(value),
      label: `+${value}`,
    }));
  };
  const total = () => Math.max(1, props.summary.find((item) => item.key === "all")?.count ?? 1);
  return (
    <ToolbarCard
      testID="inventory-triage-settings"
      style={{ flexDirection: "column", alignItems: "stretch" }}
    >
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
        <ToolbarGroup testID="inventory-triage-controls" style={{ gap: SPACE_4 }}>
          <SwitchRow
            compact
            testID="inventory-triage-protect-four-star"
            label="四星保护"
            checked={props.settings.protectFourStar}
            onChange={(checked) => props.onSave({ protectFourStar: checked })}
          />
          <SwitchRow
            compact
            testID="inventory-triage-protect-equipped"
            label="已装备保护"
            checked={props.settings.protectEquipped}
            onChange={(checked) => props.onSave({ protectEquipped: checked })}
          />
          <SwitchRow
            compact
            testID="inventory-triage-protect-high-level"
            label="高等级保护"
            checked={props.settings.protectHighLevel}
            onChange={(checked) => props.onSave({ protectHighLevel: checked })}
          />
          <If when={props.settings.protectHighLevel}>
            <InlineField
              label="高等级保护阈值"
              testID="inventory-triage-level-field"
              labelTestID="inventory-triage-level-label"
            >
              <SelectControl
                label="高等级保护阈值"
                size="sm"
                testID="inventory-triage-level"
                value={String(props.settings.highLevelMin)}
                options={thresholdOptions()}
                onChange={(value) => props.onSave({ highLevelMin: Number(value) })}
                style={{ width: 112 }}
              />
            </InlineField>
          </If>
        </ToolbarGroup>
        <ToolbarGroup align="end" testID="inventory-triage-actions">
          <Button
            testID="inventory-triage-reset"
            label="恢复默认"
            variant="ghost"
            size="xs"
            tooltip="重置整理保护规则"
            controlRef={(node) => props.resetRef(node)}
            onPress={props.onReset}
          />
        </ToolbarGroup>
      </View>
      <Hairline />
      <View
        testID="inventory-triage-ratios"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
          gap: SPACE_2,
        }}
      >
        <Each of={props.summary.filter((item) => item.key !== "all")} key={(item) => item.key}>
          {(item) => (
            <ProgressBar
              thin
              testID={`inventory-triage-ratio-${item().key}`}
              title={item().label}
              value={item().count / total()}
              valueLabel={`${item().count} · ${Math.round((item().count / total()) * 100)}%`}
              tone={item().key === "keep" ? "accent" : item().key === "protected" ? "muted" : "accent"}
            />
          )}
        </Each>
      </View>
      <ToolbarGroup testID="inventory-triage-filters">
        <Each of={props.summary} key={(item) => item.key}>
          {(item) => (
            <FilterChip
              testID={`inventory-triage-filter-${item().key}`}
              label={`${item().label} (${item().count})`}
              selected={props.filter === item().key}
              onPress={() => props.onFilter(item().key)}
            />
          )}
        </Each>
      </ToolbarGroup>
    </ToolbarCard>
  );
}

function InventoryTriageView(props: {
  data: InventoryArtifactAnalysisResponse | null;
  columns: number;
  filter: string;
  selectedIndex: number;
  uid: string | null;
  resetRef: (node: ViewRef | null) => void;
  onFilter: (filter: string) => void;
  onPage: (page: number) => void;
  onSelect: (row: InventoryTriageRow) => void;
  onSaveSettings: (patch: Partial<InventoryTriageSettings>) => void;
  onResetSettings: () => void;
  onOpenImport: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const response = () => props.data;
  const triage = () => response()?.triage ?? null;
  const rows = () => triage()?.rows ?? [];
  const summary = () => response()?.summary ?? [];
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-triage-loading"
          label="正在计算整理建议…"
        />
      </If>
      <If when={response()?.error != null}>
        <AlertBanner
          tone="danger"
          message={response()?.error ?? "无法读取整理分析"}
        />
      </If>
      <If when={response()?.settings}>
        {(settings) => (
          <TriageControlBar
            settings={settings()}
            summary={summary()}
            filter={props.filter}
            uid={props.uid}
            onFilter={props.onFilter}
            onSave={props.onSaveSettings}
            onReset={props.onResetSettings}
            resetRef={props.resetRef}
          />
        )}
      </If>
      <If when={triage() != null && (triage()?.total ?? 0) > 0}>
        <View
          testID="inventory-triage-summary"
          style={{ width: "100%", minWidth: 0 }}
        >
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`整理清单 · 共 ${triage()?.total ?? 0} 件 · 第 ${(triage()?.page ?? 0) + 1}/${triage()?.pageCount ?? 1} 页`}
          </Text>
        </View>
        <View
          testID="inventory-triage-list"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
            gap: SPACE_3,
          }}
        >
          <Each of={rows()} key={(row) => row.cardTestId}>
            {(row) => (
              <TriageCard
                row={row()}
                selected={row().index === props.selectedIndex}
                onSelect={props.onSelect}
                onOpenDetail={props.onOpenDetail}
              />
            )}
          </Each>
        </View>
        <Pagination
          testID="inventory-triage-pager"
          page={triage()?.page ?? 0}
          pageCount={triage()?.pageCount ?? 1}
          prevTestID="inventory-triage-prev"
          nextTestID="inventory-triage-next"
          prevLabel="上一页整理"
          nextLabel="下一页整理"
          showStatus={false}
          hideDisabled
          onChange={props.onPage}
        />
      </If>
      <If
        when={
          triage() != null &&
          (triage()?.total ?? 0) === 0 &&
          response()?.error == null
        }
      >
        <EmptyState
          testID="inventory-triage-empty"
          title={
            props.filter === "all"
              ? "当前快照没有圣遗物"
              : "没有符合条件的圣遗物"
          }
          action={
            props.filter !== "all" ? (
              <Button
                testID="inventory-triage-empty-all"
                label="查看全部建议"
                variant="primary"
                onPress={() => props.onFilter("all")}
              />
            ) : (
              <Button
                testID="inventory-triage-empty-import"
                label="导入背包快照"
                variant="primary"
                onPress={props.onOpenImport}
              />
            )
          }
        />
      </If>
    </View>
  );
}

function EnhanceCard(props: {
  row: InventoryEnhanceRow;
  selected: boolean;
  onSelect: (row: InventoryEnhanceRow) => void;
  onRemove: (artifactId: string) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const selected = () => props.selected;
  const substatText = () =>
    (row().artifact?.substats ?? []).map((item) => item.text).join(" · ");
  const unactivatedText = () =>
    (row().artifact?.unactivated ?? []).map((item) => item.text).join(" · ");
  const probabilityLabel = () => (row().starter ? "起手达标" : "提升概率");
  const probabilityValue = () => {
    const value = row().starter ? row().starterProbability : row().improvementProbability;
    return value == null ? 0 : Math.min(1, Math.max(0, value));
  };
  const probabilityValueText = () => {
    const value = row().starter ? row().starterProbability : row().improvementProbability;
    return value == null ? "—" : `${(value * 100).toFixed(1)}%`;
  };
  const gainValue = () => {
    const value = row().expectedPositiveGain;
    return value == null ? null : `+${value.toFixed(2)}`;
  };
  const ink = () => (selected() ? p().navActiveInk : p().ink);
  const bodyInk = () => (selected() ? p().navActiveInk : p().bodyInk);
  const mutedInk = () => (selected() ? p().navActiveInk : p().mutedInk);
  return (
    <Card
      testID={row().cardTestId}
      accessibilityLabel={row().name}
      selected={selected()}
      onPress={() => props.onSelect(row())}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind="artifact"
          rarity={row().rarity}
          size={40}
          accessibilityLabel={`${row().name} · ${row().slotLabel}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: ink(), minWidth: 0 }}>
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: bodyInk(),
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <View
        testID={row().targetsTestId}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <If when={row().targetCharacterName != null}>
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <OwnerBadge
              name={row().targetCharacterName ?? ""}
              icon={row().targetIcon ?? null}
              size={20}
            />
            <If when={row().targetLabel != null}>
              <PillBadge label={row().targetLabel ?? ""} tone="accent" />
            </If>
          </View>
        </If>
        <Each of={row().otherTargetLabels} key={(label) => label}>
          {(label) => <PillBadge label={label()} />}
        </Each>
        <RarityBadge rarity={row().rarity} />
        <If when={row().equipped}>
          <OwnerBadge
            name={row().ownerName ?? ""}
            icon={row().ownerIcon ?? null}
            size={20}
            testID={`${row().cardTestId}-owner`}
          />
        </If>
      </View>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text
          style={{
            fontSize: BODY,
            color: bodyInk(),
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {row().mainStatText}
        </Text>
        <If when={substatText() !== ""}>
          <Text
            style={{
              fontSize: BODY,
              color: bodyInk(),
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {substatText()}
          </Text>
        </If>
        <If when={unactivatedText() !== ""}>
          <Text
            style={{
              fontSize: BODY,
              color: mutedInk(),
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {unactivatedText()}
          </Text>
        </If>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_2,
          gap: SPACE_2,
          borderRadius: RADIUS_INNER,
          backgroundColor: selected() ? p().navActiveBg : p().subtleCellBg,
        }}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Text style={{ fontSize: META, color: mutedInk() }}>下一检查点</Text>
          <Text
            testID={row().checkpointTestId}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: ink(),
              fontVariant: ["tabular-nums"],
            }}
          >
            {`+${row().nextCheckpoint}`}
          </Text>
          <Text
            style={{
              fontSize: META,
              color: mutedInk(),
              fontVariant: ["tabular-nums"],
            }}
          >
            {`/ +${row().maxLevel}`}
          </Text>
        </View>
        <ProgressBar
          thin
          title={probabilityLabel()}
          value={probabilityValue()}
          valueLabel={probabilityValueText()}
          testID={`${row().cardTestId}-probability`}
          motionMs={0}
          tone="accent"
        />
        <ProgressBar
          thin
          segments={5}
          label="强化检查点"
          value={row().nextCheckpoint / Math.max(1, row().maxLevel)}
          testID={`${row().cardTestId}-checkpoint-progress`}
          motionMs={0}
          tone="muted"
        />
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_3,
          }}
        >
          <View style={{ minWidth: 96, gap: MICRO }}>
            <Text style={{ fontSize: META, color: mutedInk() }}>{probabilityLabel()}</Text>
            <Text
              testID={row().probabilityTestId}
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: ink(),
                fontVariant: ["tabular-nums"],
              }}
            >
              {probabilityValueText()}
            </Text>
          </View>
          <If when={gainValue() !== null}>
            <View style={{ minWidth: 96, gap: MICRO }}>
              <Text style={{ fontSize: META, color: mutedInk() }}>整套期望增分</Text>
              <Text
                testID={row().gainTestId}
                style={{
                  fontSize: CONTROL,
                  fontWeight: "600",
                  color: ink(),
                  fontVariant: ["tabular-nums"],
                }}
              >
                {gainValue() ?? ""}
              </Text>
            </View>
          </If>
        </View>
      </View>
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
        <If
          when={row().link}
          else={
            <Text style={{ fontSize: META, color: mutedInk() }}>
              {row().missingText ?? "暂无对应资料"}
            </Text>
          }
        >
          {(link) => (
            <QuietLink
              testID={link().testId}
              label="查看资料"
              onPress={() => props.onOpenDetail(link())}
            />
          )}
        </If>
        <Button
          testID={row().removeTestId}
          label="移出本轮"
          variant="secondary"
          onPress={() => props.onRemove(row().artifactId)}
        />
      </View>
    </Card>
  );
}

function InventoryEnhanceView(props: {
  data: InventoryEnhanceResponse | null;
  columns: number;
  selectedIndex: number;
  targetId: string;
  sort: "expectedGain" | "probability";
  onTarget: (targetId: string) => void;
  onSort: (sort: string) => void;
  onPage: (page: number) => void;
  onSelect: (row: InventoryEnhanceRow) => void;
  onRemove: (artifactId: string) => void;
  onRestore: () => void;
  onOpenImport: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const response = () => props.data;
  const rows = () => response()?.rows ?? [];
  const targets = () => response()?.targets ?? [];
  const targetOptions = () => [
    { value: "all", label: "全部角色" },
    ...targets().map((target) => ({
      value: target.targetId,
      label: `${target.label} (${target.count})`,
      testID: `inventory-enhance-target-option-${target.targetId}`,
    })),
  ];
  const emptyTitle = () => {
    if (props.targetId !== "all") return "当前角色没有可强化的圣遗物";
    if ((response()?.excludedCount ?? 0) > 0) return "本轮推荐已全部移出";
    return "当前快照没有可强化的圣遗物";
  };
  const currentTarget = () => targets().find((target) => target.targetId === props.targetId) ?? null;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-enhance-loading"
          label="正在计算强化推荐…"
        />
      </If>
      <If when={response()?.error != null}>
        <AlertBanner
          tone="danger"
          message={response()?.error ?? "无法读取强化推荐"}
        />
      </If>
      <If when={props.data != null && response()?.error == null}>
        <ToolbarCard testID="inventory-enhance-toolbar">
          <ToolbarGroup testID="inventory-enhance-toolbar-left">
            <InlineField
              label="目标角色"
              testID="inventory-enhance-target-field"
              labelTestID="inventory-enhance-target-label"
            >
              <SelectControl
                label="目标角色"
                size="sm"
                testID="inventory-enhance-target"
                menuTestID="inventory-enhance-target-menu"
                value={props.targetId}
                options={targetOptions()}
                onChange={props.onTarget}
                style={{ width: 220 }}
                menuWidth={280}
              />
            </InlineField>
            <If when={currentTarget()}>
              <OwnerBadge
                name={currentTarget()?.characterName ?? currentTarget()?.label ?? ""}
                icon={currentTarget()?.icon ?? null}
                size={24}
                testID="inventory-enhance-target-avatar"
              />
            </If>
            <InlineField
              label="排序方式"
              testID="inventory-enhance-sort-field"
              labelTestID="inventory-enhance-sort-label"
            >
              <SegmentedControl
                label="排序方式"
                testID="inventory-enhance-sort"
                value={props.sort}
                options={[
                  { value: "expectedGain", label: "期望增分" },
                  { value: "probability", label: "提升概率" },
                ]}
                onChange={props.onSort}
              />
            </InlineField>
          </ToolbarGroup>
          <ToolbarGroup align="end" testID="inventory-enhance-toolbar-right">
            <Text
              testID="inventory-enhance-excluded-count"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`已移出 ${response()?.excludedCount ?? 0} 件`}
            </Text>
            <Button
              testID="inventory-enhance-restore-all"
              label="恢复全部移出"
              variant="ghost"
              size="xs"
              disabled={(response()?.excludedCount ?? 0) === 0}
              onPress={props.onRestore}
            />
          </ToolbarGroup>
        </ToolbarCard>
        <If when={(response()?.total ?? 0) > 0}>
          <View
            testID="inventory-enhance-summary"
            style={{ width: "100%", minWidth: 0 }}
          >
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`强化推荐 · 共 ${response()?.total ?? 0} 件 · 第 ${(response()?.page ?? 0) + 1}/${response()?.pageCount ?? 1} 页`}
            </Text>
          </View>
          <View
            testID="inventory-enhance-list"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
              gap: SPACE_3,
            }}
          >
            <Each of={rows()} key={(row) => row.cardTestId}>
              {(row) => (
                <EnhanceCard
                  row={row()}
                  selected={row().index === props.selectedIndex}
                  onSelect={props.onSelect}
                  onRemove={props.onRemove}
                  onOpenDetail={props.onOpenDetail}
                />
              )}
            </Each>
          </View>
          <Pagination
            testID="inventory-enhance-pager"
            page={response()?.page ?? 0}
            pageCount={response()?.pageCount ?? 1}
            prevTestID="inventory-enhance-prev"
            nextTestID="inventory-enhance-next"
            prevLabel="上一页推荐"
            nextLabel="下一页推荐"
            showStatus={false}
            hideDisabled
            onChange={props.onPage}
          />
        </If>
        <If when={(response()?.total ?? 0) === 0}>
          <EmptyState
            testID="inventory-enhance-empty"
            title={emptyTitle()}
            action={
              props.targetId !== "all" ? (
                <Button
                  testID="inventory-enhance-empty-all"
                  label="查看全部角色"
                  variant="primary"
                  onPress={() => props.onTarget("all")}
                />
              ) : (response()?.excludedCount ?? 0) > 0 ? (
                <Button
                  testID="inventory-enhance-empty-restore"
                  label="恢复全部移出"
                  variant="primary"
                  onPress={props.onRestore}
                />
              ) : (
                <Button
                  testID="inventory-enhance-empty-import"
                  label="导入背包快照"
                  variant="primary"
                  onPress={props.onOpenImport}
                />
              )
            }
          />
        </If>
      </If>
    </View>
  );
}

function FilterTargetAvatars(props: {
  targets: readonly {
    targetId: string;
    label: string;
    icon?: InventoryIconRequest | null;
    characterName?: string | null;
  }[];
  testID: string;
}) {
  const targets = () => props.targets;
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <Each of={targets()} key={(target) => target.targetId}>
        {(target) => (
          <View
            testID={`${props.testID}-${target().targetId}`}
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <OwnerBadge
              name={target().characterName ?? target().label}
              icon={target().icon ?? null}
              size={20}
            />
          </View>
        )}
      </Each>
    </View>
  );
}

function InventoryFilterRules(props: {
  data: InventoryArtifactAnalysisResponse | null;
  columns: number;
}) {
  const plan = () => props.data?.filters ?? null;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-filter-loading"
          label="正在生成刷本规则…"
        />
      </If>
      <If when={props.data?.error != null}>
        <AlertBanner
          tone="danger"
          message={props.data?.error ?? "无法读取整理分析"}
        />
      </If>
      <If when={plan()}>
        {(current) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
            <Text
              testID="inventory-filter-summary"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`已合并 ${current().targetCount} 个配装目标 · ${current().sets.length} 组套装规则`}
            </Text>
            <View
              testID="inventory-filter-list"
              style={{
                width: "100%",
                minWidth: 0,
                display: "grid",
                gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
                gap: SPACE_3,
                alignItems: "stretch",
              }}
            >
              <Each of={current().sets} key={(set) => set.cardTestId}>
                {(set) => (
                  <Card
                    testID={set().cardTestId}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      alignItems: "stretch",
                      padding: SPACE_4,
                      gap: SPACE_3,
                    }}
                  >
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_3,
                      }}
                    >
                      <ItemIcon
                        icon={set().setIcon ?? null}
                        testId={`${set().cardTestId}-set-icon`}
                        kind="artifact"
                        rarity={set().setRarity ?? 5}
                        size={40}
                        accessibilityLabel={set().setLabel}
                      />
                      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                        <CardHeading>{set().setLabel}</CardHeading>
                        <If when={(set().targets ?? []).length > 0}>
                          <FilterTargetAvatars
                            testID={`${set().cardTestId}-targets`}
                            targets={set().targets ?? []}
                          />
                        </If>
                      </View>
                    </View>
                    <Text
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {set().targetsText}
                    </Text>
                    <Hairline />
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                      <Each of={set().slots} key={(slot) => slot.cardTestId}>
                        {(slot, slotIndex) => (
                          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                            <If when={slotIndex() > 0}>
                              <Hairline />
                            </If>
                            <View
                              testID={slot().cardTestId}
                              style={{
                                width: "100%",
                                minWidth: 0,
                                flexDirection: "row",
                                alignItems: "flex-start",
                                gap: SPACE_2,
                              }}
                            >
                              <ItemIcon
                                icon={slot().slotIcon ?? null}
                                testId={`${slot().cardTestId}-icon`}
                                kind="artifact"
                                rarity={set().setRarity ?? 5}
                                size={32}
                                accessibilityLabel={`${set().setLabel} ${slot().slotLabel}`}
                              />
                              <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                                <Text
                                  style={{
                                    fontSize: BODY,
                                    fontWeight: "500",
                                    color: p().ink,
                                  }}
                                >
                                  {slot().slotLabel}
                                </Text>
                                <Text style={{ fontSize: BODY, color: p().ink, minWidth: 0 }}>
                                  {slot().mainText}
                                </Text>
                                <Text
                                  style={{
                                    fontSize: BODY,
                                    color: p().bodyInk,
                                    minWidth: 0,
                                  }}
                                >
                                  {slot().substatText}
                                </Text>
                                <Text
                                  style={{
                                    fontSize: META,
                                    color: p().mutedInk,
                                    minWidth: 0,
                                  }}
                                >
                                  {slot().targetsText}
                                </Text>
                                <If when={slot().targets.length > 0}>
                                  <FilterTargetAvatars
                                    testID={`${slot().cardTestId}-targets`}
                                    targets={slot().targets}
                                  />
                                </If>
                              </View>
                            </View>
                          </View>
                        )}
                      </Each>
                    </View>
                  </Card>
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}

function SnapshotSummaryCell(props: {
  label: string;
  snapshot: InventorySnapshotSummary | null | undefined;
  testID: string;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().subtleCellBg,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>
        {props.label}
      </Text>
      <Text
        style={{
          fontSize: CONTROL,
          fontWeight: "600",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.snapshot?.capturedDisplay ?? ""}
      </Text>
      <Text
        style={{
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${props.snapshot?.sourceLabel ?? ""} · ${props.snapshot?.coverageLabel ?? ""}`}
      </Text>
    </View>
  );
}

function DiffMaterialRow(props: { row: InventoryRow; base: number; target: number; delta: number; testID?: string }) {
  const row = () => props.row;
  return (
    <View
      testID={props.testID ?? "inventory-compare-material-row"}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingVertical: SPACE_1,
      }}
    >
      <ItemIcon
        icon={row().icon}
        testId={`${row().cardTestId}-compare`}
        kind="material"
        rarity={row().rarity}
        size={28}
        accessibilityLabel={row().name}
      />
      <Text style={{ flex: 1, minWidth: 0, fontSize: BODY, fontWeight: "500", color: p().ink }}>
        {row().name}
      </Text>
      <Text
        style={{
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${formatNumber(props.base)} → ${formatNumber(props.target)}`}
      </Text>
      <PillBadge
        testID={props.testID ? `${props.testID}-delta` : undefined}
        label={formatDelta(props.delta)}
        tone={deltaTone(props.delta)}
      />
    </View>
  );
}

function DiffArtifactRow(props: {
  row: InventoryDiffArtifact;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const transitionText = () => {
    if (row().transitionKind === "upgrade") {
      return `+${row().oldLevel ?? 0} → +${row().newLevel} · 词条 ${row().oldSubstats ?? 0} → ${row().newSubstats}`;
    }
    return `新增 · +${row().newLevel}`;
  };
  return (
    <View
      testID={row().testId}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        borderRadius: RADIUS_INNER,
        backgroundColor: p().subtleCellBg,
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={`${row().testId}-icon`}
          kind="artifact"
          rarity={row().rarity}
          size={32}
          accessibilityLabel={row().name}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Text style={{ fontSize: BODY, fontWeight: "600", color: p().ink }}>
              {row().name}
            </Text>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {row().slotLabel ?? row().typeLabel}
            </Text>
            <RarityBadge rarity={row().rarity} />
            <PillBadge
              label={row().transitionKind === "upgrade" ? "强化" : "新增"}
              tone={row().transitionKind === "upgrade" ? "positive" : "neutral"}
            />
          </View>
          <Text
            style={{
              fontSize: BODY,
              color: p().bodyInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {transitionText()}
          </Text>
          <If when={row().ownerName}>
            <OwnerBadge
              name={row().ownerName ?? ""}
              icon={row().ownerIcon ?? null}
              size={20}
              testID={`${row().testId}-owner`}
            />
          </If>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {row().detail}
          </Text>
        </View>
      </View>
    </View>
  );
}

function CompareView(props: {
  diff: InventoryDiffResponse | null;
  baseId: number | null;
  targetId: number | null;
  onBaseId: (id: number) => void;
  onTargetId: (id: number) => void;
  onOpenImport: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const diff = () => props.diff;
  const historyItems = () => diff()?.history ?? [];
  const snapshotOptions = () =>
    historyItems().map((item) => ({
      value: String(item.id),
      label: `${item.capturedDisplay} · ${item.sourceLabel} · ${item.coverageLabel}`,
      testID: `inventory-compare-option-${item.id}`,
    }));
  const baseValue = () => String(props.baseId ?? diff()?.baseId ?? "");
  const targetValue = () => String(props.targetId ?? diff()?.targetId ?? "");
  const pickId = (value: string) => Number(value);
  const upgraded = () => diff()?.upgradedArtifacts ?? [];
  const newArtifacts = () => diff()?.newArtifacts ?? [];
  const newWeapons = () => diff()?.newWeapons ?? [];
  const materials = () => diff()?.materials ?? [];
  const comparable = () => diff()?.comparable;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={diff()?.available === false}>
        <AlertBanner tone="danger" message={diff()?.error ?? "无法读取快照对比"} />
      </If>
      <If when={diff() != null && diff()?.available !== false && diff()?.enough === false}>
        <EmptyState
          testID="inventory-compare-empty"
          title="背包快照不足 2 份"
          action={
            <Button
              testID="inventory-compare-empty-import"
              label="导入背包快照"
              variant="primary"
              onPress={props.onOpenImport}
            />
          }
        />
      </If>
      <If when={diff()?.available !== false && diff()?.enough === true}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <ToolbarCard testID="inventory-compare-toolbar">
            <ToolbarGroup testID="inventory-compare-toolbar-left">
              <InlineField
                label="基准快照"
                testID="inventory-compare-base-field"
                labelTestID="inventory-compare-base-label"
              >
                <SelectControl
                  label="基准快照"
                  size="sm"
                  testID="inventory-compare-base"
                  menuTestID="inventory-compare-base-menu"
                  value={baseValue()}
                  options={snapshotOptions()}
                  onChange={(value) => {
                    const id = pickId(value);
                    if (Number.isFinite(id)) props.onBaseId(id);
                  }}
                  style={{ width: INVENTORY_SNAPSHOT_SELECT_WIDTH }}
                  menuWidth={360}
                />
              </InlineField>
              <InlineField
                label="对比快照"
                testID="inventory-compare-target-field"
                labelTestID="inventory-compare-target-label"
              >
                <SelectControl
                  label="对比快照"
                  size="sm"
                  testID="inventory-compare-target"
                  menuTestID="inventory-compare-target-menu"
                  value={targetValue()}
                  options={snapshotOptions()}
                  onChange={(value) => {
                    const id = pickId(value);
                    if (Number.isFinite(id)) props.onTargetId(id);
                  }}
                  style={{ width: INVENTORY_SNAPSHOT_SELECT_WIDTH }}
                  menuWidth={360}
                />
              </InlineField>
            </ToolbarGroup>
          </ToolbarCard>
          <If when={diff()?.error != null}>
            <AlertBanner tone="danger" message={diff()?.error ?? "无法对比所选快照"} />
          </If>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              gap: SPACE_3,
            }}
          >
            <SnapshotSummaryCell
              label="基准快照"
              snapshot={diff()?.base}
              testID="inventory-compare-base-summary"
            />
            <SnapshotSummaryCell
              label="对比快照"
              snapshot={diff()?.target}
              testID="inventory-compare-target-summary"
            />
          </View>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              gap: SPACE_3,
              alignItems: "stretch",
            }}
          >
            <Card
              testID="inventory-compare-materials"
              style={{
                width: "100%",
                minWidth: 0,
                padding: SPACE_4,
                gap: SPACE_2,
                alignItems: "stretch",
              }}
            >
              <CardHeading>摩拉与材料</CardHeading>
              <Hairline />
              <If
                when={comparable()?.materials !== false}
                else={
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    所选快照未同时包含材料记录
                  </Text>
                }
              >
                <If when={diff()?.mora}>
                  {(mora) => (
                    <DiffMaterialRow
                      testID="inventory-compare-mora"
                      row={mora()}
                      base={mora().base}
                      target={mora().target}
                      delta={mora().delta}
                    />
                  )}
                </If>
                <If
                  when={materials().length > 0}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      其他材料数量无变化
                    </Text>
                  }
                >
                  <Each of={materials()} key={(item) => item.key}>
                    {(item) => (
                      <DiffMaterialRow
                        testID={item().testId}
                        row={item()}
                        base={item().base}
                        target={item().target}
                        delta={item().delta}
                      />
                    )}
                  </Each>
                </If>
              </If>
            </Card>
            <Card
              testID="inventory-compare-weapons"
              style={{
                width: "100%",
                minWidth: 0,
                padding: SPACE_4,
                gap: SPACE_2,
                alignItems: "stretch",
              }}
            >
              <CardHeading>新增武器</CardHeading>
              <Hairline />
              <If
                when={comparable()?.weapons !== false}
                else={
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    所选快照未同时包含武器记录
                  </Text>
                }
              >
                <If
                  when={newWeapons().length > 0}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      没有新增武器
                    </Text>
                  }
                >
                  <Each of={newWeapons()} key={(item) => item.testId}>
                    {(item) => (
                      <View
                        testID={item().testId}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_2,
                          paddingVertical: SPACE_1,
                        }}
                      >
                        <ItemIcon
                          icon={item().icon}
                          testId={`${item().testId}-icon`}
                          kind="weapon"
                          rarity={item().rarity}
                          size={32}
                          accessibilityLabel={item().name}
                        />
                        <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
                          <Text
                            style={{
                              fontSize: BODY,
                              fontWeight: "600",
                              color: p().ink,
                              minWidth: 0,
                            }}
                          >
                            {item().name}
                          </Text>
                          <Text
                            style={{
                              fontSize: META,
                              color: p().mutedInk,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {item().subtitle}
                          </Text>
                          <If when={item().ownerName}>
                            <OwnerBadge
                              name={item().ownerName ?? ""}
                              icon={item().ownerIcon ?? null}
                              size={20}
                            />
                          </If>
                        </View>
                        <RarityBadge rarity={item().rarity} />
                      </View>
                    )}
                  </Each>
                </If>
              </If>
            </Card>
          </View>
          <Card
            testID="inventory-compare-artifacts"
            style={{
              width: "100%",
              minWidth: 0,
              padding: SPACE_4,
              gap: SPACE_3,
              alignItems: "stretch",
            }}
          >
            <CardHeading>圣遗物变化</CardHeading>
            <Hairline />
            <If
              when={comparable()?.artifacts !== false}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  所选快照未同时包含圣遗物记录
                </Text>
              }
            >
              <If when={upgraded().length > 0}>
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>
                    强化跃迁
                  </Text>
                  <View
                    testID="inventory-compare-upgraded"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                      gap: SPACE_2,
                    }}
                  >
                    <Each of={upgraded()} key={(item) => item.testId}>
                      {(item) => (
                        <DiffArtifactRow row={item()} onOpenDetail={props.onOpenDetail} />
                      )}
                    </Each>
                  </View>
                </View>
              </If>
              <If when={newArtifacts().length > 0}>
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>
                    新增圣遗物
                  </Text>
                  <View
                    testID="inventory-compare-new-artifacts"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                      gap: SPACE_2,
                    }}
                  >
                    <Each of={newArtifacts()} key={(item) => item.testId}>
                      {(item) => (
                        <DiffArtifactRow row={item()} onOpenDetail={props.onOpenDetail} />
                      )}
                    </Each>
                  </View>
                </View>
              </If>
              <If when={upgraded().length === 0 && newArtifacts().length === 0}>
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  圣遗物无变化
                </Text>
              </If>
            </If>
          </Card>
        </View>
      </If>
    </View>
  );
}

function ImportDialog(props: {
  open: boolean;
  path: string;
  pending: PendingImportState | null;
  message: InventoryNotice | null;
  onPathChange: (value: string) => void;
  onPick: () => void;
  onRead: () => void;
  onTimestampChange: (value: string) => void;
  onToggleOmitted: () => void;
  onPreview: (uid: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  onOpenAccount: () => void;
}) {
  const metadata = () => props.pending?.metadata;
  const captured = () => metadata()?.captured;
  const preview = () => props.pending?.preview ?? null;
  const targets = () => {
    const meta = metadata();
    if (!meta) return [];
    return meta.uids.filter(
      (uid) => meta.declaredUid == null || uid === meta.declaredUid,
    );
  };
  return (
    <ModalDialog
      open={props.open}
      title="导入背包快照"
      testID="inventory-import-panel"
      cardTestID="inventory-import-card"
      cancelLabel="取消"
      cancelTestID="inventory-import-cancel"
      maxWidth={640}
      onCancel={props.onCancel}
    >
      <FormRow
        label="快照文件路径"
        testID="inventory-file-field"
        labelTestID="inventory-file-label"
      >
        <TextInput
          testID="inventory-file"
          accessibilityLabel="快照文件路径"
          placeholder="背包快照文件路径"
          value={props.path}
          onChange={({ value }) => props.onPathChange(value)}
          style={{ maxWidth: 520 }}
        />
      </FormRow>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Button
          testID="inventory-file-pick"
          label="选择文件…"
          variant="secondary"
          onPress={props.onPick}
        />
        <Button
          testID="inventory-import-read"
          label="读取文件"
          variant="secondary"
          onPress={props.onRead}
        />
      </View>
      <If when={metadata() && !captured()}>
        <FormRow
          label="原始采集时间"
          testID="inventory-captured-field"
          labelTestID="inventory-captured-label"
        >
          <TextInput
            testID="inventory-captured-at"
            accessibilityLabel="原始采集时间（含时区）"
            placeholder="2026-10-09T08:00:00+08:00"
            value={props.pending?.timestamp ?? ""}
            onChange={({ value }) => props.onTimestampChange(value)}
            style={{ maxWidth: 360 }}
          />
        </FormRow>
      </If>
      <If when={metadata()}>
        {(meta) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Text testID="inventory-import-source" style={{ fontSize: BODY, color: p().mutedInk }}>
              {meta().sourceText}
            </Text>
            <Text
              testID="inventory-import-uid"
              style={{
                fontSize: BODY,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {meta().targetLabel}
            </Text>
            <Text
              testID="inventory-import-coverage"
              style={{ fontSize: BODY, color: p().mutedInk }}
            >
              {meta().coverageText}
            </Text>
            <If when={meta().partialCoverage && !(props.pending?.omittedConfirmed ?? false)}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>{meta().partialText}</Text>
            </If>
            <If when={meta().omittedText != null}>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <Text style={{ fontSize: BODY, color: p().ink }}>{meta().omittedText}</Text>
                <Button
                  testID="inventory-import-omitted-toggle"
                  label={
                    props.pending?.omittedConfirmed
                      ? "撤回空库存确认"
                      : "确认缺失类别的库存为空"
                  }
                  variant="secondary"
                  onPress={props.onToggleOmitted}
                />
              </View>
            </If>
            <If when={meta().captured}>
              {(time) => (
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                  <Text
                    testID="inventory-import-captured-at"
                    style={{
                      fontSize: BODY,
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {time().text}
                  </Text>
                  <Text
                    testID="inventory-import-timezone"
                    style={{ fontSize: META, color: p().mutedInk }}
                  >
                    {`时区：${meta().timezone}`}
                  </Text>
                </View>
              )}
            </If>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <Each of={targets()} key={(uid) => uid}>
                {(uid) => (
                  <Button
                    testID={`inventory-import-preview-${uid()}`}
                    label={`预览背包导入至 UID ${uid()}`}
                    variant="secondary"
                    onPress={() => props.onPreview(uid())}
                  />
                )}
              </Each>
            </View>
            <If when={meta().missingTarget}>
              <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                <Button
                  testID="inventory-import-open-profile"
                  label="前往账号管理创建游戏 UID"
                  variant="secondary"
                  onPress={props.onOpenAccount}
                />
              </View>
            </If>
            <If when={preview()}>
              {(plan) => (
                <View
                  testID="inventory-import-preview"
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
                  <Text
                    testID="inventory-import-preview-summary"
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "600",
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {plan().summary ?? ""}
                  </Text>
                  <Text
                    testID="inventory-import-preview-time"
                    style={{
                      fontSize: BODY,
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {plan().timeText ?? ""}
                  </Text>
                  <If when={plan().currentSummary}>
                    <Text
                      style={{
                        fontSize: BODY,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {plan().currentSummary ?? ""}
                    </Text>
                  </If>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    {plan().effectText ?? ""}
                  </Text>
                  <If when={plan().canConfirm}>
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                      <Text style={{ fontSize: BODY, color: p().ink }}>
                        {plan().confirmHint ?? ""}
                      </Text>
                      <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                        <Button
                          testID="inventory-import-confirm"
                          label={plan().confirmLabel ?? "备份并确认导入"}
                          variant="primary"
                          onPress={props.onCommit}
                        />
                      </View>
                    </View>
                  </If>
                </View>
              )}
            </If>
            <NoticeBanner notice={props.message} testID="inventory-import-message" />
          </View>
        )}
      </If>
      <If when={!metadata()}>
        <NoticeBanner notice={props.message} testID="inventory-import-message" />
      </If>
    </ModalDialog>
  );
}

function SyncDialog(props: {
  open: boolean;
  uid: string | null;
  sync: InventoryBrowseResponse["sync"];
  syncing: boolean;
  message: InventoryNotice | null;
  onSync: () => void;
  onCancelSync: () => void;
  onClose: () => void;
}) {
  const available = () => props.sync?.available ?? false;
  return (
    <ModalDialog
      open={props.open}
      title="米游社材料同步"
      testID="inventory-sync-panel"
      cardTestID="inventory-sync-card"
      cancelLabel="关闭"
      cancelTestID="inventory-sync-close"
      maxWidth={480}
      onCancel={props.onClose}
    >
      <If
        when={available()}
        else={
          <View testID="inventory-sync-unavailable" style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              {props.sync?.unavailableText ??
                "当前游戏 UID 与授权账号不一致，无法同步材料。"}
            </Text>
          </View>
        }
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <Text
            testID="inventory-sync-status"
            style={{ fontSize: BODY, color: p().ink }}
          >
            {props.syncing ? "正在同步养成材料…" : "尚未同步。"}
          </Text>
          <NoticeBanner notice={props.message} testID="inventory-sync-message" />
          <PropertyRow
            variant="compact"
            label="同步目标"
            value={`UID ${props.sync?.accountUid ?? props.uid ?? ""}`}
          />
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID="inventory-sync-materials"
              label="开始材料同步"
              variant="secondary"
              disabled={props.syncing}
              onPress={props.onSync}
            />
            <If when={props.syncing}>
              <Button
                testID="inventory-sync-cancel"
                label="取消同步"
                variant="secondary"
                onPress={props.onCancelSync}
              />
            </If>
          </View>
        </View>
      </If>
    </ModalDialog>
  );
}

function InventoryBrowser(props: {
  data: InventoryBrowseResponse | null;
  diff: InventoryDiffResponse | null;
  columns: number;
  filterColumns: number;
  tab: InventoryTabKey;
  category: InventoryCategoryKey;
  itemView: InventoryItemViewKey;
  order: string;
  page: number;
  query: string;
  historyPage: number;
  historyOpen: boolean;
  selectedIndex: number;
  selectedItemIndex: number;
  rarityFilter: string;
  slotFilter: string;
  setFilter: string;
  weaponTypeFilter: string;
  lockedFilter: string;
  equippedFilter: string;
  setPopoverOpen: boolean;
  artifactView: InventoryArtifactViewKey;
  triageData: InventoryArtifactAnalysisResponse | null;
  triageFilter: string;
  triagePage: number;
  enhanceData: InventoryEnhanceResponse | null;
  enhanceTarget: string;
  enhanceSort: "expectedGain" | "probability";
  compareBaseId: number | null;
  compareTargetId: number | null;
  inspectorItem: InventoryInspectorItem | null;
  resetTriggerRef: (node: ViewRef | null) => void;
  onTab: (tab: string) => void;
  onItemView: (view: string) => void;
  onToggleHistory: () => void;
  onHistoryPage: (page: number) => void;
  onSelectHistory: (index: number) => void;
  onArtifactView: (view: string) => void;
  onTriageFilter: (filter: string) => void;
  onTriagePage: (page: number) => void;
  onSelectItem: (index: number) => void;
  onSaveTriageSettings: (patch: Partial<InventoryTriageSettings>) => void;
  onRequestResetTriage: () => void;
  onEnhanceTarget: (targetId: string) => void;
  onEnhanceSort: (sort: string) => void;
  onEnhancePage: (page: number) => void;
  onRemoveEnhance: (artifactId: string) => void;
  onRestoreEnhance: () => void;
  onOrder: (order: string) => void;
  onQuery: (query: string) => void;
  onPage: (page: number) => void;
  onRarityFilter: (value: string) => void;
  onSlotFilter: (value: string) => void;
  onSetFilter: (value: string) => void;
  onWeaponTypeFilter: (value: string) => void;
  onLockedFilter: (value: string) => void;
  onEquippedFilter: (value: string) => void;
  onSetPopoverOpen: (open: boolean) => void;
  onResetFilters: () => void;
  onCompareBase: (id: number) => void;
  onCompareTarget: (id: number) => void;
  onOpenImport: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const data = () => props.data;
  const history = () => data()?.history;
  const status = () => data()?.status;
  const rows = () => data()?.rows ?? [];
  const orders = () => data()?.orders ?? [];
  const historyItems = () => history()?.items ?? [];
  const showList = () =>
    props.category !== "artifacts" || props.artifactView === "all";
  const summaryText = () => data()?.summary ?? "";
  const setOptions = () => data()?.setOptions ?? [];
  const setTotalCount = () =>
    setOptions().reduce((sum, option) => sum + option.count, 0);
  const hasActiveFilters = () =>
    props.query.trim() !== "" ||
    props.rarityFilter !== "all" ||
    props.slotFilter !== "all" ||
    props.setFilter !== "all" ||
    props.weaponTypeFilter !== "all" ||
    props.lockedFilter !== "all" ||
    props.equippedFilter !== "all";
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
            value={props.tab}
            options={TAB_OPTIONS}
            onChange={props.onTab}
          />
        </View>
        <If when={props.tab === "artifacts"}>
          <SegmentedControl
            label="圣遗物视图"
            testID="inventory-artifact-view"
            value={props.artifactView}
            options={ARTIFACT_VIEW_OPTIONS}
            onChange={props.onArtifactView}
          />
        </If>
      </View>
      <If when={props.tab === "compare"}>
        <CompareView
          diff={props.diff}
          baseId={props.compareBaseId}
          targetId={props.compareTargetId}
          onBaseId={props.onCompareBase}
          onTargetId={props.onCompareTarget}
          onOpenImport={props.onOpenImport}
          onOpenDetail={props.onOpenDetail}
        />
      </If>
      <If when={props.tab !== "compare"}>
        <If when={showList()}>
          <FilterBar testID="inventory-toolbar">
            <ToolbarGroup testID="inventory-toolbar-left">
              <TextInput
                testID="inventory-search"
                size="sm"
                accessibilityLabel="查找背包物品"
                placeholder="按名称、词条或角色搜索"
                value={props.query}
                onChange={({ value }) => props.onQuery(value)}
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
                      selected={props.rarityFilter === item().value}
                      onPress={() => props.onRarityFilter(item().value)}
                    />
                  )}
                </Each>
              </ToolbarGroup>
              <If when={props.category === "weapons"}>
                <ToolbarGroup
                  testID="inventory-filter-weapon-type"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <Each of={WEAPON_TYPE_FILTERS} key={(item) => item.value}>
                    {(item) => (
                      <FilterChip
                        testID={`inventory-filter-weapon-type-${item().value}`}
                        label={item().label}
                        selected={props.weaponTypeFilter === item().value}
                        onPress={() => props.onWeaponTypeFilter(item().value)}
                      />
                    )}
                  </Each>
                </ToolbarGroup>
              </If>
              <If when={props.category === "artifacts"}>
                <ToolbarGroup
                  testID="inventory-filter-slot"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <Each of={SLOT_FILTERS} key={(item) => item.value}>
                    {(item) => (
                      <FilterChip
                        testID={`inventory-filter-slot-${item().value}`}
                        label={item().label}
                        selected={props.slotFilter === item().value}
                        onPress={() => props.onSlotFilter(item().value)}
                      />
                    )}
                  </Each>
                </ToolbarGroup>
                <View
                  testID="inventory-filter-set"
                  style={{ minWidth: 0, flexShrink: 0 }}
                >
                  <SetFilterPopover
                    open={props.setPopoverOpen}
                    onOpenChange={props.onSetPopoverOpen}
                    value={props.setFilter}
                    options={setOptions()}
                    totalCount={setTotalCount()}
                    onChange={props.onSetFilter}
                  />
                </View>
              </If>
              <If when={props.category !== "materials"}>
                <ToolbarGroup
                  testID="inventory-filter-locked"
                  style={{ gap: SPACE_1, flexWrap: "nowrap" }}
                >
                  <FilterChip
                    testID="inventory-filter-locked-locked"
                    label="已锁定"
                    icon={ICON_LOCK}
                    selected={props.lockedFilter === "locked"}
                    onPress={() =>
                      props.onLockedFilter(
                        props.lockedFilter === "locked" ? "all" : "locked",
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
                    selected={props.equippedFilter === "equipped"}
                    onPress={() =>
                      props.onEquippedFilter(
                        props.equippedFilter === "equipped" ? "all" : "equipped",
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
                  onPress={props.onResetFilters}
                />
              </If>
              <SelectControl
                label="排序方式"
                size="sm"
                testID="inventory-order"
                menuTestID="inventory-order-menu"
                value={props.order}
                options={orders().map((option) => ({
                  value: option.key,
                  label: orderDisplayLabel(option.key),
                  testID: option.testId,
                }))}
                onChange={props.onOrder}
                style={{ width: TOOLBAR_SORT_WIDTH }}
              />
              <SegmentedControl
                label="物品视图"
                testID="inventory-view"
                value={props.itemView}
                options={ITEM_VIEW_OPTIONS}
                onChange={props.onItemView}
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
                  onPress={props.onOpenImport}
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
            open={props.historyOpen}
            onToggle={props.onToggleHistory}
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
                    onPress={() => props.onSelectHistory(item().index)}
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
                  onChange={props.onHistoryPage}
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
            <If when={props.category === "artifacts" && props.artifactView === "triage"}>
              <InventoryTriageView
                data={props.triageData}
                columns={props.filterColumns}
                filter={props.triageFilter}
                selectedIndex={props.selectedItemIndex}
                uid={data()?.uid ?? null}
                resetRef={props.resetTriggerRef}
                onFilter={props.onTriageFilter}
                onPage={props.onTriagePage}
                onSelect={(row) => props.onSelectItem(row.index)}
                onSaveSettings={props.onSaveTriageSettings}
                onResetSettings={props.onRequestResetTriage}
                onOpenImport={props.onOpenImport}
                onOpenDetail={props.onOpenDetail}
              />
            </If>

            <If when={props.category === "artifacts" && props.artifactView === "filters"}>
              <InventoryFilterRules
                data={props.triageData}
                columns={props.filterColumns}
              />
            </If>

            <If when={props.category === "artifacts" && props.artifactView === "enhance"}>
              <InventoryEnhanceView
                data={props.enhanceData}
                columns={props.filterColumns}
                selectedIndex={props.selectedItemIndex}
                targetId={props.enhanceTarget}
                sort={props.enhanceSort}
                onTarget={props.onEnhanceTarget}
                onSort={props.onEnhanceSort}
                onPage={props.onEnhancePage}
                onSelect={(row) => props.onSelectItem(row.index)}
                onRemove={props.onRemoveEnhance}
                onRestore={props.onRestoreEnhance}
                onOpenImport={props.onOpenImport}
                onOpenDetail={props.onOpenDetail}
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
                        onPress={props.onResetFilters}
                      />
                    ) : (
                      <Button
                        testID="inventory-empty-category-import"
                        label="导入背包快照"
                        variant="primary"
                        onPress={props.onOpenImport}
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
                  when={props.itemView === "table"}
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
                            selected={row().index === props.selectedItemIndex}
                            onSelect={(selected) => props.onSelectItem(selected.index)}
                            onOpenDetail={props.onOpenDetail}
                          />
                        )}
                      </Each>
                    </View>
                  }
                >
                  <InventoryTableView
                    data={data()}
                    selectedIndex={props.selectedItemIndex}
                    onSelect={(row) => props.onSelectItem(row.index)}
                    onOrder={props.onOrder}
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
                  onChange={props.onPage}
                />
              </If>
            </If>
          </View>
          <ItemInspector
            item={props.inspectorItem}
            onOpenDetail={props.onOpenDetail}
          />
        </View>
      </If>
    </View>
  );
}

export function InventoryPage(props: InventoryPageProps) {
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
  // Snapshot history selector (0 = latest snapshot covering the category), not
  // the selected inventory item. It never drives card/row selection styling.
  const selectedIndex = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const historyPage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const tab = linkedSignal<InventoryTabKey>(() => {
    props.uid();
    return "weapons";
  });
  const category = computed<InventoryCategoryKey>(() =>
    tab() === "compare" ? "weapons" : (tab() as InventoryCategoryKey),
  );
  const itemView = linkedSignal<InventoryItemViewKey>(() => {
    props.uid();
    return "grid";
  });
  const page = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const query = linkedSignal(() => {
    props.uid();
    return "";
  });
  const order = linkedSignal(() => {
    props.uid();
    return "rarity";
  });
  const rarityFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const slotFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const setFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const weaponTypeFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const lockedFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const equippedFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const setPopoverOpen = signal(false);
  const historyOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const importOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const syncOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const revision = signal(0);
  const importPath = linkedSignal(() => {
    props.uid();
    return "";
  });
  const importMessage = linkedSignal<InventoryNotice | null>(() => {
    props.uid();
    return null;
  });
  const importPending = linkedSignal<PendingImportState | null>(() => {
    props.uid();
    return null;
  });
  const syncing = linkedSignal(() => {
    props.uid();
    return false;
  });
  const syncOutcome = linkedSignal<SyncOutcome | null>(() => {
    props.uid();
    return null;
  });
  const syncMessage = linkedSignal<InventoryNotice | null>(() => {
    props.uid();
    return null;
  });
  const artifactView = linkedSignal<InventoryArtifactViewKey>(() => {
    props.uid();
    return "all";
  });
  const triageFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const triagePage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const triageRevision = signal(0);
  const triageData = linkedSignal<InventoryArtifactAnalysisResponse | null>(() => {
    props.uid();
    return null;
  });
  const conclusionData = linkedSignal<InventoryArtifactAnalysisResponse | null>(() => {
    props.uid();
    return null;
  });
  const enhanceTarget = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const enhanceSort = linkedSignal<"expectedGain" | "probability">(() => {
    props.uid();
    return "expectedGain";
  });
  const enhancePage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const enhanceExcluded = linkedSignal<string[]>(() => {
    props.uid();
    return [];
  });
  const enhanceData = linkedSignal<InventoryEnhanceResponse | null>(() => {
    props.uid();
    return null;
  });
  const exporting = linkedSignal(() => {
    props.uid();
    return false;
  });
  const exportConfirmOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const triageResetOpen = signal(false);
  const compareBaseId = linkedSignal<number | null>(() => {
    props.uid();
    revision();
    return null;
  });
  const compareTargetId = linkedSignal<number | null>(() => {
    props.uid();
    revision();
    return null;
  });
  const selectedItemIndex = linkedSignal<number | null>(() => {
    props.uid();
    tab();
    category();
    artifactView();
    query();
    order();
    page();
    rarityFilter();
    slotFilter();
    setFilter();
    weaponTypeFilter();
    lockedFilter();
    equippedFilter();
    triageFilter();
    triagePage();
    triageRevision();
    enhanceTarget();
    enhanceSort();
    enhancePage();
    enhanceExcluded();
    selectedIndex();
    revision();
    return null;
  });
  const importToggleRef: Array<ViewRef | null> = [];
  const exportTriggerRef: Array<ViewRef | null> = [];
  const syncToggleRef: Array<ViewRef | null> = [];
  const resetTriggerRef: Array<ViewRef | null> = [];

  const data = computed<InventoryBrowseResponse | null>(() => {
    if (!props.active()) return null;
    props.uid();
    revision();
    const request = {
      category: category(),
      order: order(),
      query: query(),
      page: page(),
      pageSize: PAGE_SIZE,
      selectedIndex: selectedIndex(),
      historyPage: historyPage(),
      rarity: rarityFilter() === "all" ? null : Number(rarityFilter()),
      slot: slotFilter(),
      set: setFilter(),
      locked: lockedFilter(),
      equipped: equippedFilter(),
    };
    if (category() === "weapons" && weaponTypeFilter() !== "all") {
      const typeLabel =
        WEAPON_TYPE_FILTERS.find((item) => item.value === weaponTypeFilter())?.query ??
        weaponTypeFilter();
      const collected: InventoryRow[] = [];
      let first: InventoryBrowseResponse | null = null;
      let currentPage = 0;
      let pageCount = 1;
      do {
        const response = browseInventory({
          ...request,
          query: typeLabel,
          page: currentPage,
          pageSize: 60,
        });
        if (!response.available) return response;
        if (first == null) first = response;
        collected.push(
          ...(response.rows ?? []).filter((row) => row.typeLabel === typeLabel),
        );
        pageCount = Math.max(1, response.pageCount ?? 1);
        currentPage += 1;
      } while (currentPage < pageCount && currentPage < 20);
      if (first == null) return null;
      const needle = query().trim();
      const filtered =
        needle === ""
          ? collected
          : collected.filter((row) => rowMatchesQuery(row, needle));
      const total = filtered.length;
      const localPageCount = Math.max(1, Math.ceil(total / PAGE_SIZE));
      const safePage = Math.min(page(), localPageCount - 1);
      const start = safePage * PAGE_SIZE;
      const rows = filtered.slice(start, start + PAGE_SIZE).map((row, offset) => ({
        ...row,
        position: start + offset,
      }));
      const orderName =
        (first.orders ?? []).find((option) => option.key === order())?.label ??
        orderDisplayLabel(order()).replace(/^按/, "");
      const title = first.categoryLabel ?? "武器";
      return {
        ...first,
        rows,
        total,
        page: safePage,
        pageCount: localPageCount,
        summary:
          total === 0
            ? null
            : `${title} · 共 ${total} 项 · 第 ${safePage + 1}/${localPageCount} 页 · ${orderName}`,
        emptyKind: total === 0 ? "no-match" : null,
        emptyTitle: total === 0 ? `没有符合条件的${title}` : null,
        emptyMessage: null,
      };
    }
    return browseInventory(request);
  });

  const diffData = computed<InventoryDiffResponse | null>(() => {
    props.active();
    const uid = props.uid();
    if (uid == null || tab() !== "compare") return null;
    revision();
    return diffInventorySnapshots({
      baseId: compareBaseId() ?? undefined,
      targetId: compareTargetId() ?? undefined,
    });
  });

  let triageRequestToken = 0;
  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view === "all") {
      return;
    }
    const selected = selectedIndex();
    const filter = triageFilter();
    const currentPage = triagePage();
    triageRequestToken += 1 + revision() + triageRevision();
    const token = triageRequestToken;
    let active = true;
    loadInventoryTriage({
      selectedIndex: selected,
      view: view === "filters" ? "filters" : "triage",
      filter,
      page: currentPage,
    })
      .then((response) => {
        if (!active || token !== triageRequestToken) return;
        if (response.uid != null && response.uid !== uid) return;
        triageData.set(response);
      })
      .catch(() => {
        if (!active || token !== triageRequestToken) return;
        triageData.set({ available: false, error: "无法读取整理分析" });
      });
    return () => {
      active = false;
    };
  });

  let conclusionRequestToken = 0;
  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    if (uid == null || tab() !== "artifacts") return;
    const selected = selectedIndex();
    conclusionRequestToken += 1 + revision() + triageRevision();
    const token = conclusionRequestToken;
    let active = true;
    loadInventoryTriage({
      selectedIndex: selected,
      view: "triage",
      filter: "all",
      page: 0,
    })
      .then((response) => {
        if (!active || token !== conclusionRequestToken) return;
        if (response.uid != null && response.uid !== uid) return;
        conclusionData.set(response);
      })
      .catch(() => {
        if (!active || token !== conclusionRequestToken) return;
        conclusionData.set({ available: false, error: "无法读取整理分析" });
      });
    return () => {
      active = false;
    };
  });

  let enhanceRequestToken = 0;
  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view !== "enhance") {
      return;
    }
    const selected = selectedIndex();
    const target = enhanceTarget();
    const sort = enhanceSort();
    const excluded = enhanceExcluded();
    const currentPage = enhancePage();
    enhanceRequestToken += 1 + revision();
    const token = enhanceRequestToken;
    let active = true;
    loadInventoryEnhance({
      selectedIndex: selected,
      targetId: target,
      sort,
      excludedIds: excluded,
      page: currentPage,
    })
      .then((response) => {
        if (!active || token !== enhanceRequestToken) return;
        if (response.uid != null && response.uid !== uid) return;
        enhanceData.set(response);
      })
      .catch(() => {
        if (!active || token !== enhanceRequestToken) return;
        enhanceData.set({ available: false, error: "无法读取强化推荐" });
      });
    return () => {
      active = false;
    };
  });

  const selectTab = (next: string) => {
    tab.set(next as InventoryTabKey);
    page.set(0);
    triageData.set(null);
    enhanceData.set(null);
    setPopoverOpen.set(false);
    if (next !== "artifacts") {
      rarityFilter.set("all");
      slotFilter.set("all");
      setFilter.set("all");
      lockedFilter.set("all");
      equippedFilter.set("all");
    }
    if (next !== "weapons") {
      weaponTypeFilter.set("all");
    }
    if (next === "materials") {
      if (order() === "level") order.set("rarity");
    } else if (next === "weapons" || next === "compare") {
      if (order() === "quantity") order.set("rarity");
    }
  };

  const selectArtifactView = (next: string) => {
    artifactView.set(next as InventoryArtifactViewKey);
    triagePage.set(0);
    triageData.set(null);
    enhancePage.set(0);
    enhanceData.set(null);
    setPopoverOpen.set(false);
  };

  const selectEnhanceTarget = (next: string) => {
    enhanceTarget.set(next);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const selectEnhanceSort = (next: string) => {
    enhanceSort.set(next === "probability" ? "probability" : "expectedGain");
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const removeEnhanceCandidate = (artifactId: string) => {
    if (enhanceExcluded().includes(artifactId)) return;
    enhanceExcluded.set([...enhanceExcluded(), artifactId]);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const restoreEnhanceCandidates = () => {
    enhanceExcluded.set([]);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const selectTriageFilter = (next: string) => {
    triageFilter.set(next);
    triagePage.set(0);
    triageData.set(null);
  };

  const updateTriageSettings = (patch: Partial<InventoryTriageSettings>) => {
    const response = saveInventoryTriageSettings(patch);
    if (!response.ok) {
      if (response.message) {
        pushReceipt(
          response.message,
          "整理设置已保存",
          "整理设置保存失败",
          "notification-inventory-triage-settings",
        );
      }
      return;
    }
    triageRevision.update((value) => value + 1);
  };

  const requestResetTriage = () => {
    triageResetOpen.set(true);
  };

  const resetTriageSettings = () => {
    triageResetOpen.set(false);
    const response = resetInventoryTriageSettings();
    if (!response.ok) {
      if (response.message) {
        pushReceipt(
          response.message,
          "整理设置已恢复默认",
          "恢复默认整理设置失败",
          "notification-inventory-triage-reset",
        );
      }
      return;
    }
    triageRevision.update((value) => value + 1);
    triageData.set(null);
    conclusionData.set(null);
  };

  const exportSnapshot = () => {
    if (exporting()) return;
    exporting.set(true);
    exportInventorySnapshot()
      .then((response) => {
        exporting.set(false);
        if (response.message) {
          if (response.status === "cancelled") {
            pushReceipt(
              response.message,
              "已取消导出背包快照",
              "已取消导出背包快照",
              "notification-inventory-export",
            );
          } else {
            pushReceipt(
              response.message,
              "背包快照已导出",
              "导出背包快照失败",
              "notification-inventory-export",
            );
          }
        }
      })
      .catch(() => {
        exporting.set(false);
        pushReceipt(
          { tone: "danger", message: "导出背包快照失败" },
          "背包快照已导出",
          "导出背包快照失败",
          "notification-inventory-export",
        );
      });
  };

  const closeExportConfirm = () => {
    exportConfirmOpen.set(false);
    exportTriggerRef[0]?.focus();
  };

  const readFile = (path: string) => {
    importMessage.set(null);
    importPending.set(null);
    const response = readInventoryImport(path);
    if (!response.ok || !response.metadata) {
      importMessage.set(response.message ?? null);
      if (response.message) {
        pushReceipt(
          response.message,
          "背包快照文件已读取",
          "读取背包快照文件失败",
          "notification-inventory-import-read",
        );
      }
      return;
    }
    const metadata = response.metadata;
    importPending.set({
      metadata,
      timestamp: metadata.suggestedTime,
      omittedConfirmed: false,
      preview: null,
    });
  };

  const pickFile = () => {
    pickInventoryFile("inventory")
      .then((response) => {
        if (response.error) {
          importMessage.set({ tone: "danger", message: response.error });
          return;
        }
        if (!response.path) return;
        importPath.set(response.path);
        readFile(response.path);
      })
      .catch(() => {});
  };

  const clearFileState = () => {
    importPending.set(null);
    importMessage.set(null);
  };

  const updateTimestamp = (value: string) => {
    const current = importPending();
    if (!current) return;
    importPending.set({ ...current, timestamp: value, preview: null });
    importMessage.set(null);
  };

  const toggleOmitted = () => {
    const current = importPending();
    if (!current) return;
    importPending.set({
      ...current,
      omittedConfirmed: !current.omittedConfirmed,
      preview: null,
    });
    importMessage.set(null);
  };

  const previewImport = (uid: string) => {
    const current = importPending();
    if (!current) return;
    importMessage.set(null);
    const response = previewInventoryImport({
      token: current.metadata.token,
      uid,
      timestamp: current.timestamp,
      omittedConfirmed: current.omittedConfirmed,
    });
    if (!response.ok) {
      importPending.set({ ...current, preview: null });
      importMessage.set(response.message ?? null);
      return;
    }
    importPending.set({ ...current, preview: response });
  };

  const closeImportModal = () => {
    importOpen.set(false);
    importToggleRef[0]?.focus();
  };

  const cancelImport = () => {
    const response = cancelInventoryImport();
    if (response.message) {
      pushReceipt(
        response.message,
        "已取消导入背包快照",
        "已取消导入背包快照",
        "notification-inventory-import-cancel",
      );
    }
    importPending.set(null);
    importMessage.set(null);
    closeImportModal();
  };

  const commitImport = () => {
    const current = importPending();
    const preview = current?.preview;
    if (!current || !preview || preview.previewToken == null) return;
    commitInventoryImport({
      token: current.metadata.token,
      previewToken: preview.previewToken,
    })
      .then((response) => {
        if (!response.ok) {
          importMessage.set(response.message ?? null);
          if (response.message) {
            pushReceipt(
              response.message,
              "背包快照已导入",
              "导入背包快照失败",
              "notification-inventory-import",
            );
          }
          return;
        }
        if (response.message) {
          pushReceipt(
            response.message,
            "背包快照已导入",
            "导入背包快照失败",
            "notification-inventory-import",
          );
        }
        importMessage.set(null);
        importPending.set(null);
        importPath.set("");
        closeImportModal();
        revision.update((value) => value + 1);
      })
      .catch(() => {
        const notice: InventoryNotice = { tone: "danger", message: "导入背包快照失败" };
        importMessage.set(notice);
        pushReceipt(notice, "背包快照已导入", "导入背包快照失败", "notification-inventory-import");
      });
  };

  const closeSyncModal = () => {
    syncOpen.set(false);
    syncToggleRef[0]?.focus();
  };

  const runSync = () => {
    if (syncing()) return;
    syncing.set(true);
    syncOutcome.set(null);
    syncMessage.set(null);
    syncInventoryMaterials()
      .then((response) => {
        syncing.set(false);
        if (response.message) {
          const accountUid = data()?.sync?.accountUid ?? props.uid() ?? "";
          syncOutcome.set({ uid: accountUid, notice: response.message });
          syncMessage.set(response.message);
          pushReceipt(
            response.message,
            "材料同步完成",
            "材料同步失败",
            "notification-inventory-sync",
          );
        }
        if (response.ok) revision.update((value) => value + 1);
        closeSyncModal();
      })
      .catch(() => {
        syncing.set(false);
        const notice: InventoryNotice = { tone: "danger", message: "米游社材料同步失败" };
        syncMessage.set(notice);
        pushReceipt(notice, "材料同步完成", "材料同步失败", "notification-inventory-sync");
        closeSyncModal();
      });
  };

  const cancelSync = () => {
    if (!syncing()) return;
    const response = cancelInventorySync();
    syncing.set(false);
    if (response.message) {
      const accountUid = data()?.sync?.accountUid ?? props.uid() ?? "";
      syncOutcome.set({ uid: accountUid, notice: response.message });
      syncMessage.set(response.message);
      pushReceipt(
        response.message,
        "已取消材料同步",
        "已取消材料同步",
        "notification-inventory-sync",
      );
    }
  };

  const openDetail = (link: LinkRef) => {
    openEncyclopediaDetail(
      { category: link.category, slug: link.slug },
      { origin: "inventory", trailName: link.trailName ?? link.name },
    );
  };

  const resetFilters = () => {
    rarityFilter.set("all");
    slotFilter.set("all");
    setFilter.set("all");
    weaponTypeFilter.set("all");
    lockedFilter.set("all");
    equippedFilter.set("all");
    query.set("");
    page.set(0);
    setPopoverOpen.set(false);
  };

  const conclusionAt = (index: number): InventoryTriageConclusion | null => {
    const mainRows =
      artifactView() === "triage" && triageFilter() === "all" && triagePage() === 0
        ? triageData()?.triage?.rows ?? []
        : conclusionData()?.triage?.rows ?? [];
    const match =
      mainRows.find((row) => row.index === index) ??
      (conclusionData()?.triage?.rows ?? []).find((row) => row.index === index) ??
      (triageData()?.triage?.rows ?? []).find((row) => row.index === index);
    if (!match) return null;
    return {
      label: match.categoryLabel,
      tone: match.categoryTone,
      targetLabel: match.targetLabel,
      scoreText: match.scoreText,
      rules: match.rules,
    };
  };

  // Explicit item selection only. Inspector preview never falls back to list[0]
  // so filtering, paging, sorting, tabs and snapshot refreshes all land on the
  // unselected empty state instead of highlighting the first row.
  const selectedMainRow = computed<InventoryRow | null>(() => {
    const list = data()?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });
  const selectedTriageRow = computed<InventoryTriageRow | null>(() => {
    const list = triageData()?.triage?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });
  const selectedEnhanceRow = computed<InventoryEnhanceRow | null>(() => {
    const list = enhanceData()?.rows ?? [];
    const wanted = selectedItemIndex();
    if (wanted == null) return null;
    return list.find((row) => row.index === wanted) ?? null;
  });

  const inspectorItem = computed<InventoryInspectorItem | null>(() => {
    if (tab() !== "artifacts" || artifactView() === "all") {
      const row = selectedMainRow();
      if (!row) return null;
      return {
        key: `${row.kind}-${row.key}-${row.index}`,
        kind: row.kind,
        name: row.name,
        subtitle: row.subtitle,
        detail: row.detail,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel ?? null,
        mainStatText: row.mainStatText ?? null,
        artifact: row.artifact,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: row.kind === "artifact" ? conclusionAt(row.index) : null,
      };
    }
    if (artifactView() === "triage") {
      const row = selectedTriageRow();
      if (!row) return null;
      return {
        key: `artifact-${row.key}-${row.index}`,
        kind: "artifact",
        name: row.name,
        subtitle: row.subtitle,
        detail: row.mainStatText ?? null,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel ?? null,
        mainStatText: row.mainStatText ?? null,
        artifact: row.artifact ?? null,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: {
          label: row.categoryLabel,
          tone: row.categoryTone,
          targetLabel: row.targetLabel,
          scoreText: row.scoreText,
          rules: row.rules,
        },
      };
    }
    if (artifactView() === "enhance") {
      const row = selectedEnhanceRow();
      if (!row) return null;
      return {
        key: `artifact-${row.key}-${row.index}`,
        kind: "artifact",
        name: row.name,
        subtitle: row.subtitle,
        detail: row.mainStatText,
        rarity: row.rarity,
        icon: row.icon,
        link: row.link,
        missingText: row.missingText,
        slotLabel: row.slotLabel,
        mainStatText: row.mainStatText,
        artifact: row.artifact,
        equipped: row.equipped ?? false,
        ownerName: row.ownerName ?? null,
        ownerIcon: row.ownerIcon ?? null,
        conclusion: conclusionAt(row.index),
      };
    }
    const row = selectedMainRow();
    if (!row) return null;
    return {
      key: `artifact-${row.key}-${row.index}`,
      kind: "artifact",
      name: row.name,
      subtitle: row.subtitle,
      detail: row.detail,
      rarity: row.rarity,
      icon: row.icon,
      link: row.link,
      missingText: row.missingText,
      slotLabel: row.slotLabel ?? null,
      mainStatText: row.mainStatText ?? null,
      artifact: row.artifact,
      equipped: row.equipped ?? false,
      ownerName: row.ownerName ?? null,
      ownerIcon: row.ownerIcon ?? null,
      conclusion: conclusionAt(row.index),
    };
  });

  const selectedItemValue = computed(() => {
    if (tab() === "artifacts" && artifactView() === "triage") {
      return selectedTriageRow()?.index ?? -1;
    }
    if (tab() === "artifacts" && artifactView() === "enhance") {
      return selectedEnhanceRow()?.index ?? -1;
    }
    return selectedMainRow()?.index ?? -1;
  });

  const emptyPrimaryVisible = computed(() => {
    if (props.uid() == null) return true;
    const current = data();
    if (!current || current.available === false) return false;
    if (current.hasHistory === false) return true;
    if (tab() === "compare") {
      return diffData()?.available !== false && diffData()?.enough === false;
    }
    if (category() === "artifacts") {
      const view = artifactView();
      if (view === "all") return current.emptyKind != null;
      if (view === "triage") {
        return (
          triageData()?.error == null &&
          triageData()?.triage != null &&
          (triageData()?.triage?.total ?? 0) === 0
        );
      }
      if (view === "enhance") {
        return (
          enhanceData() != null &&
          enhanceData()?.error == null &&
          (enhanceData()?.total ?? 0) === 0
        );
      }
    }
    if (current.emptyKind != null) return true;
    return false;
  });

  const modalOpen = computed(
    () =>
      importOpen() ||
      syncOpen() ||
      exportConfirmOpen() ||
      triageResetOpen(),
  );

  const headerImportVariant = computed(() =>
    emptyPrimaryVisible() || modalOpen() ? "secondary" : "primary",
  );

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const openAccount = () => props.onOpenAccount();
  const exportSummary = () => data()?.exportSummary ?? null;
  const selectItem = (index: number) => {
    selectedItemIndex.set(index);
  };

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
                      data()?.uid == null ||
                      data()?.hasHistory === false ||
                      exporting()
                    }
                    controlRef={(node) => {
                      exportTriggerRef[0] = node;
                    }}
                    onPress={() => exportConfirmOpen.set(true)}
                  />
                  <Button
                    testID="inventory-import-toggle"
                    label="导入背包快照"
                    variant={headerImportVariant()}
                    controlRef={(node) => {
                      importToggleRef[0] = node;
                    }}
                    onPress={() => {
                      importMessage.set(null);
                      importOpen.set(true);
                    }}
                  />
                  <Button
                    testID="inventory-sync-toggle"
                    label="材料同步"
                    variant="secondary"
                    disabled={data()?.uid == null}
                    expanded={syncOpen()}
                    controlRef={(node) => {
                      syncToggleRef[0] = node;
                    }}
                    onPress={() => {
                      syncMessage.set(null);
                      syncOpen.set(true);
                    }}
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
                          <InventoryBrowser
                            data={data()}
                            diff={diffData()}
                            columns={mainColumns()}
                            filterColumns={analysisColumns()}
                            tab={tab()}
                            category={category()}
                            itemView={itemView()}
                            order={order()}
                            page={page()}
                            query={query()}
                            historyPage={historyPage()}
                            historyOpen={historyOpen()}
                            selectedIndex={selectedIndex()}
                            selectedItemIndex={selectedItemValue()}
                            rarityFilter={rarityFilter()}
                            slotFilter={slotFilter()}
                            setFilter={setFilter()}
                            weaponTypeFilter={weaponTypeFilter()}
                            lockedFilter={lockedFilter()}
                            equippedFilter={equippedFilter()}
                            setPopoverOpen={setPopoverOpen()}
                            artifactView={artifactView()}
                            triageData={triageData()}
                            triageFilter={triageFilter()}
                            triagePage={triagePage()}
                            enhanceData={enhanceData()}
                            enhanceTarget={enhanceTarget()}
                            enhanceSort={enhanceSort()}
                            compareBaseId={compareBaseId()}
                            compareTargetId={compareTargetId()}
                            inspectorItem={inspectorItem()}
                            resetTriggerRef={(node) => {
                              resetTriggerRef[0] = node;
                            }}
                            onTab={selectTab}
                            onItemView={(value) =>
                              itemView.set(value === "table" ? "table" : "grid")
                            }
                            onToggleHistory={() => historyOpen.update((open) => !open)}
                            onHistoryPage={(next) => historyPage.set(next)}
                            onSelectHistory={(index) => {
                              selectedIndex.set(index);
                              selectedItemIndex.set(null);
                              page.set(0);
                              triagePage.set(0);
                              triageData.set(null);
                              enhancePage.set(0);
                              enhanceExcluded.set([]);
                              enhanceData.set(null);
                              conclusionData.set(null);
                            }}
                            onArtifactView={selectArtifactView}
                            onTriageFilter={selectTriageFilter}
                            onTriagePage={(next) => triagePage.set(next)}
                            onSelectItem={selectItem}
                            onSaveTriageSettings={updateTriageSettings}
                            onRequestResetTriage={requestResetTriage}
                            onEnhanceTarget={selectEnhanceTarget}
                            onEnhanceSort={selectEnhanceSort}
                            onEnhancePage={(next) => enhancePage.set(next)}
                            onRemoveEnhance={removeEnhanceCandidate}
                            onRestoreEnhance={restoreEnhanceCandidates}
                            onOrder={(next) => {
                              order.set(next);
                              page.set(0);
                            }}
                            onQuery={(value) => {
                              query.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onPage={(next) => page.set(next)}
                            onRarityFilter={(value) => {
                              rarityFilter.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onSlotFilter={(value) => {
                              slotFilter.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onSetFilter={(value) => {
                              setFilter.set(value);
                              page.set(0);
                            }}
                            onWeaponTypeFilter={(value) => {
                              weaponTypeFilter.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onLockedFilter={(value) => {
                              lockedFilter.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onEquippedFilter={(value) => {
                              equippedFilter.set(value);
                              page.set(0);
                              setPopoverOpen.set(false);
                            }}
                            onSetPopoverOpen={(open) => setPopoverOpen.set(open)}
                            onResetFilters={resetFilters}
                            onCompareBase={(id) => compareBaseId.set(id)}
                            onCompareTarget={(id) => compareTargetId.set(id)}
                            onOpenImport={() => {
                              importMessage.set(null);
                              importOpen.set(true);
                            }}
                            onOpenDetail={openDetail}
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
                              onPress={() => {
                                importMessage.set(null);
                                importOpen.set(true);
                              }}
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
                        onPress={openAccount}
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
        open={importOpen()}
        path={importPath()}
        pending={importPending()}
        message={importMessage()}
        onPathChange={(value) => {
          importPath.set(value);
          clearFileState();
        }}
        onPick={pickFile}
        onRead={() => readFile(importPath())}
        onTimestampChange={updateTimestamp}
        onToggleOmitted={toggleOmitted}
        onPreview={previewImport}
        onCommit={commitImport}
        onCancel={cancelImport}
        onOpenAccount={openAccount}
      />

      <SyncDialog
        open={syncOpen()}
        uid={props.uid()}
        sync={data()?.sync}
        syncing={syncing()}
        message={syncMessage()}
        onSync={runSync}
        onCancelSync={cancelSync}
        onClose={() => {
          if (syncing()) cancelSync();
          closeSyncModal();
        }}
      />

      <ConfirmDialog
        open={exportConfirmOpen()}
        title={`导出 UID ${data()?.uid ?? ""} 的背包快照？`}
        confirmLabel="选择保存位置"
        destructive={false}
        testID="inventory-export-dialog"
        cancelTestID="inventory-export-cancel"
        confirmTestID="inventory-export-confirm"
        width={460}
        restoreFocus={() => exportTriggerRef[0]?.focus()}
        onCancel={closeExportConfirm}
        onConfirm={() => {
          exportConfirmOpen.set(false);
          exportTriggerRef[0]?.focus();
          exportSnapshot();
        }}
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
        open={triageResetOpen()}
        title={`恢复 UID ${data()?.uid ?? ""} 的默认整理保护规则？`}
        description="将重置保护开关与高等级阈值，并重新计算整理清单。"
        confirmLabel="恢复默认"
        destructive={false}
        testID="inventory-triage-reset-dialog"
        cancelTestID="inventory-triage-reset-cancel"
        confirmTestID="inventory-triage-reset-confirm"
        restoreFocus={() => resetTriggerRef[0]?.focus()}
        onCancel={() => {
          triageResetOpen.set(false);
          resetTriggerRef[0]?.focus();
        }}
        onConfirm={resetTriageSettings}
      />
    </View>
  );
}
