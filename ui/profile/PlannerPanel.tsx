//! Artifact build-target planning, multi-demand optimization and completion gaps.

import { Text, View, effect, signal, untracked, type ViewRef } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  CompactField,
  ConfirmDialog,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  InlineField,
  NoticeBanner,
  PillBadge,
  ProgressBar,
  PropertyRow,
  SegmentedControl,
  SelectControl,
  SwitchRow,
  TextInput,
  ToolbarCard,
  ToolbarGroup,
} from "../design/components";
import {
  PROFILE_PLANNER_ALLOCATION_WIDTH,
  PROFILE_PLANNER_EQUIPMENT_WIDTH,
  PROFILE_PLANNER_OBJECTIVE_WIDTH,
  PROFILE_PLANNER_SCENARIO_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import {
  ProfileIcon,
  ProfileNestedCard,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import { ResourcePanel } from "./ResourcePanel";
import { NativePlanner } from "genshin-go/native";
import type { PlannerSetKind } from "./types";
import type { PlannerCharacterResult, PlannerMainStatSlotOption, PlannerResult, PlannerScenario, PlannerSnapshot, PlannerTarget, PlannerUpdateTargetRequest, ProfileSnapshot } from "genshin-go/native";

interface PlannerPanelProps {
  snapshot: () => ProfileSnapshot;
  apply: (next: ProfileSnapshot) => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  active?: () => boolean;
  onNavigate: (page: PageKey) => void;
  section: () => "wear" | "optimize" | "resource";
  onSectionChange?: (next: "wear" | "optimize" | "resource") => void;
}

interface TargetDraft {
  targetId: string;
  characterKey: string;
  characterName: string;
  purpose: string;
  purposeLabel: string;
  priority: number;
  enabled: boolean;
  setKind: PlannerSetKind;
  setPrimary: string;
  setSecondary: string;
  mainWeights: Record<string, number>;
  substats: Record<string, string>;
  critRateCap: string;
  energyRechargeMin: string;
}

function mainWeightKey(slot: string, stat: string): string {
  return `${slot}:${stat}`;
}

function numberField(value: number | null): string {
  return value == null ? "" : String(value);
}

function signed(value: number): string {
  return `${value > 0 ? "+" : ""}${value.toFixed(1)}`;
}

function targetSummary(target: PlannerTarget): string {
  const parts = [target.setLabel];
  if (target.critRateCap != null) parts.push(`暴击率上限 ${target.critRateCap}`);
  if (target.energyRechargeMin != null) parts.push(`元素充能下限 ${target.energyRechargeMin}`);
  return parts.join(" · ");
}

function draftFromTarget(target: PlannerTarget): TargetDraft {
  const mainWeights: Record<string, number> = {};
  for (const weight of target.mainStatWeights) {
    mainWeights[mainWeightKey(weight.slot, weight.stat)] = weight.weight;
  }
  const substats: Record<string, string> = {};
  for (const weight of target.substatWeights) {
    substats[weight.key] = String(weight.weight);
  }
  return {
    targetId: target.targetId,
    characterKey: target.characterKey,
    characterName: target.characterName,
    purpose: target.purpose,
    purposeLabel: target.purposeLabel,
    priority: target.priority,
    enabled: target.enabled,
    setKind: target.setKind,
    setPrimary: target.setPrimary ?? "",
    setSecondary: target.setSecondary ?? "",
    mainWeights,
    substats,
    critRateCap: numberField(target.critRateCap ?? null),
    energyRechargeMin: numberField(target.energyRechargeMin ?? null),
  };
}

export function PlannerPanel(props: PlannerPanelProps) {
  const planner = () => props.snapshot().planner;
  const section = () => props.section();
  const pageActive = () => props.active?.() ?? true;
  const editingId = signal<string | null>(null);
  const draft = signal<TargetDraft | null>(null);
  const editorError = signal<string | null>(null);
  const deletingTarget = signal<PlannerTarget | null>(null);
  const configOpen = signal(true);
  const selectedScenario = signal("");
  const equipment = signal("protected");
  const allocation = signal("priority");
  const objective = signal("weightedRolls");
  const computing = signal(false);
  const cancelling = signal(false);
  const editingScenario = signal<string | null>(null);
  const scenarioName = signal("");
  const scenarioEquipment = signal("protected");
  const scenarioAllocation = signal("priority");
  const scenarioError = signal<string | null>(null);
  const lastSaveTarget = signal<string | null>(null);
  const saveTriggers: Record<string, ViewRef | null> = {};
  let activeUid = "";
  let scenarioSignature = "__initial__";
  let runToken = 0;

  effect(() => {
    if (!pageActive()) return;
    const current = planner();
    const uid = current.uid ?? "";
    const signature = `${uid}|${current.scenarios
      .map((scenario) => `${scenario.scenarioId}:${scenario.equipment}:${scenario.allocation}`)
      .join(",")}`;
    if (signature === scenarioSignature) return;
    scenarioSignature = signature;
    const uidChanged = uid !== activeUid;
    activeUid = uid;
    untracked(() => {
      if (uidChanged) {
        runToken += 1;
        computing.set(false);
        cancelling.set(false);
        editingId.set(null);
        draft.set(null);
        editorError.set(null);
        deletingTarget.set(null);
        editingScenario.set(null);
        scenarioError.set(null);
        configOpen.set(true);
        objective.set(current.meta.objectiveOptions[0]?.value ?? "weightedRolls");
      }
      const ids = current.scenarios.map((scenario) => scenario.scenarioId);
      let selected = selectedScenario();
      if (!ids.includes(selected)) selected = ids[0] ?? "";
      selectedScenario.set(selected);
      const scenario = current.scenarios.find((item) => item.scenarioId === selected);
      if (uidChanged || scenario) {
        equipment.set(scenario?.equipment ?? "protected");
        allocation.set(scenario?.allocation ?? "priority");
      }
      if (uidChanged) {
        scenarioEquipment.set("protected");
        scenarioAllocation.set("priority");
      }
    });
  });

  const targets = () => planner().targets;
  const scenarios = () => planner().scenarios;
  const meta = () => planner().meta;
  const enabledTargetCount = () => targets().filter((target) => target.enabled).length;
  const result = () => (computing() ? null : planner().result);

  const applySnapshot = (snap: ProfileSnapshot) => {
    props.apply(snap);
  };

  const runAction = (action: Promise<ProfileSnapshot>) => {
    action.then(applySnapshot).catch(() => {});
  };

  const startRun = () => {
    if (computing()) return;
    const current = planner();
    if (current.state !== "ready" || enabledTargetCount() === 0) return;
    configOpen.set(false);
    computing.set(true);
    cancelling.set(false);
    const token = ++runToken;
    NativePlanner.run({
      selectedScenarioId: selectedScenario() || null,
      equipment: equipment(),
      allocation: allocation(),
      objective: objective(),
    })
      .then((snap) => {
        if (token !== runToken) return;
        computing.set(false);
        cancelling.set(false);
        props.apply(snap);
      })
      .catch(() => {
        if (token !== runToken) return;
        computing.set(false);
        cancelling.set(false);
      });
  };

  const cancelRun = () => {
    if (!computing() || cancelling()) return;
    cancelling.set(true);
    void NativePlanner.cancel().catch(() => {});
  };

  const chooseScenario = (value: string) => {
    selectedScenario.set(value);
    const scenario = scenarios().find((item) => item.scenarioId === value);
    if (scenario) {
      equipment.set(scenario.equipment);
      allocation.set(scenario.allocation);
    }
  };

  const openEditor = (target: PlannerTarget) => {
    editingId.set(target.targetId);
    draft.set(draftFromTarget(target));
    editorError.set(null);
  };

  const closeEditor = () => {
    editingId.set(null);
    draft.set(null);
    editorError.set(null);
  };

  const patchDraft = (patch: Partial<TargetDraft>) => {
    const current = draft();
    if (!current) return;
    draft.set({ ...current, ...patch });
    editorError.set(null);
  };

  const addTarget = (identity: string) => {
    runAction(NativePlanner.addTarget({ identity: identity }));
  };

  const toggleTarget = (target: PlannerTarget, enabled: boolean) => {
    runAction(NativePlanner.setTargetEnabled({ targetId: target.targetId, enabled: enabled }));
  };

  const moveTarget = (target: PlannerTarget, direction: "up" | "down") => {
    runAction(NativePlanner.moveTarget({ targetId: target.targetId, direction: direction }));
  };

  const confirmDeleteTarget = () => {
    const target = deletingTarget();
    if (!target) return;
    deletingTarget.set(null);
    if (editingId() === target.targetId) closeEditor();
    runAction(NativePlanner.deleteTarget({ targetId: target.targetId }));
  };

  const changeSetKind = (kind: PlannerSetKind) => {
    const current = draft();
    if (!current) return;
    const options = meta().setOptions;
    const patch: Partial<TargetDraft> = { setKind: kind };
    if (kind !== "any") {
      patch.setPrimary = current.setPrimary || options[0]?.value || "";
      if (kind === "twoPlusTwo") {
        patch.setSecondary =
          current.setSecondary && current.setSecondary !== patch.setPrimary
            ? current.setSecondary
            : options.find((option) => option.value !== patch.setPrimary)?.value || "";
      }
    }
    patchDraft(patch);
  };

  const toggleMainStat = (slot: string, stat: string) => {
    const current = draft();
    if (!current) return;
    const key = mainWeightKey(slot, stat);
    const next = { ...current.mainWeights };
    if ((next[key] ?? 0) > 0) delete next[key];
    else next[key] = 100;
    patchDraft({ mainWeights: next });
  };

  const saveTarget = () => {
    const current = draft();
    if (!current) return;
    let primary = current.setPrimary;
    let secondary = current.setSecondary;
    if (current.setKind === "fourPiece" && !primary) {
      editorError.set("请选择四件套套装");
      return;
    }
    if (current.setKind === "twoPlusTwo") {
      if (!primary || !secondary) {
        editorError.set("请选择两个不同的套装");
        return;
      }
      if (primary === secondary) {
        editorError.set("请选择两个不同的套装");
        return;
      }
    }
    const mainStatWeights: { slot: string; stat: string; weight: number }[] = [];
    for (const slotOption of meta().mainStatOptions) {
      let accepted = 0;
      for (const statOption of slotOption.options) {
        const weight = current.mainWeights[mainWeightKey(slotOption.slot, statOption.value)] ?? 0;
        if (weight > 0) {
          accepted += 1;
          mainStatWeights.push({
            slot: slotOption.slot,
            stat: statOption.value,
            weight,
          });
        }
      }
      if (accepted === 0) {
        editorError.set(`${slotOption.slotLabel}至少接受一个主词条`);
        return;
      }
    }
    const substatWeights: { key: string; weight: number }[] = [];
    let positiveSubstats = 0;
    for (const option of meta().substatOptions) {
      const raw = (current.substats[option.value] ?? "").trim();
      const value = raw.length === 0 ? 0 : Number(raw);
      if (!Number.isInteger(value) || value < 0 || value > 100) {
        editorError.set(`${option.label}权重需为 0 到 100 的整数`);
        return;
      }
      if (value > 0) positiveSubstats += 1;
      substatWeights.push({ key: option.value, weight: value });
    }
    if (positiveSubstats === 0) {
      editorError.set("至少需要一个大于 0 的副词条权重");
      return;
    }
    let critRateCap: number | null = null;
    if (current.critRateCap.trim().length > 0) {
      const value = Number(current.critRateCap.trim());
      if (!Number.isFinite(value) || value < 0 || value > 100) {
        editorError.set("暴击率上限需为 0 到 100 的数值");
        return;
      }
      critRateCap = value;
    }
    let energyRechargeMin: number | null = null;
    if (current.energyRechargeMin.trim().length > 0) {
      const value = Number(current.energyRechargeMin.trim());
      if (!Number.isFinite(value) || value < 0) {
        editorError.set("元素充能下限不能小于 0");
        return;
      }
      energyRechargeMin = value;
    }
    editTarget({
      targetId: current.targetId,
      enabled: current.enabled,
      setKind: current.setKind,
      setPrimary: primary || null,
      setSecondary: secondary || null,
      mainStatWeights,
      substatWeights,
      critRateCap,
      energyRechargeMin,
    });
  };

  const editTarget = (request: PlannerUpdateTargetRequest) => {
    NativePlanner.updateTarget(request)
      .then((snap) => {
        const notice = snap.planner.notice;
        props.apply(snap);
        if (!notice || notice.tone !== "danger") closeEditor();
      })
      .catch(() => {});
  };

  const openNewScenario = () => {
    editingScenario.set("new");
    scenarioName.set("");
    scenarioEquipment.set("protected");
    scenarioAllocation.set("priority");
    scenarioError.set(null);
  };

  const openEditScenario = (scenario: PlannerScenario) => {
    editingScenario.set(scenario.scenarioId);
    scenarioName.set(scenario.name);
    scenarioEquipment.set(scenario.equipment);
    scenarioAllocation.set(scenario.allocation);
    scenarioError.set(null);
  };

  const closeScenarioEditor = () => {
    editingScenario.set(null);
    scenarioError.set(null);
  };

  const saveScenario = () => {
    const name = scenarioName().trim();
    if (name.length === 0) {
      scenarioError.set("请输入场景名称");
      return;
    }
    const editing = editingScenario();
    if (!editing) return;
    const action =
      editing === "new"
        ? NativePlanner.addScenario({
            name,
            equipment: scenarioEquipment(),
            allocation: scenarioAllocation(),
          })
        : NativePlanner.updateScenario({
            scenarioId: editing,
            name,
            equipment: scenarioEquipment(),
            allocation: scenarioAllocation(),
          });
    action
      .then((snap) => {
        const notice = snap.planner.notice;
        props.apply(snap);
        if (notice && notice.tone === "danger") {
          scenarioError.set(notice.message);
        } else {
          editingScenario.set(null);
          scenarioError.set(null);
        }
      })
      .catch(() => {});
  };

  const savePreset = (targetId: string) => {
    lastSaveTarget.set(targetId);
    runAction(NativePlanner.savePreset({ targetId: targetId }));
  };

  const restoreSaveFocus = () => {
    const targetId = lastSaveTarget();
    if (!targetId) return;
    saveTriggers[targetId]?.focus();
  };

  const saveConfirm = () => planner().saveConfirm;

  return (
    <View
      testID="profile-planner-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <NoticeBanner testID="planner-notice" notice={planner().notice} />
      <If when={planner().error}>
        {(error) => <AlertBanner testID="planner-error" tone="danger" message={error() ?? ""} />}
      </If>

      <If when={planner().state === "noUid"}>
        <EmptyState
          testID="planner-empty-uid"
          title="尚未选择游戏 UID"
          action={
            <Button
              testID="planner-empty-uid-cta"
              label="前往账号管理"
              variant="primary"
              onPress={() => props.onNavigate("account")}
            />
          }
        />
      </If>

      <View
        testID="planner-optimize-toolbar-wrap"
        style={{
          width: "100%",
          minWidth: 0,
          display:
            section() === "optimize" &&
            planner().state !== "noUid" &&
            planner().state !== "noSnapshot"
              ? "flex"
              : "none",
          flexDirection: "column",
          gap: SPACE_3,
        }}
      >
        <ToolbarCard testID="planner-toolbar">
          <ToolbarGroup testID="planner-toolbar-fields">
            <InlineField
              label="使用场景"
              testID="planner-optimize-scenario-field"
              labelTestID="planner-optimize-scenario-label"
            >
              <SelectControl
                label="使用场景"
                testID="planner-optimize-scenario"
                size="sm"
                value={selectedScenario()}
                options={[
                  { value: "", label: "不指定场景" },
                  ...scenarios().map((scenario) => ({
                    value: scenario.scenarioId,
                    label: scenario.name,
                  })),
                ]}
                onChange={chooseScenario}
                style={{ width: PROFILE_PLANNER_SCENARIO_WIDTH }}
                menuWidth={240}
              />
            </InlineField>
            <InlineField
              label="借装策略"
              testID="planner-optimize-equipment-field"
              labelTestID="planner-optimize-equipment-label"
            >
              <SelectControl
                label="借装策略"
                testID="planner-optimize-equipment"
                size="sm"
                value={equipment()}
                options={meta().equipmentOptions}
                onChange={(value) => equipment.set(value)}
                style={{ width: PROFILE_PLANNER_EQUIPMENT_WIDTH }}
                menuWidth={240}
              />
            </InlineField>
            <InlineField
              label="分配策略"
              testID="planner-optimize-allocation-field"
              labelTestID="planner-optimize-allocation-label"
            >
              <SelectControl
                label="分配策略"
                testID="planner-optimize-allocation"
                size="sm"
                value={allocation()}
                options={meta().allocationOptions}
                onChange={(value) => allocation.set(value)}
                style={{ width: PROFILE_PLANNER_ALLOCATION_WIDTH }}
                menuWidth={220}
              />
            </InlineField>
            <InlineField
              label="评分口径"
              testID="planner-optimize-objective-field"
              labelTestID="planner-optimize-objective-label"
            >
              <SelectControl
                label="评分口径"
                testID="planner-optimize-objective"
                size="sm"
                value={objective()}
                options={meta().objectiveOptions}
                onChange={(value) => objective.set(value)}
                style={{ width: PROFILE_PLANNER_OBJECTIVE_WIDTH }}
                menuWidth={220}
              />
            </InlineField>
          </ToolbarGroup>
          <ToolbarGroup testID="planner-optimize-actions" align="end">
            <Button
              label={`配置目标（${targets().length}）`}
              variant="secondary"
              size="sm"
              expanded={configOpen()}
              testID="planner-config-toggle"
              onPress={() => configOpen.set(!configOpen())}
            />
            <Button
              label="开始配装优化"
              variant="primary"
              size="sm"
              disabled={
                computing() ||
                planner().state !== "ready" ||
                enabledTargetCount() === 0
              }
              testID="planner-compute"
              onPress={startRun}
            />
            <If when={computing()}>
              <Button
                label={cancelling() ? "正在取消" : "取消计算"}
                variant="secondary"
                size="sm"
                testID="planner-cancel"
                onPress={cancelRun}
              />
            </If>
            <If when={!computing() && enabledTargetCount() === 0 && planner().state === "ready"}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                请先启用至少一个配装目标
              </Text>
            </If>
            <If when={computing()}>
              <Text
                testID="planner-computing"
                style={{ fontSize: BODY, color: p().bodyInk }}
              >
                正在计算配装方案…
              </Text>
            </If>
          </ToolbarGroup>
        </ToolbarCard>
      </View>

      <View
        testID="planner-targets-section"
        style={{
          width: "100%",
          minWidth: 0,
          display:
            section() === "optimize" && planner().state !== "noUid" && configOpen()
              ? "flex"
              : "none",
          flexDirection: "column",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "flex-start",
            gap: SPACE_3,
          }}
        >
          <View style={{ flex: 2, minWidth: 360, minHeight: 0 }}>
            <ProfileSectionCard
              testID="planner-target-list-card"
              title="配装目标"
              titleTestID="planner-target-list-title"
              gap={SPACE_3}
            >
              <If
                when={targets().length > 0}
                else={
                  <Text
                    testID="planner-target-empty"
                    style={{ fontSize: BODY, color: p().mutedInk }}
                  >
                    尚未配置配装目标
                  </Text>
                }
              >
                <View
                  testID="planner-target-list"
                  style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                >
                  <Each of={targets()} key={(target) => target.targetId}>
                    {(target, index) => (
                      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                        <If when={index() > 0}>
                          <Hairline />
                        </If>
                        <View
                          testID={`${target().testId}-row`}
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
                            icon={() => target().icon}
                            testId={`${target().testId}-icon`}
                            size={40}
                            accessibilityLabel={iconLabel(target().characterName, target().icon)}
                          />
                          <View style={{ flex: 1, minWidth: 200, gap: SPACE_1 }}>
                            <Text
                              testID={`${target().testId}-name`}
                              style={{
                                fontSize: CONTROL,
                                fontWeight: "500",
                                color: p().ink,
                              }}
                            >
                              {`${index() + 1}. ${target().characterName} · ${target().purposeLabel}`}
                            </Text>
                            <Text
                              testID={`${target().testId}-summary`}
                              style={{
                                fontSize: META,
                                color: p().mutedInk,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {targetSummary(target())}
                            </Text>
                          </View>
                          <SwitchRow
                            label="启用"
                            checked={target().enabled}
                            compact
                            testID={`${target().testId}-enabled`}
                            onChange={(checked) => toggleTarget(target(), checked)}
                          />
                          <Button
                            label="上移"
                            variant="secondary"
                            disabled={index() === 0}
                            testID={`${target().testId}-up`}
                            onPress={() => moveTarget(target(), "up")}
                          />
                          <Button
                            label="下移"
                            variant="secondary"
                            disabled={index() === targets().length - 1}
                            testID={`${target().testId}-down`}
                            onPress={() => moveTarget(target(), "down")}
                          />
                          <Button
                            label="编辑"
                            variant="secondary"
                            testID={`${target().testId}-edit`}
                            onPress={() => openEditor(target())}
                          />
                          <Button
                            label="删除"
                            variant="dangerQuiet"
                            testID={`${target().testId}-delete`}
                            onPress={() => deletingTarget.set(target())}
                          />
                        </View>
                      </View>
                    )}
                  </Each>
                </View>
              </If>
            </ProfileSectionCard>
          </View>

          <View style={{ flex: 1, minWidth: 280, minHeight: 0 }}>
            <ProfileSectionCard
              testID="planner-add-target-card"
              title="添加角色目标"
              titleTestID="planner-add-target-title"
              gap={SPACE_2}
            >
              <If
                when={planner().roster.length > 0}
                else={
                  <Text
                    testID="planner-roster-empty"
                    style={{ fontSize: BODY, color: p().mutedInk }}
                  >
                    {planner().hasRoster ? "已拥有角色均已配置配装目标" : "已拥有角色尚未同步"}
                  </Text>
                }
              >
                <View
                  testID="planner-roster-list"
                  style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                >
                  <Each of={planner().roster} key={(item) => item.identity}>
                    {(item) => (
                      <View
                        testID={`planner-roster-row-${item().identity}`}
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
                          icon={() => item().icon}
                          testId={`planner-roster-icon-${item().identity}`}
                          size={36}
                          accessibilityLabel={iconLabel(item().name, item().icon)}
                        />
                        <View style={{ flex: 1, minWidth: 80 }}>
                          <Text
                            style={{
                              fontSize: CONTROL,
                              fontWeight: "500",
                              color: p().ink,
                            }}
                          >
                            {item().name}
                          </Text>
                        </View>
                        <Button
                          label="添加目标"
                          variant="secondary"
                          testID={item().testId}
                          onPress={() => addTarget(item().identity)}
                        />
                      </View>
                    )}
                  </Each>
                </View>
              </If>
            </ProfileSectionCard>
          </View>
        </View>

        <If when={draft()}>
          {(current) => (
            <ProfileSectionCard
              testID="planner-target-editor"
              title={`编辑配装目标：${current().characterName} · ${current().purposeLabel}`}
              titleTestID="planner-target-editor-title"
              gap={SPACE_3}
            >
              <View
                testID="planner-target-editor-fields"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
                  gap: SPACE_3,
                }}
              >
                <FormRow label="套装条件" labelTestID="planner-edit-set-kind-label">
                  <SelectControl
                    label="套装条件"
                    testID="planner-edit-set-kind"
                    value={current().setKind}
                    options={[
                      { value: "any", label: "散件" },
                      { value: "fourPiece", label: "4 件套" },
                      { value: "twoPlusTwo", label: "2+2" },
                    ]}
                    onChange={(value) => changeSetKind(value as PlannerSetKind)}
                    style={{ width: 180, maxWidth: "100%" }}
                  />
                </FormRow>
                <If when={current().setKind === "fourPiece"}>
                  <FormRow label="主套装" labelTestID="planner-edit-set-primary-label">
                    <SelectControl
                      label="主套装"
                      testID="planner-edit-set-primary"
                      value={current().setPrimary}
                      options={meta().setOptions}
                      onChange={(value) => patchDraft({ setPrimary: value })}
                      style={{ width: 220, maxWidth: "100%" }}
                      menuWidth={240}
                    />
                  </FormRow>
                </If>
                <If when={current().setKind === "twoPlusTwo"}>
                  <>
                    <FormRow label="第一套装" labelTestID="planner-edit-set-primary-label">
                      <SelectControl
                        label="第一套装"
                        testID="planner-edit-set-primary"
                        value={current().setPrimary}
                        options={meta().setOptions}
                        onChange={(value) => patchDraft({ setPrimary: value })}
                        style={{ width: 220, maxWidth: "100%" }}
                        menuWidth={240}
                      />
                    </FormRow>
                    <FormRow label="第二套装" labelTestID="planner-edit-set-secondary-label">
                      <SelectControl
                        label="第二套装"
                        testID="planner-edit-set-secondary"
                        value={current().setSecondary}
                        options={meta().setOptions}
                        onChange={(value) => patchDraft({ setSecondary: value })}
                        style={{ width: 220, maxWidth: "100%" }}
                        menuWidth={240}
                      />
                    </FormRow>
                  </>
                </If>
                <CompactField
                  label="暴击率上限"
                  testID="planner-edit-crit-field"
                  labelTestID="planner-edit-crit-label"
                >
                  <TextInput
                    testID="planner-edit-crit"
                    accessibilityLabel="暴击率上限"
                    placeholder="100"
                    value={current().critRateCap}
                    onChange={({ value }) => patchDraft({ critRateCap: value })}
                    dense
                    style={{ width: 120 }}
                  />
                </CompactField>
                <CompactField
                  label="元素充能下限"
                  testID="planner-edit-energy-field"
                  labelTestID="planner-edit-energy-label"
                >
                  <TextInput
                    testID="planner-edit-energy"
                    accessibilityLabel="元素充能下限"
                    placeholder="70"
                    value={current().energyRechargeMin}
                    onChange={({ value }) => patchDraft({ energyRechargeMin: value })}
                    dense
                    style={{ width: 120 }}
                  />
                </CompactField>
              </View>

              <ProfileNestedCard testID="planner-edit-main-cards" gap={SPACE_3}>
                <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
                  部位接受主词条
                </Text>
                <View
                  testID="planner-edit-main-grid"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
                    gap: SPACE_3,
                  }}
                >
                  <Each of={meta().mainStatOptions} key={(slot) => slot.slot}>
                    {(slotOption: () => PlannerMainStatSlotOption) => (
                      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                        <Text
                          style={{
                            fontSize: META,
                            color: p().mutedInk,
                          }}
                        >
                          {slotOption().slotLabel}
                        </Text>
                        <View
                          style={{
                            width: "100%",
                            minWidth: 0,
                            flexDirection: "row",
                            flexWrap: "wrap",
                            gap: SPACE_1,
                          }}
                        >
                          <Each of={slotOption().options} key={(option) => option.value}>
                            {(option) => (
                              <FilterChip
                                testID={`planner-edit-main-${slotOption().slot}-${option().value}`}
                                label={`${option().label}${
                                  (current().mainWeights[
                                    mainWeightKey(slotOption().slot, option().value)
                                  ] ?? 0) > 0 &&
                                  (current().mainWeights[
                                    mainWeightKey(slotOption().slot, option().value)
                                  ] ?? 100) !== 100
                                    ? ` ${
                                        current().mainWeights[
                                          mainWeightKey(slotOption().slot, option().value)
                                        ]
                                      }`
                                    : ""
                                }`}
                                selected={
                                  (current().mainWeights[
                                    mainWeightKey(slotOption().slot, option().value)
                                  ] ?? 0) > 0
                                }
                                onPress={() => toggleMainStat(slotOption().slot, option().value)}
                              />
                            )}
                          </Each>
                        </View>
                      </View>
                    )}
                  </Each>
                </View>
              </ProfileNestedCard>

              <ProfileNestedCard testID="planner-edit-substats-card" gap={SPACE_2}>
                <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
                  副词条权重
                </Text>
                <View
                  testID="planner-edit-substats-grid"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(120px, 1fr))",
                    gap: SPACE_2,
                  }}
                >
                  <Each of={meta().substatOptions} key={(option) => option.value}>
                    {(option) => (
                      <CompactField
                        label={option().label}
                        testID={`planner-edit-substat-${option().value}-field`}
                        labelTestID={`planner-edit-substat-${option().value}-label`}
                      >
                        <TextInput
                          testID={`planner-edit-substat-${option().value}`}
                          accessibilityLabel={`${option().label}权重`}
                          placeholder="0"
                          value={current().substats[option().value] ?? "0"}
                          onChange={({ value }) =>
                            patchDraft({
                              substats: { ...current().substats, [option().value]: value },
                            })
                          }
                          dense
                          style={{ width: 96 }}
                        />
                      </CompactField>
                    )}
                  </Each>
                </View>
              </ProfileNestedCard>

              <If when={editorError()}>
                {(error) => (
                  <AlertBanner testID="planner-editor-error" tone="danger" message={error()} />
                )}
              </If>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                <Button label="保存目标" variant="primary" testID="planner-edit-save" onPress={saveTarget} />
                <Button
                  label="取消编辑"
                  variant="secondary"
                  testID="planner-edit-cancel"
                  onPress={closeEditor}
                />
              </View>
            </ProfileSectionCard>
          )}
        </If>
      </View>

      <View
        testID="planner-optimize-section"
        style={{
          width: "100%",
          minWidth: 0,
          display: section() === "optimize" && planner().state !== "noUid" ? "flex" : "none",
          flexDirection: "column",
          gap: SPACE_3,
        }}
      >
        <If
          when={planner().state === "noSnapshot"}
          else={
            <>
              <View
                testID="planner-scenario-card-wrap"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: configOpen() ? "flex" : "none",
                  flexDirection: "column",
                }}
              >
                  <ProfileSectionCard
                    testID="planner-scenario-card"
                    title="同时使用场景"
                    titleTestID="planner-scenario-title"
                    gap={SPACE_2}
                    actions={
                      <Button
                        label="新增场景"
                        variant="secondary"
                        testID="planner-scenario-add"
                        onPress={openNewScenario}
                      />
                    }
                  >
                    <If
                      when={scenarios().length > 0}
                      else={
                        <Text
                          testID="planner-scenario-empty"
                          style={{ fontSize: BODY, color: p().mutedInk }}
                        >
                          尚未配置同时使用场景
                        </Text>
                      }
                    >
                      <View
                        testID="planner-scenario-list"
                        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                      >
                        <Each of={scenarios()} key={(scenario) => scenario.scenarioId}>
                          {(scenario, index) => (
                            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                              <If when={index() > 0}>
                                <Hairline />
                              </If>
                              <View
                                testID={scenario().testId}
                                style={{
                                  width: "100%",
                                  minWidth: 0,
                                  flexDirection: "row",
                                  flexWrap: "wrap",
                                  alignItems: "center",
                                  gap: SPACE_2,
                                }}
                              >
                                <View style={{ flex: 1, minWidth: 120, gap: SPACE_1 }}>
                                  <Text
                                    style={{
                                      fontSize: CONTROL,
                                      fontWeight: "500",
                                      color: p().ink,
                                    }}
                                  >
                                    {scenario().name}
                                  </Text>
                                  <Text
                                    style={{
                                      fontSize: META,
                                      color: p().mutedInk,
                                    }}
                                  >
                                    {`${scenario().equipmentLabel} · ${scenario().allocationLabel}`}
                                  </Text>
                                </View>
                                <Button
                                  label="编辑"
                                  variant="secondary"
                                  testID={`${scenario().testId}-edit`}
                                  onPress={() => openEditScenario(scenario())}
                                />
                                <Button
                                  label="删除"
                                  variant="dangerQuiet"
                                  testID={`${scenario().testId}-delete`}
                                  onPress={() => runAction(NativePlanner.deleteScenario({ scenarioId: scenario().scenarioId }))}
                                />
                              </View>
                            </View>
                          )}
                        </Each>
                      </View>
                    </If>
                    <If when={editingScenario()}>
                      {(editing) => (
                        <ProfileNestedCard testID="planner-scenario-editor" gap={SPACE_2}>
                          <CompactField
                            label="场景名称"
                            testID="planner-scenario-name-field"
                            labelTestID="planner-scenario-name-label"
                          >
                            <TextInput
                              testID="planner-scenario-name"
                              accessibilityLabel="场景名称"
                              placeholder="例如：深渊双队"
                              value={scenarioName()}
                              onChange={({ value }) => {
                                scenarioName.set(value);
                                scenarioError.set(null);
                              }}
                              dense
                              style={{ width: 240 }}
                            />
                          </CompactField>
                          <View
                            style={{
                              width: "100%",
                              minWidth: 0,
                              flexDirection: "row",
                              flexWrap: "wrap",
                              gap: SPACE_2,
                            }}
                          >
                            <CompactField
                              label="借装策略"
                              testID="planner-scenario-equipment-field"
                              labelTestID="planner-scenario-equipment-label"
                            >
                              <SelectControl
                                label="借装策略"
                                dense
                                testID="planner-scenario-equipment"
                                value={scenarioEquipment()}
                                options={meta().equipmentOptions}
                                onChange={(value) => scenarioEquipment.set(value)}
                                style={{ width: 220 }}
                                menuWidth={240}
                              />
                            </CompactField>
                            <CompactField
                              label="分配策略"
                              testID="planner-scenario-allocation-field"
                              labelTestID="planner-scenario-allocation-label"
                            >
                              <SelectControl
                                label="分配策略"
                                dense
                                testID="planner-scenario-allocation"
                                value={scenarioAllocation()}
                                options={meta().allocationOptions}
                                onChange={(value) => scenarioAllocation.set(value)}
                                style={{ width: 180 }}
                                menuWidth={200}
                              />
                            </CompactField>
                          </View>
                          <If when={scenarioError()}>
                            {(error) => (
                              <AlertBanner
                                testID="planner-scenario-error"
                                tone="danger"
                                message={error()}
                              />
                            )}
                          </If>
                          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                            <Button
                              label={editing() === "new" ? "保存场景" : "更新场景"}
                              variant="secondary"
                              testID="planner-scenario-save"
                              onPress={saveScenario}
                            />
                            <Button
                              label="取消编辑"
                              variant="secondary"
                              testID="planner-scenario-cancel"
                              onPress={closeScenarioEditor}
                            />
                          </View>
                        </ProfileNestedCard>
                      )}
                    </If>
                  </ProfileSectionCard>
                </View>

              <If when={result()}>
                {(value) => (
                  <View
                    testID="planner-result"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                  >
                    <If
                      when={value().cancelled}
                      else={
                        <ResultSections
                          value={value}
                          savePreset={savePreset}
                          registerSaveTrigger={(targetId, node) => {
                            saveTriggers[targetId] = node;
                          }}
                        />
                      }
                    >
                      <AlertBanner
                        testID="planner-cancelled"
                        tone="warning"
                        message="已取消配装优化"
                      />
                    </If>
                  </View>
                )}
              </If>
            </>
          }
        >
          <EmptyState
            testID="planner-empty-snapshot"
            title="暂无包含圣遗物的背包快照"
            action={
              <Button
                testID="planner-empty-snapshot-cta"
                label="前往背包仓库"
                variant="primary"
                onPress={() => props.onNavigate("inventory")}
              />
            }
          />
        </If>
      </View>

      <View
        testID="planner-resource-section"
        style={{
          width: "100%",
          minWidth: 0,
          display: section() === "resource" && planner().state !== "noUid" ? "flex" : "none",
          flexDirection: "column",
          gap: SPACE_3,
        }}
      >
        <If
          when={planner().state === "noSnapshot"}
          else={
            <ResourcePanel
              snapshot={props.snapshot}
              apply={props.apply}
              active={() => pageActive() && section() === "resource"}
              onOpenTargets={() => props.onSectionChange?.("optimize")}
            />
          }
        >
          <EmptyState
            testID="planner-resource-empty-snapshot"
            title="暂无包含圣遗物的背包快照"
            action={
              <Button
                testID="planner-resource-empty-snapshot-cta"
                label="前往背包仓库"
                variant="primary"
                onPress={() => props.onNavigate("inventory")}
              />
            }
          />
        </If>
      </View>

      <ConfirmDialog
        open={deletingTarget() !== null}
        title={`删除配装目标「${deletingTarget()?.characterName ?? ""} · ${deletingTarget()?.purposeLabel ?? ""}」？`}
        description={`UID ${planner().uid ?? ""} · 角色 ${deletingTarget()?.characterName ?? ""}。删除后无法恢复，该角色的圣遗物预设与其他配装目标会保留。`}
        confirmLabel="确认删除"
        cancelLabel="取消"
        destructive={true}
        testID="planner-target-delete-dialog"
        cancelTestID="planner-target-delete-cancel"
        confirmTestID="planner-target-delete-confirm"
        onCancel={() => deletingTarget.set(null)}
        onConfirm={confirmDeleteTarget}
      />

      <ConfirmDialog
        open={saveConfirm() !== null}
        title={saveConfirm()?.title ?? ""}
        description={saveConfirm()?.description ?? ""}
        confirmLabel={saveConfirm()?.confirmLabel ?? "保存"}
        cancelLabel="取消"
        destructive={false}
        testID={saveConfirm()?.testId ?? "planner-save-dialog"}
        cancelTestID={saveConfirm()?.cancelTestId ?? "planner-save-cancel"}
        confirmTestID={saveConfirm()?.confirmTestId ?? "planner-save-confirm"}
        restoreFocus={restoreSaveFocus}
        onCancel={() => runAction(NativePlanner.savePresetCancel())}
        onConfirm={() => runAction(NativePlanner.savePresetConfirm())}
      >
        <View
          testID={`${saveConfirm()?.testId ?? "planner-save-dialog"}-lines`}
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          <Each
            of={(saveConfirm()?.lines ?? []).map((line, index) => ({
              id: `${index}-${line}`,
              line,
            }))}
            key={(item) => item.id}
          >
            {(item) => (
              <Text style={{ fontSize: BODY, color: p().bodyInk }}>{item().line}</Text>
            )}
          </Each>
        </View>
      </ConfirmDialog>
    </View>
  );
}

function ResultSections(props: {
  value: () => PlannerResult;
  savePreset: (targetId: string) => void;
  registerSaveTrigger: (targetId: string, node: ViewRef | null) => void;
}) {
  const value = () => props.value();
  return (
    <View
      testID="planner-result-body"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <If when={value().infeasibleSummary}>
        {(summary) => (
          <AlertBanner
            testID="planner-infeasible"
            tone="warning"
            message={summary() ?? ""}
          />
        )}
      </If>
      <ProfileSectionCard
        testID="planner-completion-card"
        title="五部位平均完成度与短板诊断"
        titleTestID="planner-completion-title"
        actions={
          <Text
            testID="planner-completion-inventory"
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`基于背包 ${value().fiveStarArtifactCount} 件 5 星圣遗物`}
          </Text>
        }
        gap={SPACE_3}
      >
        <View
          testID="planner-slot-completion"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
            gap: SPACE_3,
          }}
        >
          <Each of={value().slotCompletion} key={(slot) => slot.slot}>
            {(slot) => (
              <ProfileNestedCard
                testID={`planner-slot-completion-${slot().slot}`}
                gap={SPACE_2}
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
                  <View
                    style={{
                      minWidth: 0,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <ProfileIcon
                      icon={() => ({
                        kind: "artifact",
                        setKey: "",
                        slot: slot().slot,
                        rarity: 5,
                      })}
                      testId={`planner-slot-icon-${slot().slot}`}
                      size={24}
                      artifact
                      accessibilityLabel={`${slot().label}部位图标`}
                    />
                    <Text style={{ fontSize: BODY, fontWeight: "500", color: p().ink }}>
                      {slot().label}
                    </Text>
                  </View>
                  <If
                    when={slot().weak}
                    else={
                      <PillBadge
                        testID={`planner-slot-ok-${slot().slot}`}
                        label="达标"
                        tone="positive"
                      />
                    }
                  >
                    <PillBadge
                      testID={`planner-slot-weak-${slot().slot}`}
                      label="短板"
                      tone="warning"
                    />
                  </If>
                </View>
                <ProgressBar
                  testID={`planner-slot-progress-${slot().slot}`}
                  value={slot().progress}
                  tone={slot().weak ? "warning" : "accent"}
                  label={`${slot().label}完成度`}
                />
                <Text
                  testID={`planner-slot-score-${slot().slot}`}
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`平均分 ${slot().averageScore.toFixed(1)} / 100`}
                </Text>
              </ProfileNestedCard>
            )}
          </Each>
        </View>
      </ProfileSectionCard>

      <View
        testID="planner-character-results"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <Each of={value().characters} key={(character) => character.targetId}>
          {(character) => (
            <View style={{ flex: 1, minWidth: 360, minHeight: 0 }}>
              <CharacterResultCard
                character={character}
                savePreset={props.savePreset}
                registerSaveTrigger={props.registerSaveTrigger}
              />
            </View>
          )}
        </Each>
      </View>
    </View>
  );
}

function CharacterResultCard(props: {
  character: () => PlannerCharacterResult;
  savePreset: (targetId: string) => void;
  registerSaveTrigger: (targetId: string, node: ViewRef | null) => void;
}) {
  const character = () => props.character();
  const solved = () => character().status === "solved";
  const setSummary = () => {
    const names: string[] = [];
    for (const slot of character().slots) {
      if (slot.hasArtifact && slot.setName && !names.includes(slot.setName)) {
        names.push(slot.setName);
      }
    }
    return names.join(" / ");
  };
  const deltaSummary = () => {
    const sets = setSummary();
    const delta = `较当前 ${signed(character().deltaNormalizedScore)} 分（有效词条 ${signed(character().deltaWeightedRolls)}）`;
    return sets ? `${sets} · ${delta}` : delta;
  };
  return (
    <ProfileSectionCard
      testID={character().testId}
      title={`${character().characterName} · ${character().purposeLabel}`}
      titleTestID={`${character().testId}-title`}
      leading={
        <ProfileIcon
          icon={() => character().icon}
          testId={`${character().testId}-icon`}
          size={36}
          accessibilityLabel={iconLabel(character().characterName, character().icon)}
        />
      }
      actions={
        <If when={solved()}>
          <Button
            label="保存为预设"
            variant="secondary"
            testID={`${character().testId}-save`}
            controlRef={(node) => {
              props.registerSaveTrigger(character().targetId, node);
            }}
            onPress={() => props.savePreset(character().targetId)}
          />
        </If>
      }
      gap={SPACE_3}
      style={{
        alignSelf: "start",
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
        <PillBadge
          testID={`${character().testId}-status`}
          label={solved() ? "已求出方案" : character().status === "infeasible" ? "无可行解" : "已取消"}
          tone={solved() ? "accent" : "warning"}
        />
        <PillBadge
          testID={`${character().testId}-priority`}
          label={`优先级 ${character().priority}`}
          tone="accent"
        />
        <If when={solved()}>
          <Text
            testID={`${character().testId}-delta`}
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {deltaSummary()}
          </Text>
        </If>
      </View>
      <If
        when={solved()}
        else={
          <AlertBanner
            testID={`${character().testId}-reason`}
            tone="warning"
            message={character().statusText}
          />
        }
      >
        <ProgressBar
          testID={`${character().testId}-progress`}
          value={character().overallCompletion / 100}
          tone={character().weakSlots.length > 0 ? "warning" : "accent"}
          label={`${character().characterName}综合完成度`}
        />
        <PropertyRow
          label="综合完成度"
          value={`${character().overallCompletion.toFixed(1)} / 100`}
          valueTestID={`${character().testId}-completion`}
        />
        <PropertyRow
          label="当前装备"
          value={`${character().baselineNormalizedScore.toFixed(1)} 分 · 加权有效词条 ${character().baselineWeightedRolls.toFixed(1)}`}
          valueTestID={`${character().testId}-baseline`}
        />
        <If when={character().borrowedOwners.length > 0}>
          <PropertyRow
            label="借用来源"
            value={character().borrowedOwners.join("、")}
            valueTestID={`${character().testId}-borrowed`}
          />
        </If>
        <If when={character().conflictLines.length > 0}>
          <PropertyRow
            label="冲突来源"
            value={character().conflictLines.join("；")}
            valueTestID={`${character().testId}-conflicts`}
          />
        </If>
        <ProfileNestedCard testID={`${character().testId}-slots`} gap={SPACE_2}>
          <Each of={character().slots} key={(slot) => slot.slot}>
            {(slot, index) => (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <If when={index() > 0}>
                  <Hairline />
                </If>
                <View
                  testID={`${character().testId}-slot-${slot().slot}`}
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
                    icon={() => slot().icon}
                    testId={`${character().testId}-slot-${slot().slot}-icon`}
                    size={36}
                    artifact
                    accessibilityLabel={
                      slot().hasArtifact
                        ? `${slot().label} · ${slot().setName ?? "未识别的圣遗物"}`
                        : `${slot().label} · 空位`
                    }
                  />
                  <Text
                    style={{
                      flex: 1,
                      minWidth: 140,
                      fontSize: BODY,
                      fontWeight: "500",
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {`${slot().label} · ${
                      slot().hasArtifact
                        ? `${slot().setName ?? "未识别的圣遗物"} · +${slot().level ?? 0} · ${slot().mainStatLabel ?? ""}`
                        : "空位"
                    }`}
                  </Text>
                  <View
                    style={{
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <If when={slot().weak}>
                      <PillBadge
                        testID={`${character().testId}-slot-${slot().slot}-weak`}
                        label="短板"
                        tone="warning"
                      />
                    </If>
                    <If when={slot().borrowedLabel}>
                      <PillBadge
                        testID={`${character().testId}-slot-${slot().slot}-borrow`}
                        label={slot().borrowedLabel ?? ""}
                        tone="info"
                      />
                    </If>
                    <Text
                      testID={`${character().testId}-slot-${slot().slot}-score`}
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {`${slot().normalizedScore.toFixed(1)} 分`}
                    </Text>
                  </View>
                </View>
              </View>
            )}
          </Each>
        </ProfileNestedCard>
      </If>
    </ProfileSectionCard>
  );
}
