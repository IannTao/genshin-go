//! Inventory artifact triage, farm-rule and filter-rule subviews.

import type { ViewRef } from "nsh";
import { Text, View } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  EmptyState,
  FilterChip,
  Hairline,
  InlineField,
  LoadingNote,
  Pagination,
  PillBadge,
  ProgressBar,
  QuietLink,
  RarityBadge,
  SelectControl,
  SwitchRow,
  ToolbarCard,
  ToolbarGroup,
} from "../design/components";
import { MICRO, RADIUS_INNER, SPACE_1, SPACE_2, SPACE_3, SPACE_4 } from "../design/spacing";
import { p } from "../design/tokens";
import { asBadgeTone } from "../design/tone";
import { BODY, CONTROL, META } from "../design/typography";
import type {
  EncyclopediaLinkRef as LinkRef,
  InventoryArtifactAnalysisResponse,
  InventoryIconRequest,
  InventoryTriageRow,
  InventoryTriageSettings,
} from "genshin-go/native";
import { ItemIcon, OwnerBadge } from "./parts";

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
        <PillBadge label={row().categoryLabel} tone={asBadgeTone(row().categoryTone)} />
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

export function InventoryTriageView(props: {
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

export function InventoryFilterRules(props: {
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
