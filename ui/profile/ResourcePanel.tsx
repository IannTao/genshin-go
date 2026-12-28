//! Sanctifying Elixir, Dust of Enlightenment and H-day farming planning view.

import { Text, View, cleanup, effect, signal, untracked, type ViewRef } from "nsh";
import {
  AlertBanner,
  Button,
  CompactField,
  DataTable,
  EmptyState,
  FilterChip,
  Hairline,
  PillBadge,
  Popover,
  ProgressBar,
  PropertyRow,
  SelectControl,
  SwitchRow,
  TextInput,
  type DataTableColumn,
} from "../design/components";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import {
  plannerResourceCancel,
  plannerResourceLong,
  plannerResourceProgress,
  plannerResourceRefresh,
  plannerResourceSave,
} from "./bridge";
import {
  ProfileIcon,
  ProfileItemImage,
  ProfileNestedCard,
  ProfileSectionCard,
  ProfileToolbar,
  ProfileToolbarField,
  ProfileToolbarGroup,
} from "./parts";
import type {
  PlannerResourceDustRow,
  PlannerResourceElixirRow,
  PlannerResourceSnapshot,
  ProfileSnapshot,
} from "./types";

interface ResourcePanelProps {
  snapshot: () => ProfileSnapshot;
  apply: (next: ProfileSnapshot) => void;
  active: () => boolean;
  onOpenTargets: () => void;
}

function percent(value: number): string {
  return `${(value * 100).toFixed(1)}%`;
}

function signedGain(value: number): string {
  return `+${value.toFixed(2)}`;
}

function budgetSourceLabel(source: string): string {
  if (source === "inventory") return "来自当前背包";
  if (source === "manual") return "试算值";
  return "背包未捕获";
}

function budgetSourceTone(source: string): "accent" | "info" | "warning" {
  if (source === "inventory") return "accent";
  if (source === "manual") return "info";
  return "warning";
}

function parseOptionalBudget(raw: string): number | null | undefined {
  const trimmed = raw.trim();
  if (trimmed.length === 0) return null;
  if (!/^\d+$/.test(trimmed)) return undefined;
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < 0 || value > 4_000_000_000) return undefined;
  return value;
}

function parsePositiveInteger(raw: string): number | undefined {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return undefined;
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value <= 0 || value > 4_000_000_000) return undefined;
  return value;
}

export function ResourcePanel(props: ResourcePanelProps) {
  const planner = () => props.snapshot().planner;
  const resource = (): PlannerResourceSnapshot => planner().resource;
  const report = () => resource().report;
  const longRun = () => resource().longRun;

  const selectedTargetId = signal("");
  const onlyInitialFour = signal(false);
  const elixirDraft = signal("");
  const dustDraft = signal("");
  const daysDraft = signal("30");
  const dailyResinDraft = signal("180");
  const progressDraft = signal("0");
  const stageDraft = signal("0");
  const draftError = signal<string | null>(null);
  const running = signal(false);
  const cancelling = signal(false);
  const progress = signal(0);
  const farmOpen = signal(false);
  const settingsOpen = signal<"elixir" | "dust" | "enlightenment" | null>(null);
  const elixirAnchor = signal<ViewRef | null>(null);
  const dustAnchor = signal<ViewRef | null>(null);
  const enlightenmentAnchor = signal<ViewRef | null>(null);

  let lastUid = "";
  let lastConfigSignature = "__initial__";
  let lastTargetSignature = "__initial__";
  let lastRefreshKey = "";
  let refreshToken = 0;
  let runToken = 0;
  let pollTimer: ReturnType<typeof setTimeout> | null = null;
  let pollActive = false;

  cleanup(() => {
    pollActive = false;
    if (pollTimer !== null) clearTimeout(pollTimer);
  });

  effect(() => {
    if (!props.active()) return;
    const current = planner();
    const snapshot = resource();
    const uid = current.uid ?? "";
    const signature = `${uid}|${snapshot.elixirBudget}|${snapshot.dustBudget}|${snapshot.elixirBudgetSource}|${snapshot.dustBudgetSource}|${snapshot.progress}|${snapshot.stage}|${snapshot.days}|${snapshot.dailyResin}|${snapshot.resinPerRun}`;
    if (signature === lastConfigSignature) return;
    lastConfigSignature = signature;
    untracked(() => {
      const uidChanged = uid !== lastUid;
      lastUid = uid;
      if (uidChanged) {
        runToken += 1;
        running.set(false);
        cancelling.set(false);
        progress.set(0);
        draftError.set(null);
        settingsOpen.set(null);
        onlyInitialFour.set(snapshot.onlyInitialFour);
      }
      elixirDraft.set(snapshot.elixirBudgetSource === "missing" ? "" : String(snapshot.elixirBudget));
      dustDraft.set(snapshot.dustBudgetSource === "missing" ? "" : String(snapshot.dustBudget));
      progressDraft.set(String(snapshot.progress));
      stageDraft.set(String(snapshot.stage));
      daysDraft.set(String(snapshot.days));
      dailyResinDraft.set(String(snapshot.dailyResin));
    });
  });

  effect(() => {
    if (!props.active()) return;
    const current = planner();
    const uid = current.uid ?? "";
    const ids = current.targets.map((target) => target.targetId);
    const signature = `${uid}|${ids.join(",")}|${current.resource.targetId ?? ""}`;
    if (signature === lastTargetSignature) return;
    lastTargetSignature = signature;
    untracked(() => {
      const currentSelected = selectedTargetId();
      if (ids.includes(currentSelected)) return;
      const saved = current.resource.targetId;
      selectedTargetId.set(saved != null && ids.includes(saved) ? saved : (ids[0] ?? ""));
    });
  });

  effect(() => {
    const current = planner();
    const active = props.active();
    const targetId = selectedTargetId();
    const only = onlyInitialFour();
    if (!active || current.state !== "ready" || !targetId) return;
    const key = `${current.uid ?? ""}|${targetId}|${only}`;
    if (key === lastRefreshKey) return;
    lastRefreshKey = key;
    const token = ++refreshToken;
    untracked(() => {
      plannerResourceRefresh({ targetId, onlyInitialFour: only })
        .then((snap) => {
          if (token !== refreshToken) return;
          props.apply(snap);
        })
        .catch(() => {});
    });
  });

  const targets = () => planner().targets;

  const progressValue = (): number => {
    const value = Number(progressDraft());
    return Number.isInteger(value) && value >= 0 && value <= 5 ? value : 0;
  };
  const stageValue = (): number => {
    const value = Number(stageDraft());
    return value === 1 || value === 2 ? value : 0;
  };
  const nextPreview = (): string => {
    const value = progressValue();
    const stage = stageValue();
    const guarantee = stage === 2 ? 4 : 3;
    return value >= 5
      ? `${value}/6 → 6/6 · 触发 ${guarantee} 次保底`
      : `${value}/6 → ${value + 1}/6 · 本次保底 2 次`;
  };
  const guaranteeLabel = (): string => {
    const value = progressValue();
    const stage = stageValue();
    const guarantee = stage === 2 ? 4 : 3;
    return value >= 5 ? `触发 ${guarantee} 次保底` : `下次跨门槛保底 ${guarantee} 次`;
  };
  const estimatedRuns = (): number => {
    const days = parsePositiveInteger(daysDraft());
    const resin = parsePositiveInteger(dailyResinDraft());
    if (days === undefined || resin === undefined) return 0;
    return Math.floor((days * resin) / Math.max(1, resource().resinPerRun));
  };

  const saveSettings = () => {
    const targetId = selectedTargetId();
    if (!targetId) {
      draftError.set("请先选择配装目标");
      return;
    }
    const elixirBudget = parseOptionalBudget(elixirDraft());
    const dustBudget = parseOptionalBudget(dustDraft());
    if (elixirBudget === undefined || dustBudget === undefined) {
      draftError.set("祝圣之霜与启圣之尘预算需为非负整数");
      return;
    }
    const days = parsePositiveInteger(daysDraft());
    const dailyResin = parsePositiveInteger(dailyResinDraft());
    if (days === undefined || dailyResin === undefined) {
      draftError.set("刷取天数与日均树脂需为正整数");
      return;
    }
    draftError.set(null);
    plannerResourceSave({
      targetId,
      elixirBudget,
      dustBudget,
      progress: progressValue(),
      stage: stageValue(),
      days,
      dailyResin,
      onlyInitialFour: onlyInitialFour(),
    })
      .then((snap) => props.apply(snap))
      .catch(() => {});
  };

  const changeOnlyInitialFour = (checked: boolean) => {
    onlyInitialFour.set(checked);
  };

  const stopPolling = () => {
    pollActive = false;
    if (pollTimer !== null) {
      clearTimeout(pollTimer);
      pollTimer = null;
    }
  };

  const startLongRun = () => {
    if (running()) return;
    const targetId = selectedTargetId();
    if (!targetId) {
      draftError.set("请先选择配装目标");
      return;
    }
    const days = parsePositiveInteger(daysDraft());
    const dailyResin = parsePositiveInteger(dailyResinDraft());
    if (days === undefined || dailyResin === undefined) {
      draftError.set("刷取天数与日均树脂需为正整数");
      return;
    }
    draftError.set(null);
    running.set(true);
    cancelling.set(false);
    progress.set(0);
    const token = ++runToken;
    stopPolling();
    pollActive = true;
    const poll = () => {
      if (!pollActive) return;
      plannerResourceProgress()
        .then((next) => {
          if (!pollActive) return;
          progress.set(next.progress);
        })
        .catch(() => {});
      if (pollActive) pollTimer = setTimeout(poll, 120);
    };
    pollTimer = setTimeout(poll, 120);
    plannerResourceLong({
      targetId,
      onlyInitialFour: onlyInitialFour(),
      progress: progressValue(),
      stage: stageValue(),
      days,
      dailyResin,
      resinPerRun: resource().resinPerRun,
    })
      .then((snap) => {
        stopPolling();
        if (token !== runToken) return;
        running.set(false);
        cancelling.set(false);
        progress.set(1);
        props.apply(snap);
      })
      .catch(() => {
        stopPolling();
        if (token !== runToken) return;
        running.set(false);
        cancelling.set(false);
      });
  };

  const cancelLongRun = () => {
    if (!running() || cancelling()) return;
    cancelling.set(true);
    plannerResourceCancel();
  };

  const farmResult = () => longRun().result;
  const error = () => draftError() ?? resource().error;
  const hasElixirRows = () =>
    (report()?.elixir.rows ?? []).some((row: { hasRecommendation: boolean }) => row.hasRecommendation);
  const hasDustRows = () => (report()?.dust.rows.length ?? 0) > 0;
  const elixirPillLabel = () => {
    const raw = elixirDraft().trim();
    return `祝圣之霜 ${raw.length > 0 ? raw : String(resource().elixirBudget)}（${budgetSourceLabel(resource().elixirBudgetSource)}）`;
  };
  const dustPillLabel = () => {
    const raw = dustDraft().trim();
    return `启圣之尘 ${raw.length > 0 ? raw : String(resource().dustBudget)}（${budgetSourceLabel(resource().dustBudgetSource)}）`;
  };
  const toggleSettings = (panel: "elixir" | "dust" | "enlightenment") => {
    settingsOpen.set(settingsOpen() === panel ? null : panel);
  };
  const farmSummary = () => {
    const result = farmResult();
    if (!result || result.cancelled) return null;
    return `自然刷本期望 ${signedGain(result.natural.expectedGain)} · 提升概率 ${percent(result.natural.improvementProbability)}`;
  };
  const numericCellStyle = (strong: boolean) => ({
    fontSize: BODY,
    fontWeight: strong ? ("500" as const) : ("400" as const),
    color: p().ink,
    fontVariant: ["tabular-nums"] as ("tabular-nums")[],
    textAlign: "right" as const,
  });
  const elixirColumns = (): DataTableColumn<PlannerResourceElixirRow>[] => [
    {
      key: "item",
      label: "部位与词条",
      flex: 2.4,
      minWidth: 190,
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
          <ProfileIcon
            icon={() => ({
              kind: "artifact",
              setKey: row.setKey ?? "",
              slot: row.slot,
              rarity: 5,
            })}
            testId={`planner-resource-elixir-icon-${row.slot}`}
            size={28}
            artifact
            accessibilityLabel={row.slotLabel}
          />
          <View style={{ flex: 1, minWidth: 0 }}>
            <Text
              testID={`${row.testId}-main`}
              style={{
                fontSize: BODY,
                fontWeight: "500",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {row.hasRecommendation
                ? `${row.slotLabel} · ${row.mainStatLabel ?? ""}`
                : `${row.slotLabel} · 暂无提升方案`}
            </Text>
            <If when={row.hasRecommendation}>
              <Text
                testID={`${row.testId}-substats`}
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                }}
              >
                {`${row.setLabel ?? ""} · ${row.substatsLabel ?? ""}`}
              </Text>
            </If>
          </View>
          <If when={row.hasRecommendation && !row.affordable}>
            <PillBadge
              testID={`${row.testId}-unaffordable`}
              label="预算不足"
              tone="warning"
            />
          </If>
        </View>
      ),
    },
    {
      key: "cost",
      label: "消耗",
      numeric: true,
      flex: 0.6,
      minWidth: 56,
      render: (row) => (
        <Text testID={`${row.testId}-cost`} style={numericCellStyle(false)}>
          {String(row.cost)}
        </Text>
      ),
    },
    {
      key: "gain",
      label: "期望提升",
      numeric: true,
      flex: 0.9,
      minWidth: 80,
      render: (row) =>
        row.hasRecommendation ? (
          <Text testID={`${row.testId}-gain`} style={numericCellStyle(true)}>
            {signedGain(row.expectedGain)}
          </Text>
        ) : (
          <Text style={{ ...numericCellStyle(false), color: p().mutedInk }}>—</Text>
        ),
    },
    {
      key: "prob",
      label: "概率",
      numeric: true,
      flex: 0.8,
      minWidth: 64,
      render: (row) =>
        row.hasRecommendation ? (
          <Text testID={`${row.testId}-probability`} style={numericCellStyle(false)}>
            {percent(row.improvementProbability)}
          </Text>
        ) : (
          <Text style={{ ...numericCellStyle(false), color: p().mutedInk }}>—</Text>
        ),
    },
    {
      key: "rate",
      label: "每霜",
      numeric: true,
      flex: 0.8,
      minWidth: 64,
      render: (row) =>
        row.hasRecommendation ? (
          <Text testID={`${row.testId}-rate`} style={numericCellStyle(false)}>
            {signedGain(row.gainPerCost)}
          </Text>
        ) : (
          <Text style={{ ...numericCellStyle(false), color: p().mutedInk }}>—</Text>
        ),
    },
  ];
  const dustColumns = (): DataTableColumn<PlannerResourceDustRow>[] => [
    {
      key: "item",
      label: "重塑圣遗物",
      flex: 2.4,
      minWidth: 190,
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
          <ProfileIcon
            icon={() => ({
              kind: "artifact",
              setKey: row.setKey ?? "",
              slot: row.slot,
              rarity: 5,
            })}
            testId={`planner-resource-dust-icon-${row.testId}`}
            size={28}
            artifact
            accessibilityLabel={row.slotLabel}
          />
          <View style={{ flex: 1, minWidth: 0 }}>
            <Text
              testID={`${row.testId}-title`}
              style={{
                fontSize: BODY,
                fontWeight: "500",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {`${row.setLabel} · ${row.slotLabel} +20 · ${row.mainStatLabel}`}
            </Text>
            <View
              style={{
                minWidth: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_1,
              }}
            >
              <Text
                testID={`${row.testId}-initial`}
                style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}
              >
                {row.initialLabel}
              </Text>
              <Text style={{ fontSize: META, color: p().mutedInk }}>·</Text>
              <Text
                testID={`${row.testId}-lock`}
                style={{
                  flexShrink: 1,
                  minWidth: 0,
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                }}
              >
                {`锁定 ${row.lockedSubstatsLabel}`}
              </Text>
            </View>
          </View>
          <If when={!row.affordable}>
            <PillBadge
              testID={`${row.testId}-unaffordable`}
              label="尘不足"
              tone="warning"
            />
          </If>
        </View>
      ),
    },
    {
      key: "cost",
      label: "消耗",
      numeric: true,
      flex: 0.6,
      minWidth: 56,
      render: (row) => (
        <Text testID={`${row.testId}-cost`} style={numericCellStyle(false)}>
          {String(row.dustCost)}
        </Text>
      ),
    },
    {
      key: "gain",
      label: "期望提升",
      numeric: true,
      flex: 0.9,
      minWidth: 80,
      render: (row) => (
        <Text testID={`${row.testId}-gain`} style={numericCellStyle(true)}>
          {signedGain(row.expectedGain)}
        </Text>
      ),
    },
    {
      key: "prob",
      label: "概率",
      numeric: true,
      flex: 0.8,
      minWidth: 64,
      render: (row) => (
        <Text testID={`${row.testId}-probability`} style={numericCellStyle(false)}>
          {percent(row.improvementProbability)}
        </Text>
      ),
    },
    {
      key: "rate",
      label: "每尘",
      numeric: true,
      flex: 0.8,
      minWidth: 64,
      render: (row) => (
        <Text testID={`${row.testId}-rate`} style={numericCellStyle(false)}>
          {signedGain(row.gainPerCost)}
        </Text>
      ),
    },
  ];

  return (
    <View testID="planner-resource-panel" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={planner().state !== "ready"}>
        <Text testID="planner-resource-loading" style={{ fontSize: BODY, color: p().mutedInk }}>
          正在读取霜尘规划…
        </Text>
      </If>
      <If when={planner().state === "ready" && targets().length === 0}>
        <EmptyState
          testID="planner-resource-empty-targets"
          title="尚未配置配装目标"
          action={
            <Button
              testID="planner-resource-empty-targets-cta"
              label="前往配装目标"
              variant="primary"
              onPress={props.onOpenTargets}
            />
          }
        />
      </If>
      <If when={planner().state === "ready" && targets().length > 0}>
        <>
      <If when={error()}>
        {(message) => (
          <AlertBanner testID="planner-resource-error" tone="danger" message={message() ?? ""} />
        )}
      </If>

      <ProfileToolbar testID="planner-resource-toolbar">
        <ProfileToolbarGroup testID="planner-resource-toolbar-fields">
          <ProfileToolbarField
            label="目标角色"
            testID="planner-resource-target-field"
            labelTestID="planner-resource-target-label"
          >
            <SelectControl
              label="目标角色"
              testID="planner-resource-target"
              value={selectedTargetId()}
              options={targets().map((target) => ({
                value: target.targetId,
                label: `${target.characterName} · ${target.purposeLabel}`,
              }))}
              onChange={(value) => selectedTargetId.set(value)}
              style={{ width: 220 }}
              menuWidth={260}
            />
          </ProfileToolbarField>
          <Button
            variant="ghost"
            accessibilityLabel={elixirPillLabel()}
            expanded={settingsOpen() === "elixir"}
            testID="planner-resource-elixir-trigger"
            controlRef={(node) => elixirAnchor.set(node)}
            onPress={() => toggleSettings("elixir")}
            style={{ paddingHorizontal: SPACE_1, paddingVertical: 0 }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_1 }}>
              <ProfileItemImage
                icon={() => ({ kind: "item", key: "SanctifyingElixir", rarity: 5 })}
                testId="planner-resource-elixir-icon"
                size={28}
                rarity={5}
                accessibilityLabel="祝圣之霜"
              />
              <PillBadge
                testID="planner-resource-elixir-budget-source"
                label={elixirPillLabel()}
                tone={budgetSourceTone(resource().elixirBudgetSource)}
              />
            </View>
          </Button>
          <Button
            variant="ghost"
            accessibilityLabel={dustPillLabel()}
            expanded={settingsOpen() === "dust"}
            testID="planner-resource-dust-trigger"
            controlRef={(node) => dustAnchor.set(node)}
            onPress={() => toggleSettings("dust")}
            style={{ paddingHorizontal: SPACE_1, paddingVertical: 0 }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_1 }}>
              <ProfileItemImage
                icon={() => ({ kind: "item", key: "DustOfEnlightenment", rarity: 5 })}
                testId="planner-resource-dust-icon"
                size={28}
                rarity={5}
                accessibilityLabel="启圣之尘"
              />
              <PillBadge
                testID="planner-resource-dust-budget-source"
                label={dustPillLabel()}
                tone={budgetSourceTone(resource().dustBudgetSource)}
              />
            </View>
          </Button>
          <Button
            variant="ghost"
            accessibilityLabel={`圣言解明 ${progressValue()}/6 · 节点 ${stageValue() + 1}/3`}
            expanded={settingsOpen() === "enlightenment"}
            testID="planner-resource-progress-trigger"
            controlRef={(node) => enlightenmentAnchor.set(node)}
            onPress={() => toggleSettings("enlightenment")}
            style={{ paddingHorizontal: SPACE_1, paddingVertical: 0 }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_2 }}>
              <PillBadge
                testID="planner-resource-progress-pill"
                label={`圣言解明 ${progressValue()}/6 · 节点 ${stageValue() + 1}/3`}
                tone="neutral"
              />
              <PillBadge
                testID="planner-resource-guarantee"
                label={guaranteeLabel()}
                tone={progressValue() >= 5 ? "warning" : "info"}
              />
            </View>
          </Button>
        </ProfileToolbarGroup>
        <ProfileToolbarGroup testID="planner-resource-toolbar-actions">
          <Button
            label="保存设置"
            variant="secondary"
            testID="planner-resource-save"
            onPress={saveSettings}
          />
          <Button
            label={farmOpen() ? "收起 30 天刷本对照" : "展开 30 天刷本对照"}
            variant={farmOpen() ? "secondary" : "primary"}
            expanded={farmOpen()}
            testID="planner-resource-farm-title"
            onPress={() => farmOpen.set(!farmOpen())}
          />
        </ProfileToolbarGroup>
      </ProfileToolbar>

      <Popover
        open={settingsOpen() === "elixir"}
        onOpenChange={(open) => {
          if (!open && settingsOpen() === "elixir") settingsOpen.set(null);
        }}
        anchor={elixirAnchor()}
        label="祝圣之霜预算"
        testID="planner-resource-elixir-popover"
        width={280}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <CompactField
            label="祝圣之霜预算"
            testID="planner-resource-elixir-budget-field"
            labelTestID="planner-resource-elixir-budget-label"
            style={{ width: "100%" }}
          >
            <TextInput
              testID="planner-resource-elixir-budget"
              accessibilityLabel="祝圣之霜预算"
              value={elixirDraft()}
              onChange={({ value }) => {
                elixirDraft.set(value);
                draftError.set(null);
              }}
              dense
              style={{ width: "100%" }}
            />
          </CompactField>
          <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
            {resource().elixirInventoryQuantity == null
              ? "背包未捕获"
              : `背包数量 ${resource().elixirInventoryQuantity}`}
          </Text>
        </View>
      </Popover>

      <Popover
        open={settingsOpen() === "dust"}
        onOpenChange={(open) => {
          if (!open && settingsOpen() === "dust") settingsOpen.set(null);
        }}
        anchor={dustAnchor()}
        label="启圣之尘预算"
        testID="planner-resource-dust-popover"
        width={280}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <CompactField
            label="启圣之尘预算"
            testID="planner-resource-dust-budget-field"
            labelTestID="planner-resource-dust-budget-label"
            style={{ width: "100%" }}
          >
            <TextInput
              testID="planner-resource-dust-budget"
              accessibilityLabel="启圣之尘预算"
              value={dustDraft()}
              onChange={({ value }) => {
                dustDraft.set(value);
                draftError.set(null);
              }}
              dense
              style={{ width: "100%" }}
            />
          </CompactField>
          <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
            {resource().dustInventoryQuantity == null
              ? "背包未捕获"
              : `背包数量 ${resource().dustInventoryQuantity}`}
          </Text>
        </View>
      </Popover>

      <Popover
        open={settingsOpen() === "enlightenment"}
        onOpenChange={(open) => {
          if (!open && settingsOpen() === "enlightenment") settingsOpen.set(null);
        }}
        anchor={enlightenmentAnchor()}
        label="圣言解明进度"
        testID="planner-resource-enlightenment-popover"
        width={320}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <CompactField
            label="圣言解明进度"
            testID="planner-resource-progress-field"
            labelTestID="planner-resource-progress-label"
            style={{ width: "100%" }}
          >
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_1 }}>
              <Each of={[0, 1, 2, 3, 4, 5]} key={(value) => String(value)}>
                {(value) => (
                  <FilterChip
                    testID={`planner-resource-progress-${value()}`}
                    label={`${value()}/6`}
                    selected={progressDraft() === String(value())}
                    onPress={() => progressDraft.set(String(value()))}
                  />
                )}
              </Each>
            </View>
          </CompactField>
          <CompactField
            label="保底节点"
            testID="planner-resource-stage-field"
            labelTestID="planner-resource-stage-label"
            style={{ width: "100%" }}
          >
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_1 }}>
              <Each
                of={[
                  { value: "0", label: "节点 1 · 3 次" },
                  { value: "1", label: "节点 2 · 3 次" },
                  { value: "2", label: "节点 3 · 4 次" },
                ]}
                key={(item) => item.value}
              >
                {(item) => (
                  <FilterChip
                    testID={`planner-resource-stage-${item().value}`}
                    label={item().label}
                    selected={stageDraft() === item().value}
                    onPress={() => stageDraft.set(item().value)}
                  />
                )}
              </Each>
            </View>
          </CompactField>
          <Text
            testID="planner-resource-progress-preview"
            style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}
          >
            {nextPreview()}
          </Text>
        </View>
      </Popover>
      <View
        testID="planner-resource-recommendations"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <View style={{ flex: 1, minWidth: 380, minHeight: 0 }}>
          <ProfileSectionCard
            testID="planner-resource-elixir-card"
            title="祝圣之霜定制推荐"
            titleTestID="planner-resource-elixir-title"
            actions={
              <If when={report()}>
                {(value) => (
                  <Text
                    testID="planner-resource-baseline"
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {`当前基准 ${value().baselineScore.toFixed(1)} 分`}
                  </Text>
                )}
              </If>
            }
            gap={SPACE_3}
          >
            <If
              when={report() !== null}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>{"正在计算祝圣之霜推荐…"}</Text>
              }
            >
              <If
                when={hasElixirRows()}
                else={
                  <Text
                    testID="planner-resource-elixir-empty"
                    style={{ fontSize: BODY, color: p().mutedInk }}
                  >
                    当前库存下没有可提升的定制方案
                  </Text>
                }
              >
                <DataTable
                  label="祝圣之霜定制推荐"
                  testID="planner-resource-elixir-list"
                  columns={elixirColumns()}
                  rows={report()?.elixir.rows ?? []}
                  rowKey={(row) => row.slot}
                  rowTestID={(row) => row.testId}
                />
              </If>
            </If>
          </ProfileSectionCard>
        </View>

        <View style={{ flex: 1, minWidth: 380, minHeight: 0 }}>
          <ProfileSectionCard
            testID="planner-resource-dust-card"
            title="启圣之尘重塑推荐"
            titleTestID="planner-resource-dust-title"
            actions={
              <SwitchRow
                label="仅看初始四词条"
                checked={onlyInitialFour()}
                compact
                testID="planner-resource-initial-four"
                onChange={changeOnlyInitialFour}
              />
            }
            gap={SPACE_3}
          >
            <If
              when={report() !== null}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>{"正在计算启圣之尘推荐…"}</Text>
              }
            >
              <If
                when={hasDustRows()}
                else={
                  <Text
                    testID="planner-resource-dust-empty"
                    style={{ fontSize: BODY, color: p().mutedInk }}
                  >
                    当前库存下没有可提升的重塑方案
                  </Text>
                }
              >
                <DataTable
                  label="启圣之尘重塑推荐"
                  testID="planner-resource-dust-list"
                  columns={dustColumns()}
                  rows={report()?.dust.rows ?? []}
                  rowKey={(row) => row.testId}
                  rowTestID={(row) => row.testId}
                />
              </If>
            </If>
          </ProfileSectionCard>
        </View>
      </View>
      <If when={farmOpen()}>
        <ProfileSectionCard
          testID="planner-resource-farm-card"
          title={`长期刷本对照（${
            daysDraft().trim().length > 0 ? daysDraft().trim() : "0"
          } 天 · 日均 ${
            dailyResinDraft().trim().length > 0 ? dailyResinDraft().trim() : "0"
          } 树脂 · ${estimatedRuns()} 次结算）`}
          titleTestID="planner-resource-farm-heading"
          actions={
            <If when={farmSummary()}>
              {(summary) => (
                <Text
                  testID="planner-resource-farm-summary"
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {summary() ?? ""}
                </Text>
              )}
            </If>
          }
          gap={SPACE_3}
        >
        <View
          testID="planner-resource-farm-content"
          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
        >
        <View
          testID="planner-resource-farm-controls"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "flex-end",
            gap: SPACE_3,
          }}
        >
          <CompactField
            label="刷取天数"
            testID="planner-resource-farm-days-field"
            labelTestID="planner-resource-farm-days-label"
          >
            <TextInput
              testID="planner-resource-farm-days"
              accessibilityLabel="刷取天数"
              value={daysDraft()}
              onChange={({ value }) => {
                daysDraft.set(value);
                draftError.set(null);
              }}
              dense
              style={{ width: 96 }}
            />
          </CompactField>
          <CompactField
            label="日均树脂"
            testID="planner-resource-farm-resin-field"
            labelTestID="planner-resource-farm-resin-label"
          >
            <TextInput
              testID="planner-resource-farm-resin"
              accessibilityLabel="日均树脂"
              value={dailyResinDraft()}
              onChange={({ value }) => {
                dailyResinDraft.set(value);
                draftError.set(null);
              }}
              dense
              style={{ width: 96 }}
            />
          </CompactField>
          <Text
            testID="planner-resource-farm-runs"
            style={{
              fontSize: META,
              color: p().mutedInk,
              paddingBottom: SPACE_2,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`预计 ${estimatedRuns()} 次秘境结算`}
          </Text>
          <Button
            label={running() ? "正在计算长期刷本对照…" : "开始长期刷本对照"}
            variant="primary"
            disabled={running()}
            testID="planner-resource-farm-start"
            onPress={startLongRun}
          />
          <If when={running()}>
            <Button
              label={cancelling() ? "正在取消" : "取消"}
              variant="secondary"
              testID="planner-resource-farm-cancel"
              onPress={cancelLongRun}
            />
          </If>
        </View>

        <If when={running()}>
          <View
            testID="planner-resource-farm-progress-wrap"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <ProgressBar
              testID="planner-resource-farm-progress"
              value={progress()}
              label="长期刷本对照进度"
            />
            <Text
              testID="planner-resource-farm-progress-text"
              style={{ fontSize: BODY, color: p().bodyInk, fontVariant: ["tabular-nums"] }}
            >
              {`长期刷本对照 ${Math.round(progress() * 100)}%`}
            </Text>
          </View>
        </If>

        <If when={longRun().error}>
          {(message) => (
            <AlertBanner
              testID="planner-resource-farm-error"
              tone="danger"
              message={message() ?? ""}
            />
          )}
        </If>

        <If when={farmResult()}>
          {(result) => (
            <View
              testID="planner-resource-farm-result-wrap"
              style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
            >
              <If
                when={result().cancelled}
                else={
                  <View
                    testID="planner-resource-farm-result"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                  >
                    <View
                      testID="planner-resource-farm-natural"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        display: "grid",
                        gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))",
                        gap: SPACE_3,
                      }}
                    >
                      <PropertyRow
                        variant="compact"
                        layout="stacked"
                        label="自然刷本期望提升"
                        value={signedGain(result().natural.expectedGain)}
                        valueTestID="planner-resource-farm-natural-gain"
                      />
                      <PropertyRow
                        variant="compact"
                        layout="stacked"
                        label="提升概率"
                        value={percent(result().natural.improvementProbability)}
                        valueTestID="planner-resource-farm-natural-probability"
                      />
                      <PropertyRow
                        variant="compact"
                        layout="stacked"
                        label="刷取周期"
                        value={`${result().days} 天 · ${result().runs} 次结算`}
                        valueTestID="planner-resource-farm-natural-cycle"
                      />
                      <PropertyRow
                        variant="compact"
                        layout="stacked"
                        label="平均掉落"
                        value={`${result().meanDropsPerTrial.toFixed(2)} 件`}
                        valueTestID="planner-resource-farm-natural-drops"
                      />
                    </View>

                    <ProfileNestedCard testID="planner-resource-farm-slots" gap={SPACE_2}>
                      <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
                        单部位刷取诊断
                      </Text>
                      <Text style={{ fontSize: META, color: p().mutedInk }}>
                        各部位独立统计，不相加
                      </Text>
                      <Each of={result().slotDiagnostics} key={(item) => item.slot}>
                        {(item) => (
                          <View
                            testID={`planner-resource-farm-slot-${item().slot}`}
                            style={{
                              width: "100%",
                              minWidth: 0,
                              flexDirection: "row",
                              flexWrap: "wrap",
                              alignItems: "center",
                              gap: SPACE_2,
                            }}
                          >
                            <ProfileIcon
                              icon={() => ({
                                kind: "artifact",
                                setKey: "",
                                slot: item().slot,
                                rarity: 5,
                              })}
                              testId={`planner-resource-farm-slot-${item().slot}-icon`}
                              size={28}
                              artifact
                              accessibilityLabel={item().label}
                            />
                            <View style={{ width: 56, flexShrink: 0 }}>
                              <Text style={{ fontSize: META, color: p().mutedInk }}>
                                {item().label}
                              </Text>
                            </View>
                            <Text
                              testID={`planner-resource-farm-slot-${item().slot}-probability`}
                              style={{
                                flex: 1,
                                minWidth: 160,
                                fontSize: BODY,
                                color: p().bodyInk,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {`改善整套概率 ${percent(item().improvementProbability)}`}
                            </Text>
                            <Text
                              testID={`planner-resource-farm-slot-${item().slot}-gain`}
                              style={{
                                fontSize: META,
                                color: p().mutedInk,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {`期望提升 ${signedGain(item().expectedGain)}`}
                            </Text>
                          </View>
                        )}
                      </Each>
                    </ProfileNestedCard>

                    <ProfileNestedCard testID="planner-resource-farm-comparisons" gap={SPACE_2}>
                      <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
                        立刻使用与刷本后使用
                      </Text>
                      <Each of={result().comparisons} key={(item) => item.resource}>
                        {(item, index) => (
                          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                            <If when={index() > 0}>
                              <Hairline />
                            </If>
                            <View
                              testID={`planner-resource-farm-compare-${item().resource}`}
                              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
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
                                <ProfileItemImage
                                  icon={() => ({
                                    kind: "item",
                                    key:
                                      item().resource === "elixir"
                                        ? "SanctifyingElixir"
                                        : "DustOfEnlightenment",
                                    rarity: 5,
                                  })}
                                  testId={`planner-resource-farm-compare-${item().resource}-icon`}
                                  size={28}
                                  rarity={5}
                                  accessibilityLabel={item().resourceLabel}
                                />
                                <ProfileIcon
                                  icon={() => ({
                                    kind: "artifact",
                                    setKey: item().setKey ?? "",
                                    slot: item().slot,
                                    rarity: 5,
                                  })}
                                  testId={`planner-resource-farm-compare-${item().resource}-slot-icon`}
                                  size={28}
                                  artifact
                                  accessibilityLabel={item().slotLabel}
                                />
                                <Text
                                  style={{
                                    flex: 1,
                                    minWidth: 120,
                                    fontSize: BODY,
                                    fontWeight: "500",
                                    color: p().ink,
                                  }}
                                >
                                  {`${item().resourceLabel} · ${item().slotLabel} · ${item().lockedSubstatsLabel}`}
                                </Text>
                              </View>
                              <View
                                style={{
                                  width: "100%",
                                  minWidth: 0,
                                  display: "grid",
                                  gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
                                  gap: SPACE_3,
                                }}
                              >
                                <PropertyRow
                                  variant="compact"
                                  layout="stacked"
                                  label="立刻使用"
                                  value={`期望 ${signedGain(item().immediateExpectedGain)} · 概率 ${percent(item().immediateProbability)}`}
                                  valueTestID={`planner-resource-farm-compare-${item().resource}-immediate`}
                                />
                                <PropertyRow
                                  variant="compact"
                                  layout="stacked"
                                  label={`刷 ${result().days} 天后使用`}
                                  value={`期望 ${signedGain(item().afterExpectedGain)} · 概率 ${percent(item().afterProbability)}`}
                                  valueTestID={`planner-resource-farm-compare-${item().resource}-after`}
                                />
                                <PropertyRow
                                  variant="compact"
                                  layout="stacked"
                                  label="先刷后用合计"
                                  value={signedGain(item().combinedExpectedGain)}
                                  valueTestID={`planner-resource-farm-compare-${item().resource}-combined`}
                                />
                              </View>
                            </View>
                          </View>
                        )}
                      </Each>
                    </ProfileNestedCard>
                  </View>
                }
              >
                <AlertBanner
                  testID="planner-resource-farm-cancelled"
                  tone="warning"
                  message="已取消长期刷本对照"
                />
              </If>
            </View>
          )}
        </If>
        </View>
        </ProfileSectionCard>
      </If>
        </>
      </If>
    </View>
  );
}
