//! Inventory item card and table subviews.

import { Text, View } from "nsh";
import {
  Card,
  DataTable,
  QuietLink,
  RarityBadge,
  type DataTableColumn,
} from "../design/components";
import { MICRO, SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { LinkRef } from "../encyclopedia/types";
import { ItemIcon, OwnerBadge } from "./parts";
import type { InventoryBrowseResponse, InventoryRow } from "./types";

export function ItemCard(props: {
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

export function InventoryTableView(props: {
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
