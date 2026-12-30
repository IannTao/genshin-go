//! Inventory snapshot compare subviews and diff row formatting.

import { Text, View } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  EmptyState,
  Hairline,
  InlineField,
  PillBadge,
  RarityBadge,
  SelectControl,
  ToolbarCard,
  ToolbarGroup,
} from "../design/components";
import {
  INVENTORY_SNAPSHOT_SELECT_WIDTH,
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { LinkRef } from "../encyclopedia/types";
import { ItemIcon, OwnerBadge } from "./parts";
import type {
  InventoryDiffArtifact,
  InventoryDiffResponse,
  InventoryRow,
  InventorySnapshotSummary,
} from "./types";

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

export function CompareView(props: {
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
