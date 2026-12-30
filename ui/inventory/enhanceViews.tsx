//! Inventory artifact enhance-recommendation subviews.

import { Text, View } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  EmptyState,
  InlineField,
  LoadingNote,
  Pagination,
  PillBadge,
  ProgressBar,
  QuietLink,
  RarityBadge,
  SegmentedControl,
  SelectControl,
  ToolbarCard,
  ToolbarGroup,
} from "../design/components";
import { MICRO, RADIUS_INNER, SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { LinkRef } from "../encyclopedia/types";
import { ItemIcon, OwnerBadge } from "./parts";
import type {
  InventoryEnhanceResponse,
  InventoryEnhanceRow,
} from "./types";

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

export function InventoryEnhanceView(props: {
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
