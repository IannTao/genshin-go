//! Character and weapon growth planners over the native profile bridge.

import { Text, View, computed, effect, signal, untracked, type InputRef, type ViewRef } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  Checkbox,
  CompactField,
  ConfirmDialog,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  Icon,
  IconButton,
  NoticeBanner,
  PageToolbar,
  Pagination,
  PillBadge,
  Popover,
  PropertyRow,
  SelectableButton,
  SegmentedControl,
  TextInput,
  ToggleSwitch,
} from "../design/components";
import {
  ICON_CHEVRON_RIGHT,
  ICON_DISMISS,
  ICON_GRIP,
  ICON_MINUS,
  ICON_PLUS,
  ICON_REFRESH,
  ICON_TRASH,
} from "../design/icons";
import {
  MICRO,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, EYEBROW, META } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import { pushNotification } from "../shell/notifications";
import {
  growthDashboard,
  growthDelete,
  growthEditor,
  growthPlans,
  growthPreview,
  growthSave,
  growthSearch,
} from "./bridge";
import {
  ProfileAvatar,
  ProfileIcon,
  ProfileItemImage,
  ProfileNestedCard,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import type {
  GrowthDashboardCraft,
  GrowthDashboardPlan,
  GrowthDashboardResponse,
  GrowthExperience,
  GrowthKind,
  GrowthPlansResponse,
  GrowthPreviewResponse,
  GrowthSearchItem,
  GrowthSearchResponse,
  GrowthStock,
  GrowthSummaryRow,
  IconRef,
  MaterialLink,
  MaterialRow,
  ProfileNotice,
  ProfileSnapshot,
  RosterCard,
} from "./types";

interface GrowthPanelProps {
  snapshot: () => ProfileSnapshot;
  active?: () => boolean;
  onNavigate: (page: PageKey) => void;
  focusKey?: () => string | null;
  onFocusConsumed?: () => void;
}

interface KindMeta {
  subject: string;
  prefix: string;
  searchPlaceholder: string;
}

const KIND_META: Record<GrowthKind, KindMeta> = {
  character: {
    subject: "角色",
    prefix: "growth",
    searchPlaceholder: "搜索角色名称或 ID",
  },
  weapon: {
    subject: "武器",
    prefix: "weapon-growth",
    searchPlaceholder: "搜索武器名称或 ID",
  },
};

interface SelectedPlan {
  kind: GrowthKind;
  key: string;
  name: string;
  description: string;
  current: string[];
  target: string[];
  fieldKeys: string[];
  fieldLabels: string[];
  icon: IconRef | null;
}

type PlanFilter = "all" | GrowthKind;

type GrowthPlanEntry =
  | { kind: "saved"; plan: GrowthDashboardPlan }
  | { kind: "draft"; plan: SelectedPlan };

interface StepMetric {
  key: string;
  label: string;
  index: number;
  delta: number;
  upper: number;
  currentText: string;
  targetText: string;
  lower: number;
  minusDisabled: boolean;
  plusDisabled: boolean;
}

interface ActiveCraft {
  testId: string;
  craft: GrowthDashboardCraft;
  targetName: string;
  targetIcon: IconRef | null;
  targetRarity: number;
}

const SUMMARY_EXPERIENCE_IDS = new Set([104003, 104013]);

function emptyPlans(kind: GrowthKind): GrowthPlansResponse {
  return { ok: true, kind, items: [], total: 0, pageSize: 8 };
}

function planTestId(kind: GrowthKind, key: string): string {
  return `growth-plan-${KIND_META[kind].prefix}-${key}`;
}

function growthSearchIcon(kind: GrowthKind, item: GrowthSearchItem): IconRef {
  if (item.icon) return item.icon;
  return {
    kind: kind === "character" ? "character" : "weapon",
    key: "",
    rarity: null,
  };
}

export function GrowthPanel(props: GrowthPanelProps) {
  const activeUid = signal<string | null>(null);
  const kind = signal<GrowthKind>("character");
  const filter = signal<PlanFilter>("all");
  const pickerOpen = signal(false);
  const characterQuery = signal("");
  const weaponQuery = signal("");
  const characterSearchPage = signal(0);
  const weaponSearchPage = signal(0);
  const plans = signal<Record<GrowthKind, GrowthPlansResponse>>({
    character: emptyPlans("character"),
    weapon: emptyPlans("weapon"),
  });
  const dashboard = signal<GrowthDashboardResponse>({
    ok: true,
    plans: { character: [], weapon: [] },
    upgradeable: [],
    summary: { rows: [] },
    today: { weekday: 0, weekdays: [], open: [] },
  });
  const selected = signal<SelectedPlan | null>(null);
  const notice = signal<ProfileNotice | null>(null);
  const onlyShort = signal(false);
  const selectedDay = signal<number | null>(null);
  const disabledPlans = signal<Record<string, boolean>>({});
  const deletingPlan = signal<GrowthDashboardPlan | null>(null);
  const activeCraft = signal<ActiveCraft | null>(null);
  const craftAnchor = signal<ViewRef | null>(null);
  const growthSearchRef = signal<InputRef | null>(null);

  const active = () => props.active?.() ?? true;
  let loadedKey: string | null = null;
  effect(() => {
    if (!active()) return;
    const snap = props.snapshot();
    const uid = snap.activeUid;
    const key = uid
      ? `${uid}|${snap.roleData.growth}|${snap.roleData.inventory}|${snap.roleData.roster}`
      : "";
    if (key === loadedKey) return;
    loadedKey = key;
    const nextPlans = uid
      ? {
          character: growthPlans("character", uid),
          weapon: growthPlans("weapon", uid),
        }
      : {
          character: emptyPlans("character"),
          weapon: emptyPlans("weapon"),
        };
    const nextDashboard = uid ? growthDashboard(uid) : { ...dashboard(), ok: true };
    untracked(() => {
      activeUid.set(uid);
      plans.set(nextPlans);
      dashboard.set(uid ? nextDashboard : {
        ok: true,
        plans: { character: [], weapon: [] },
        upgradeable: [],
        summary: { rows: [] },
        today: { weekday: 0, weekdays: [], open: [] },
      });
      if (uid && nextDashboard.today) {
        selectedDay.set(nextDashboard.today.weekday);
      }
    });
  });

  effect(() => {
    if (!active()) return;
    const focus = props.focusKey?.() ?? null;
    if (!focus) return;
    const uid = activeUid() ?? props.snapshot().activeUid ?? "";
    if (!uid) return;
    untracked(() => {
      kind.set("character");
      filter.set("all");
      const response = growthEditor("character", focus, uid);
      if (response.ok) {
        const cards = props.snapshot().roster.cards;
        const card = cards.find(
          (item) => (item as RosterCard & { growthKey?: string }).growthKey === focus,
        ) ?? cards.find((item) => item.name === (response.name ?? focus));
        selected.set({
          kind: "character",
          key: focus,
          name: response.name ?? focus,
          description: response.description ?? "",
          current: [...response.current],
          target: [...response.target],
          fieldKeys: [...response.fieldKeys],
          fieldLabels: [...response.fieldLabels],
          icon: card?.icon ?? null,
        });
      }
      props.onFocusConsumed?.();
    });
  });

  let lastClearUid: string | null | undefined = undefined;
  let lastClearKind: GrowthKind | undefined = undefined;
  effect(() => {
    const uid = activeUid();
    const nextKind = kind();
    if (lastClearUid === undefined || lastClearKind === undefined) {
      lastClearUid = uid;
      lastClearKind = nextKind;
      return;
    }
    const previousUid = lastClearUid;
    const uidChanged = uid !== previousUid;
    const kindChanged = nextKind !== lastClearKind;
    lastClearUid = uid;
    lastClearKind = nextKind;
    if (!uidChanged && !kindChanged) return;
    if (uidChanged && previousUid === null) return;
    untracked(() => {
      selected.set(null);
      notice.set(null);
      characterSearchPage.set(0);
      weaponSearchPage.set(0);
      if (uidChanged) pickerOpen.set(false);
    });
  });

  const meta = computed(() => KIND_META[kind()]);
  const searchPage = computed(() =>
    kind() === "character" ? characterSearchPage() : weaponSearchPage(),
  );
  const queryValue = computed(() =>
    kind() === "character" ? characterQuery() : weaponQuery(),
  );
  const setQuery = (value: string) => {
    if (kind() === "character") {
      characterQuery.set(value);
      characterSearchPage.set(0);
    } else {
      weaponQuery.set(value);
      weaponSearchPage.set(0);
    }
  };
  const setSearchPage = (page: number) => {
    if (kind() === "character") characterSearchPage.set(page);
    else weaponSearchPage.set(page);
  };

  const search = computed<GrowthSearchResponse>(() => {
    if (!active()) {
      return { ok: true, items: [], total: 0, page: 0, pageCount: 1 };
    }
    props.snapshot().activeUid;
    return growthSearch(kind(), queryValue(), searchPage());
  });

  const planTotal = () => {
    const d = dashboard();
    if (d.ok && d.plans) {
      return (d.plans.character?.length ?? 0) + (d.plans.weapon?.length ?? 0);
    }
    return (plans().character.total ?? 0) + (plans().weapon.total ?? 0);
  };

  const visibleEntries = computed<GrowthPlanEntry[]>(() => {
    const d = dashboard();
    const nextFilter = filter();
    const selectedPlan = selected();
    const entries: GrowthPlanEntry[] = [];
    const kinds: GrowthKind[] =
      nextFilter === "all" ? ["character", "weapon"] : [nextFilter];
    for (const planKind of kinds) {
      for (const plan of d.plans?.[planKind] ?? []) {
        entries.push({ kind: "saved", plan });
      }
    }
    if (
      selectedPlan &&
      (nextFilter === "all" || nextFilter === selectedPlan.kind)
    ) {
      const alreadySaved = entries.some(
        (entry) =>
          entry.kind === "saved" &&
          entry.plan.kind === selectedPlan.kind &&
          entry.plan.key === selectedPlan.key,
      );
      if (!alreadySaved) entries.unshift({ kind: "draft", plan: selectedPlan });
    }
    return entries;
  });

  const stockNote = () => {
    const stock = dashboard().stock;
    if (!stock) return "暂无材料快照";
    if (stock.state === "available") {
      const value = stock.capturedValue ?? stock.sourceValue ?? "";
      return value ? `背包材料快照：${value}` : "背包材料快照";
    }
    if (stock.state === "empty") return "暂无材料快照";
    return "材料快照不可用";
  };

  const preview = computed<GrowthPreviewResponse | null>(() => {
    if (!active()) return null;
    const plan = selected();
    if (!plan) return null;
    const snap = props.snapshot();
    const uid = snap.activeUid;
    if (!uid) return null;
    snap.roleData.growth;
    snap.roleData.inventory;
    return growthPreview({
      uid,
      kind: plan.kind,
      itemKey: plan.key,
      current: plan.current,
      target: plan.target,
    });
  });

  const openPlan = (
    targetKind: GrowthKind,
    key: string,
    icon?: IconRef | null,
  ) => {
    const uid = activeUid() ?? props.snapshot().activeUid ?? "";
    if (!uid) return;
    const response = growthEditor(targetKind, key, uid);
    if (!response.ok) {
      notice.set({
        tone: "danger",
        message: response.error ?? "无法读取养成计划",
      });
      return;
    }
    const savedPlan = dashboard().plans?.[targetKind]?.find(
      (item) => item.key === key,
    );
    selected.set({
      kind: targetKind,
      key,
      name: response.name ?? key,
      description: response.description ?? "",
      current: [...response.current],
      target: [...response.target],
      fieldKeys: [...response.fieldKeys],
      fieldLabels: [...response.fieldLabels],
      icon: icon ?? savedPlan?.icon ?? null,
    });
    notice.set(null);
  };

  const setFilterValue = (value: string) => {
    const next = value as PlanFilter;
    filter.set(next);
    if (next !== "all" && kind() !== next) kind.set(next);
  };

  const openPicker = (nextKind?: GrowthKind) => {
    if (nextKind && kind() !== nextKind) kind.set(nextKind);
    pickerOpen.set(true);
  };

  const refreshData = (uid: string) => {
    plans.set({
      character: growthPlans("character", uid),
      weapon: growthPlans("weapon", uid),
    });
    dashboard.set(growthDashboard(uid));
  };

  const updateField = (
    which: "current" | "target",
    index: number,
    value: string,
  ) => {
    const plan = selected();
    if (!plan) return;
    const next: SelectedPlan = {
      ...plan,
      current: [...plan.current],
      target: [...plan.target],
    };
    if (which === "current") next.current[index] = value;
    else next.target[index] = value;
    selected.set(next);
    notice.set(null);
  };

  const adjustField = (
    which: "current" | "target",
    index: number,
    delta: number,
  ) => {
    const plan = selected();
    if (!plan) return;
    const raw = Number(plan[which][index]);
    if (!Number.isFinite(raw)) return;
    const nextValue = Math.max(0, Math.round(raw + delta));
    updateField(which, index, String(nextValue));
  };

  const stepSelectedTarget = (
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => {
    const plan = selected();
    if (!plan) return;
    const raw = Number(plan.target[index]);
    if (!Number.isFinite(raw)) return;
    const next = Math.min(upper, Math.max(lower, Math.round(raw + delta)));
    if (next === raw) return;
    updateField("target", index, String(next));
  };

  const stepPlanTarget = (
    targetKind: GrowthKind,
    targetKey: string,
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => {
    const plan = selected();
    if (!plan || plan.kind !== targetKind || plan.key !== targetKey) {
      openPlan(targetKind, targetKey);
    }
    const activePlan = selected();
    if (
      !activePlan ||
      activePlan.kind !== targetKind ||
      activePlan.key !== targetKey
    ) {
      return;
    }
    const raw = Number(activePlan.target[index]);
    if (!Number.isFinite(raw)) return;
    const next = Math.min(upper, Math.max(lower, Math.round(raw + delta)));
    if (next === raw) return;
    updateField("target", index, String(next));
  };

  const syncFromRoster = () => {
    const plan = selected();
    if (!plan || plan.kind !== "character") return;
    const cards = props.snapshot().roster.cards;
    const card = cards.find(
      (item) => (item as RosterCard & { growthKey?: string }).growthKey === plan.key,
    ) ?? cards.find((item) => item.name === plan.name);
    if (!card) {
      notice.set({ tone: "warning", message: "我的角色中没有同名角色" });
      return;
    }
    const current = [
      String(card.level),
      String(card.ascension),
      String(card.talents[0] ?? 1),
      String(card.talents[1] ?? 1),
      String(card.talents[2] ?? 1),
    ];
    selected.set({ ...plan, current });
    notice.set(null);
  };

  const syncAllFromRoster = () => {
    const uid = activeUid() ?? props.snapshot().activeUid ?? "";
    if (!uid) return;
    const cards = props.snapshot().roster.cards;
    const characterPlans = dashboard().plans?.character ?? [];
    if (characterPlans.length === 0) {
      notice.set({ tone: "warning", message: "暂无角色养成计划" });
      return;
    }
    let synced = 0;
    let missing = 0;
    let saveError: ProfileNotice | null = null;
    for (const plan of characterPlans) {
      const card = cards.find(
        (item) =>
          (item as RosterCard & { growthKey?: string }).growthKey === plan.key,
      ) ?? cards.find((item) => item.name === plan.name);
      if (!card) {
        missing += 1;
        continue;
      }
      const current = [
        String(card.level),
        String(card.ascension),
        String(card.talents[0] ?? 1),
        String(card.talents[1] ?? 1),
        String(card.talents[2] ?? 1),
      ];
      const response = growthSave({
        uid,
        kind: "character",
        itemKey: plan.key,
        current,
        target: plan.target,
      });
      if (response.ok) {
        synced += 1;
        const activePlan = selected();
        if (
          activePlan &&
          activePlan.kind === "character" &&
          activePlan.key === plan.key
        ) {
          selected.set({ ...activePlan, current });
        }
      } else {
        saveError = response.notice;
      }
    }
    refreshData(uid);
    if (synced > 0) {
      notice.set({
        tone: "accent",
        message:
          missing > 0
            ? `已同步 ${synced} 个角色计划，${missing} 个未匹配到我的角色`
            : `已同步 ${synced} 个角色计划的当前练度`,
      });
    } else if (saveError) {
      notice.set(saveError);
    } else if (missing > 0) {
      notice.set({ tone: "warning", message: "我的角色中没有匹配的角色计划" });
    } else {
      notice.set({ tone: "warning", message: "暂无可同步的角色练度" });
    }
  };

  const savePlan = () => {
    const plan = selected();
    const uid = activeUid() ?? props.snapshot().activeUid ?? "";
    if (!plan || !uid) return;
    const response = growthSave({
      uid,
      kind: plan.kind,
      itemKey: plan.key,
      current: plan.current,
      target: plan.target,
    });
    notice.set(response.notice);
    if (response.ok) {
      selected.set(null);
      refreshData(uid);
      pushNotification({
        tone: "accent",
        title: "养成计划已保存",
        message: response.notice.message,
        source: "profile",
        testID: "growth-save-notification",
      });
    }
  };

  const deletePlan = () => {
    const plan = deletingPlan();
    const uid = activeUid() ?? props.snapshot().activeUid ?? "";
    if (!plan || !uid) return;
    const response = growthDelete(uid, plan.kind, plan.key);
    if (response.ok) {
      refreshData(uid);
      if (selected()?.kind === plan.kind && selected()?.key === plan.key) {
        selected.set(null);
      }
      notice.set({ tone: "accent", message: response.notice.message });
      pushNotification({
        tone: "accent",
        title: "养成计划已删除",
        message: `${plan.name}的养成计划已删除`,
        source: "profile",
        testID: "growth-delete-notification",
      });
    } else {
      notice.set({ tone: "danger", message: response.error ?? "无法删除养成计划" });
    }
    deletingPlan.set(null);
  };

  const openCraft = (entry: ActiveCraft, anchor: ViewRef | null) => {
    craftAnchor.set(anchor);
    activeCraft.set(entry);
  };

  const dayFull = (index: number): string => {
    const names = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
    return daysName(dashboard().today.weekdayLabel, index, names);
  };

  const summaryRows = () => {
    const only = onlyShort();
    return dashboard().summary.rows.filter((row) =>
      only ? row.gapAfterCraft > 0 : true,
    );
  };

  const moraExperienceRows = () =>
    summaryRows().filter(
      (row) =>
        row.isMora ||
        (row.isExperience && SUMMARY_EXPERIENCE_IDS.has(row.id)),
    );

  const otherSummaryRows = () =>
    summaryRows().filter((row) => !row.isMora && !row.isExperience);

  const emptyTitle = () =>
    filter() === "all"
      ? "暂无养成计划"
      : `暂无${KIND_META[filter() as GrowthKind].subject}养成计划`;

  const todayRows = () => {
    const day = dayFull(selectedDay() ?? dashboard().today.weekday);
    return dashboard().today.open.filter((row) =>
      (row as { days?: string[] }).days?.some((value) =>
        value === day || value === day.replace("周", "星期"),
      ) ?? true,
    );
  };

  const disabled = (item: GrowthDashboardPlan) =>
    disabledPlans()[`${item.kind}:${item.key}`] === true;

  const toggleDisabled = (item: GrowthDashboardPlan, checked: boolean) => {
    const key = `${item.kind}:${item.key}`;
    disabledPlans.set({ ...disabledPlans(), [key]: !checked });
  };

  return (
    <View
      testID="profile-growth-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <If
        when={activeUid()}
        else={
          <EmptyState
            testID="growth-empty-state"
            title="尚未选择游戏 UID"
            action={
              <Button
                testID="growth-empty-cta"
                label="前往账号管理"
                variant="primary"
                onPress={() => props.onNavigate("account")}
              />
            }
          />
        }
      >
        {() => (
          <View
            testID="profile-growth-planner"
            style={{
              width: "100%",
              minWidth: 0,
              gap: SPACE_3,
            }}
          >
            <Card
              testID="growth-toolbar"
              style={{
                width: "100%",
                minWidth: 0,
                alignItems: "stretch",
                padding: SPACE_3,
              }}
            >
              <PageToolbar testID="growth-toolbar-row">
                <View
                  testID="growth-toolbar-left"
                  style={{
                    flex: 1,
                    minWidth: 0,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <SegmentedControl
                    label="养成计划筛选"
                    testID="growth-tab"
                    value={filter()}
                    options={[
                      { value: "all", label: `全部（${planTotal()}）` },
                      { value: "character", label: "角色养成" },
                      { value: "weapon", label: "武器养成" },
                    ]}
                    onChange={setFilterValue}
                  />
                  <Text
                    testID="growth-stock-note"
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {stockNote()}
                  </Text>
                  <If when={dashboard().stock?.staleLabel || null}>
                    {(label) => (
                      <PillBadge
                        testID="growth-stock-stale"
                        label={label()}
                        tone="warning"
                      />
                    )}
                  </If>
                </View>
                <View
                  testID="growth-toolbar-actions"
                  style={{
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <Button
                    testID="growth-sync-all"
                    label="同步我的角色练度"
                    icon={ICON_REFRESH}
                    variant="secondary"
                    onPress={syncAllFromRoster}
                  />
                  <Button
                    testID="growth-add-object"
                    label="添加养成对象"
                    icon={ICON_PLUS}
                    variant="primary"
                    selected={pickerOpen()}
                    onPress={() => openPicker()}
                  />
                </View>
              </PageToolbar>
            </Card>

            <NoticeBanner notice={notice()} testID="growth-notice" />

            <If when={pickerOpen()}>
              <ProfileSectionCard
                testID="growth-picker"
                title="添加养成对象"
                gap={SPACE_2}
                actions={
                  <IconButton
                    testID="growth-picker-close"
                    icon={ICON_DISMISS}
                    label="关闭添加养成对象"
                    compact
                    onPress={() => pickerOpen.set(false)}
                  />
                }
              >
                <SegmentedControl
                  label="添加养成对象类型"
                  testID="growth-picker-kind"
                  value={kind()}
                  options={[
                    { value: "character", label: "角色养成" },
                    { value: "weapon", label: "武器养成" },
                  ]}
                  onChange={(value) => {
                    const next = value as GrowthKind;
                    kind.set(next);
                    if (filter() !== "all") filter.set(next);
                  }}
                />
                <FormRow label={`搜索${meta().subject}`}>
                  <TextInput
                    testID={`${meta().prefix}-search`}
                    accessibilityLabel={`搜索${meta().subject}`}
                    placeholder={meta().searchPlaceholder}
                    value={queryValue()}
                    onChange={({ value }) => setQuery(value)}
                    controlRef={(node) => growthSearchRef.set(node)}
                    style={{ width: 320, maxWidth: "100%" }}
                  />
                </FormRow>
                <If
                  when={search().ok}
                  else={
                    <AlertBanner
                      tone="danger"
                      message={search().error ?? ""}
                    />
                  }
                >
                  <If
                    when={search().items.length === 0}
                    else={
                      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                        <View
                          style={{
                            width: "100%",
                            minWidth: 0,
                            flexDirection: "row",
                            flexWrap: "wrap",
                            alignItems: "stretch",
                            gap: SPACE_2,
                          }}
                        >
                          <Each of={search().items} key={(item) => item.key}>
                            {(item) => (
                              <View
                                style={{
                                  flex: 1,
                                  minWidth: 200,
                                  minHeight: 0,
                                  flexDirection: "row",
                                  alignItems: "center",
                                  gap: SPACE_2,
                                }}
                              >
                                <ProfileIcon
                                  icon={() => growthSearchIcon(kind(), item())}
                                  testId={`${meta().prefix}-search-icon-${item().key}`}
                                  size={32}
                                  accessibilityLabel={iconLabel(item().name, item().icon)}
                                />
                                <View style={{ flex: 1, minWidth: 0 }}>
                                  <SelectableButton
                                    testID={`${meta().prefix}-search-item-${item().key}`}
                                    label={item().name}
                                    accessibilityLabel={item().label}
                                    selected={
                                      selected()?.kind === kind() &&
                                      selected()?.key === item().key
                                    }
                                    fullWidth
                                    align="start"
                                    onPress={() => {
                                      openPlan(kind(), item().key, item().icon);
                                      pickerOpen.set(false);
                                    }}
                                  />
                                </View>
                              </View>
                            )}
                          </Each>
                        </View>
                        <If when={(search().pageCount ?? 1) > 1}>
                          <Pagination
                            testID={`${meta().prefix}-picker-pager`}
                            statusTestID={`${meta().prefix}-picker-page-status`}
                            status={`第 ${(search().page ?? 0) + 1} / ${search().pageCount ?? 1} 页`}
                            page={search().page ?? 0}
                            pageCount={search().pageCount ?? 1}
                            prevLabel={`上一页${meta().subject}`}
                            nextLabel={`下一页${meta().subject}`}
                            prevTestID={`${meta().prefix}-picker-prev`}
                            nextTestID={`${meta().prefix}-picker-next`}
                            hideDisabled
                            onChange={(next) => setSearchPage(next)}
                          />
                        </If>
                      </View>
                    }
                  >
                    <View
                      testID={`${meta().prefix}-picker-empty`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        gap: SPACE_2,
                        alignItems: "flex-start",
                        paddingVertical: SPACE_2,
                      }}
                    >
                      <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                        {`没有匹配的${meta().subject}`}
                      </Text>
                      {queryValue().trim().length > 0 ? (
                        <Button
                          label="清除搜索"
                          variant="secondary"
                          onPress={() => setQuery("")}
                        />
                      ) : null}
                    </View>
                  </If>
                </If>
              </ProfileSectionCard>
            </If>

            <View
              testID="growth-columns"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "flex-start",
                gap: SPACE_4,
              }}
            >
            <View
              testID="growth-left-column"
              style={{
                width: 344,
                minWidth: 0,
                flexShrink: 0,
                gap: SPACE_3,
              }}
            >
              <ProfileSectionCard
                testID="growth-upgradeable-card"
                title="可升级"
                gap={SPACE_2}
                actions={
                  <PillBadge
                    testID="growth-upgradeable-count"
                    label={`${dashboard().upgradeable.length} 项就绪`}
                    tone="positive"
                  />
                }
              >
                <If
                  when={dashboard().upgradeable.length > 0}
                  else={
                    <Text
                      testID="growth-upgradeable-empty"
                      style={{ fontSize: BODY, color: p().mutedInk }}
                    >
                      暂无可直接突破或升级的项目
                    </Text>
                  }
                >
                  <Each
                    of={dashboard().upgradeable}
                    key={(item) => `${item.kind}:${item.key}`}
                  >
                    {(item) => (
                      <Card
                        nested
                        testID={`growth-upgradeable-${item().kind}-${item().key}`}
                        onPress={() => openPlan(item().kind, item().key)}
                        controlRef={() => {}}
                        accessibilityLabel={`${item().name} ${item().line}`}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          padding: SPACE_2,
                        }}
                      >
                        <View
                          style={{
                            width: "100%",
                            minWidth: 0,
                            flexDirection: "row",
                            alignItems: "center",
                            gap: SPACE_2,
                          }}
                        >
                          <ProfileAvatar
                            icon={() => item().icon}
                            size={36}
                            testID={`growth-upgradeable-icon-${item().key}`}
                            accessibilityLabel={item().name}
                          />
                          <View style={{ flex: 1, minWidth: 0, gap: 2 }}>
                            <Text
                              style={{
                                fontSize: BODY,
                                fontWeight: "500",
                                color: p().ink,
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
                              {item().line}
                            </Text>
                          </View>
                          <View
                            testID={`growth-upgradeable-chevron-${item().key}`}
                            style={{ flexShrink: 0 }}
                          >
                            <Icon
                              markup={ICON_CHEVRON_RIGHT}
                              color={p().mutedInk}
                              size={16}
                            />
                          </View>
                        </View>
                      </Card>
                    )}
                  </Each>
                </If>
              </ProfileSectionCard>

              <ProfileSectionCard
                testID="growth-today-card"
                title={`今天 · ${dayFull(selectedDay() ?? dashboard().today.weekday)}`}
                titleTestID="growth-today-title"
                gap={SPACE_2}
              >
                <View
                  testID="growth-today-weekdays"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    gap: SPACE_1,
                  }}
                >
                  <Each
                    of={dashboard().today.weekdays}
                    key={(day) => String(day.index)}
                  >
                    {(day) => (
                      <FilterChip
                        testID={`growth-today-day-${day().index}`}
                        label={day().label}
                        accessibilityLabel={day().full}
                        selected={
                          (selectedDay() ?? dashboard().today.weekday) === day().index
                        }
                        onPress={() => selectedDay.set(day().index)}
                      />
                    )}
                  </Each>
                </View>
                <If
                  when={todayRows().length > 0}
                  else={
                    <Text
                      testID="growth-today-empty"
                      style={{ fontSize: META, color: p().mutedInk }}
                    >
                      当日无缺口材料
                    </Text>
                  }
                >
                  <View
                    testID="growth-today-open"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      flexWrap: "wrap",
                      gap: SPACE_2,
                    }}
                  >
                    <Each
                      of={todayRows()}
                      key={(row) => String(row.id)}
                    >
                      {(row) => (
                        <View
                          testID={`growth-today-${row().id}`}
                          style={{
                            gap: SPACE_1,
                            alignItems: "center",
                            width: 76,
                          }}
                        >
                          <ProfileItemImage
                            icon={() => row().icon}
                            testId={`growth-today-icon-${row().id}`}
                            size={52}
                            rarity={row().rarity}
                            accessibilityLabel={row().name}
                          />
                          <Text
                            style={{
                              fontSize: META,
                              color: p().bodyInk,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {row().name}
                          </Text>
                          <Text
                            style={{
                              fontSize: META,
                              fontWeight: "500",
                              color: p().warningInk,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {`缺 ${row().shortfall}`}
                          </Text>
                        </View>
                      )}
                    </Each>
                  </View>
                </If>
              </ProfileSectionCard>

              <ProfileSectionCard
                testID="growth-summary-card"
                title="汇总"
                gap={SPACE_2}
                actions={
                  <Checkbox
                    testID="growth-summary-only-short"
                    label="仅显示不足"
                    checked={onlyShort()}
                    onChange={(checked) => onlyShort.set(checked)}
                  />
                }
              >
                <View
                  testID="growth-summary-grid"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    gap: SPACE_2,
                  }}
                >
                  <View
                    testID="growth-summary-mora-exp"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                  >
                    <Text
                      testID="growth-summary-mora-exp-label"
                      style={{ fontSize: META, color: p().mutedInk }}
                    >
                      摩拉与经验
                    </Text>
                    <If
                      when={moraExperienceRows().length > 0}
                      else={
                        <Text
                          testID="growth-summary-mora-exp-empty"
                          style={{ fontSize: META, color: p().mutedInk }}
                        >
                          摩拉与经验书已齐备
                        </Text>
                      }
                    >
                      <View
                        testID="growth-summary-mora-exp-grid"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "flex-start",
                          gap: SPACE_2,
                        }}
                      >
                        <Each
                          of={moraExperienceRows()}
                          key={(row) => String(row.id)}
                        >
                          {(row) => (
                            <SummaryMaterialCell
                              row={row}
                              onOpenCraft={(anchor) =>
                                row().craft &&
                                openCraft(
                                  {
                                    testId: `growth-summary-${row().id}`,
                                    craft: row().craft as GrowthDashboardCraft,
                                    targetName: row().name,
                                    targetIcon: row().icon,
                                    targetRarity: row().rarity,
                                  },
                                  anchor,
                                )
                              }
                            />
                          )}
                        </Each>
                      </View>
                    </If>
                  </View>
                  <Hairline />
                  <View
                    testID="growth-summary-other"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                  >
                    <Text
                      testID="growth-summary-other-label"
                      style={{ fontSize: META, color: p().mutedInk }}
                    >
                      天赋、突破与周本素材
                    </Text>
                    <If
                      when={otherSummaryRows().length > 0}
                      else={
                        <Text
                          testID="growth-summary-other-empty"
                          style={{ fontSize: META, color: p().mutedInk }}
                        >
                          全部养成素材已齐备
                        </Text>
                      }
                    >
                      <View
                        testID="growth-summary-other-grid"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "flex-start",
                          gap: SPACE_2,
                        }}
                      >
                        <Each
                          of={otherSummaryRows()}
                          key={(row) => String(row.id)}
                        >
                          {(row) => (
                            <SummaryMaterialCell
                              row={row}
                              onOpenCraft={(anchor) =>
                                row().craft &&
                                openCraft(
                                  {
                                    testId: `growth-summary-${row().id}`,
                                    craft: row().craft as GrowthDashboardCraft,
                                    targetName: row().name,
                                    targetIcon: row().icon,
                                    targetRarity: row().rarity,
                                  },
                                  anchor,
                                )
                              }
                            />
                          )}
                        </Each>
                      </View>
                    </If>
                  </View>
                </View>
              </ProfileSectionCard>
            </View>

            <View
              testID="growth-right-column"
              style={{ flex: 1, minWidth: 360, minHeight: 0, gap: SPACE_3 }}
            >
              <If
                when={visibleEntries().length > 0}
                else={
                  <EmptyState
                    testID="growth-plan-empty"
                    title={emptyTitle()}
                    action={
                      <Button
                        testID="growth-plan-empty-add"
                        label="添加养成对象"
                        variant="primary"
                        onPress={() => openPicker()}
                      />
                    }
                  />
                }
              >
                <View
                  testID="growth-plan-cards"
                  style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                >
                  <Each
                    of={visibleEntries()}
                    key={(entry) =>
                      entry.kind === "saved"
                        ? `${entry.plan.kind}:${entry.plan.key}`
                        : `draft:${entry.plan.kind}:${entry.plan.key}`
                    }
                  >
                    {(entry) => (
                      <PlanEntryView
                        entry={entry}
                        selected={() => selected()}
                        preview={() => preview()}
                        isDisabled={disabled}
                        onToggleDisabled={toggleDisabled}
                        onOpen={openPlan}
                        onDelete={(plan) => deletingPlan.set(plan)}
                        onStep={stepPlanTarget}
                        onStepSelected={stepSelectedTarget}
                        onUpdate={updateField}
                        onAdjust={adjustField}
                        onSyncRoster={syncFromRoster}
                        onSave={savePlan}
                        onClose={() => {
                          selected.set(null);
                          notice.set(null);
                        }}
                        onOpenCraft={openCraft}
                        onNavigate={props.onNavigate}
                      />
                    )}
                  </Each>
                </View>
              </If>

            </View>
          </View>
          </View>
        )}
      </If>

      <Popover
        open={activeCraft() !== null}
        onOpenChange={(open) => {
          if (!open) activeCraft.set(null);
        }}
        anchor={craftAnchor()}
        label="合成换算明细"
        testID="growth-craft-popover"
        placement="bottom"
        align="start"
        width={320}
      >
        <If when={activeCraft()}>
          {(entry) => (
            <CraftPopoverBody entry={entry} />
          )}
        </If>
      </Popover>

      <ConfirmDialog
        testID="growth-delete-dialog"
        bodyTestID="growth-delete-body"
        cancelTestID="growth-delete-cancel"
        confirmTestID="growth-delete-confirm"
        open={deletingPlan() !== null}
        title="删除养成计划？"
        description={
          deletingPlan()
            ? `将删除「${deletingPlan()?.name}」的养成计划，已填写的当前与目标状态不再保留。`
            : ""
        }
        cancelLabel="取消"
        confirmLabel="删除"
        destructive
        onCancel={() => deletingPlan.set(null)}
        onConfirm={deletePlan}
      />
    </View>
  );
}

function PlanEntryView(props: {
  entry: () => GrowthPlanEntry;
  selected: () => SelectedPlan | null;
  preview: () => GrowthPreviewResponse | null;
  isDisabled: (item: GrowthDashboardPlan) => boolean;
  onToggleDisabled: (item: GrowthDashboardPlan, checked: boolean) => void;
  onOpen: (kind: GrowthKind, key: string, icon?: IconRef | null) => void;
  onDelete: (item: GrowthDashboardPlan) => void;
  onStep: (
    kind: GrowthKind,
    key: string,
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => void;
  onStepSelected: (
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => void;
  onUpdate: (
    which: "current" | "target",
    index: number,
    value: string,
  ) => void;
  onAdjust: (
    which: "current" | "target",
    index: number,
    delta: number,
  ) => void;
  onSyncRoster: () => void;
  onSave: () => void;
  onClose: () => void;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const entry = () => props.entry();
  const saved = (): GrowthDashboardPlan | null => {
    const current = entry();
    return current.kind === "saved" ? current.plan : null;
  };
  const draft = (): SelectedPlan | null => {
    const current = entry();
    return current.kind === "draft" ? current.plan : null;
  };
  const kind = (): GrowthKind => saved()?.kind ?? draft()?.kind ?? "character";
  const key = (): string => saved()?.key ?? draft()?.key ?? "";
  const editing = () =>
    draft() !== null ||
    (props.selected()?.kind === kind() && props.selected()?.key === key());
  return (
    <If
      when={editing()}
      else={
        <GrowthPlanCard
          item={() => saved() as GrowthDashboardPlan}
          isDisabled={() => {
            const item = saved();
            return item ? props.isDisabled(item) : false;
          }}
          onToggleDisabled={(checked) => {
            const item = saved();
            if (item) props.onToggleDisabled(item, checked);
          }}
          onOpen={() => props.onOpen(kind(), key())}
          onDelete={() => {
            const item = saved();
            if (item) props.onDelete(item);
          }}
          onStep={(index, delta, lower, upper) =>
            props.onStep(kind(), key(), index, delta, lower, upper)
          }
          onOpenCraft={props.onOpenCraft}
        />
      }
    >
      {() => (
        <SelectedPlanCard
          plan={() => props.selected() ?? (draft() as SelectedPlan)}
          savedItem={saved}
          isDisabled={() => {
            const item = saved();
            return item ? props.isDisabled(item) : false;
          }}
          onToggleDisabled={(checked) => {
            const item = saved();
            if (item) props.onToggleDisabled(item, checked);
          }}
          onDelete={() => {
            const item = saved();
            if (item) props.onDelete(item);
          }}
          preview={props.preview}
          onUpdate={props.onUpdate}
          onAdjust={props.onAdjust}
          onStep={props.onStepSelected}
          onSyncRoster={props.onSyncRoster}
          onSave={props.onSave}
          onClose={props.onClose}
          onOpenCraft={props.onOpenCraft}
          onNavigate={props.onNavigate}
        />
      )}
    </If>
  );
}

function unavailableStock(stock: GrowthStock | undefined): GrowthStock | null {
  if (!stock) return null;
  return stock.state === "available" ? null : stock;
}

function GrowthStepBar(props: {
  kind: GrowthKind;
  name: () => string;
  current: () => string[];
  target: () => string[];
  testPrefix: string;
  onStep: (
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => void;
}) {
  const metrics = (): StepMetric[] => {
    const defs =
      props.kind === "character"
        ? [
            { key: "level", label: "等级目标", index: 0, delta: 10, upper: 90 },
            { key: "normal", label: "普攻", index: 2, delta: 1, upper: 10 },
            { key: "skill", label: "战技", index: 3, delta: 1, upper: 10 },
            { key: "burst", label: "爆发", index: 4, delta: 1, upper: 10 },
          ]
        : [
            { key: "level", label: "等级目标", index: 0, delta: 10, upper: 90 },
            { key: "phase", label: "突破阶段", index: 1, delta: 1, upper: 6 },
          ];
    const current = props.current();
    const target = props.target();
    return defs.map((def) => {
      const currentText = current[def.index] ?? "";
      const targetText = target[def.index] ?? "";
      const currentNumber = Number(currentText);
      const targetNumber = Number(targetText);
      const lower = Number.isFinite(currentNumber) ? currentNumber : 0;
      return {
        ...def,
        currentText,
        targetText,
        lower,
        minusDisabled: !Number.isFinite(targetNumber) || targetNumber <= lower,
        plusDisabled: !Number.isFinite(targetNumber) || targetNumber >= def.upper,
      };
    });
  };
  return (
    <View
      testID={`${props.testPrefix}-steps`}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_3,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().subtleCellBorder,
        backgroundColor: p().subtleCellBg,
      }}
    >
      <Each of={metrics()} key={(metric) => metric.key}>
        {(metric) => (
          <View
            testID={`${props.testPrefix}-step-${metric().key}`}
            style={{ gap: MICRO, minWidth: 0 }}
          >
            <Text
              style={{
                fontSize: EYEBROW,
                color: p().mutedInk,
              }}
            >
              {metric().label}
            </Text>
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_1,
                minWidth: 0,
              }}
            >
              <Text
                testID={`${props.testPrefix}-step-${metric().key}-value`}
                style={{
                  fontSize: CONTROL,
                  fontWeight: "600",
                  color: p().ink,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                }}
              >
                {metric().key === "phase"
                  ? `突 ${metric().currentText || "0"} → 突 ${metric().targetText || "0"}`
                  : `${metric().currentText || "0"} → ${metric().targetText || "0"}`}
              </Text>
              <IconButton
                testID={`${props.testPrefix}-step-${metric().key}-minus`}
                icon={ICON_MINUS}
                label={`${props.name()}${metric().label}减少`}
                tooltip={`减 ${metric().delta}`}
                variant="outline"
                size={28}
                disabled={metric().minusDisabled}
                onPress={() =>
                  props.onStep(
                    metric().index,
                    -metric().delta,
                    metric().lower,
                    metric().upper,
                  )
                }
              />
              <IconButton
                testID={`${props.testPrefix}-step-${metric().key}-plus`}
                icon={ICON_PLUS}
                label={`${props.name()}${metric().label}增加`}
                tooltip={`加 ${metric().delta}`}
                variant="outline"
                size={28}
                disabled={metric().plusDisabled}
                onPress={() =>
                  props.onStep(
                    metric().index,
                    metric().delta,
                    metric().lower,
                    metric().upper,
                  )
                }
              />
            </View>
          </View>
        )}
      </Each>
    </View>
  );
}

function SelectedPlanCard(props: {
  plan: () => SelectedPlan;
  savedItem: () => GrowthDashboardPlan | null;
  isDisabled: () => boolean;
  onToggleDisabled: (checked: boolean) => void;
  onDelete: () => void;
  preview: () => GrowthPreviewResponse | null;
  onUpdate: (
    which: "current" | "target",
    index: number,
    value: string,
  ) => void;
  onAdjust: (
    which: "current" | "target",
    index: number,
    delta: number,
  ) => void;
  onStep: (
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => void;
  onSyncRoster: () => void;
  onSave: () => void;
  onClose: () => void;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const plan = () => props.plan();
  const saved = () => props.savedItem();
  const meta = () => KIND_META[plan().kind];
  const planId = () => planTestId(plan().kind, plan().key);
  const ready = () =>
    saved()?.ready === true || props.preview()?.upgradeable === true;
  return (
    <View
      testID="profile-growth-editor"
      style={{
        width: "100%",
        minWidth: 0,
        backgroundColor: p().card,
      }}
    >
      <Card
        testID={planId()}
        style={{
          width: "100%",
          minWidth: 0,
          alignItems: "stretch",
          gap: SPACE_3,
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
          <Icon markup={ICON_GRIP} color={p().mutedInk} size={16} />
          <ProfileAvatar
            icon={() => plan().icon ?? saved()?.icon ?? null}
            size={44}
            testID={`${planId()}-avatar`}
            accessibilityLabel={iconLabel(
              plan().name,
              plan().icon ?? saved()?.icon ?? null,
            )}
          />
          <View
            style={{
              flex: 1,
              minWidth: 140,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Text
              testID="profile-growth-editor-title"
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
              }}
            >
              {`${plan().name}的养成计划`}
            </Text>
            <PillBadge label={meta().subject} />
            <If when={ready()}>
              <PillBadge
                testID={`${planId()}-ready`}
                label="材料已齐备"
                tone="positive"
              />
            </If>
          </View>
          <If when={saved()}>
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <ToggleSwitch
                testID={`${planId()}-enabled`}
                label={`${plan().name}启用`}
                compact
                checked={!props.isDisabled()}
                onChange={(checked) => props.onToggleDisabled(checked)}
              />
              <IconButton
                testID={`${planId()}-delete`}
                icon={ICON_TRASH}
                label={`删除${plan().name}计划`}
                tooltip="删除计划"
                size={28}
                onPress={props.onDelete}
              />
            </View>
          </If>
        </View>
        <GrowthStepBar
          kind={plan().kind}
          name={() => plan().name}
          current={() => plan().current}
          target={() => plan().target}
          testPrefix={planId()}
          onStep={props.onStep}
        />
        <ProfileNestedCard testID="profile-growth-progress">
          <ProgressFieldRow
            prefix={meta().prefix}
            stateKey="current"
            stateLabel="当前"
            plan={plan}
            onUpdate={(index, value) =>
              props.onUpdate("current", index, value)
            }
            onAdjust={(index, delta) =>
              props.onAdjust("current", index, delta)
            }
          />
          <Hairline />
          <ProgressFieldRow
            prefix={meta().prefix}
            stateKey="target"
            stateLabel="目标"
            plan={plan}
            onUpdate={(index, value) => props.onUpdate("target", index, value)}
            onAdjust={(index, delta) =>
              props.onAdjust("target", index, delta)
            }
          />
          <If when={plan().kind === "character"}>
            <View
              testID="growth-sync-roster-row"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "flex-start",
              }}
            >
              <Button
                testID="growth-sync-roster"
                label="从我的角色同步当前练度"
                icon={ICON_REFRESH}
                variant="outline"
                onPress={props.onSyncRoster}
              />
            </View>
          </If>
        </ProfileNestedCard>
        <If when={props.preview()}>
          {(pv) => (
            <ProfileNestedCard testID="profile-growth-preview" gap={SPACE_3}>
              <If when={unavailableStock(pv().stock)}>
                {(stock) => (
                  <StockSource
                    stock={stock}
                    onNavigate={props.onNavigate}
                  />
                )}
              </If>
              <If when={pv().error}>
                {(error) => (
                  <AlertBanner tone="danger" message={error() ?? ""} />
                )}
              </If>
              <If when={!pv().error}>
                <GrowthMaterials
                  rows={() => pv().materials ?? []}
                  noMaterials={() => pv().noMaterials ?? false}
                  experience={() => pv().experience ?? null}
                  onOpenCraft={props.onOpenCraft}
                />
              </If>
            </ProfileNestedCard>
          )}
        </If>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            gap: SPACE_2,
          }}
        >
          <Button
            testID="growth-save"
            label="保存养成计划"
            variant="primary"
            onPress={props.onSave}
          />
          <Button
            testID="growth-close-editor"
            label="关闭计划编辑"
            variant="secondary"
            onPress={props.onClose}
          />
        </View>
      </Card>
    </View>
  );
}

function daysName(
  todayLabel: string | undefined,
  index: number,
  names: string[],
): string {
  const valid = names[index] ?? todayLabel ?? names[0];
  return valid;
}

function SummaryMaterialCell(props: {
  row: () => GrowthSummaryRow;
  onOpenCraft: (anchor: ViewRef | null) => void;
}) {
  const row = () => props.row();
  const craft = () => row().craft;
  const hasCraft = () => craft() !== null;
  const anchorRef = signal<ViewRef | null>(null);
  const statusText = () => {
    const gap = row().gapAfterCraft ?? 0;
    if (gap > 0) return `缺 ${gap}`;
    if (craft()?.enough) return "合成后足够";
    if (row().isMora || row().isExperience) return "已齐";
    return `需求 ${row().needed}`;
  };
  const statusColor = () => {
    if ((row().gapAfterCraft ?? 0) > 0) return p().warningInk;
    if (craft()?.enough) return p().warningBadgeInk;
    return p().mutedInk;
  };
  return (
    <View
      testID={`growth-summary-${row().id}`}
      style={{ width: 64, gap: SPACE_1, alignItems: "center", minWidth: 0 }}
    >
      <View
        onMouseEnter={() => {
          if (hasCraft()) props.onOpenCraft(anchorRef());
        }}
      >
        <Card
          nested
          testID={`growth-summary-${row().id}-trigger`}
          controlRef={(node) => anchorRef.set(node)}
          onPress={
            hasCraft()
              ? () => props.onOpenCraft(anchorRef())
              : undefined
          }
          accessibilityLabel={`${row().name} · 需求 ${row().needed} · 库存 ${row().available}${hasCraft() ? " · 合成换算" : ""}`}
          style={{
            padding: SPACE_1,
            width: "auto",
            position: "relative",
          }}
        >
          <ProfileItemImage
            icon={() => row().icon}
            testId={`growth-summary-icon-${row().id}`}
            size={52}
            rarity={row().rarity}
            accessibilityLabel={row().name}
          />
          <If when={hasCraft()}>
            <View
              testID={`growth-summary-craft-${row().id}`}
              style={{
                position: "absolute",
                right: 2,
                top: 2,
                paddingHorizontal: SPACE_1,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().warningBorder,
                backgroundColor: p().warningBadgeBg,
              }}
            >
              <Text
                style={{
                  fontSize: EYEBROW,
                  fontWeight: "600",
                  color: p().warningBadgeInk,
                }}
              >
                合
              </Text>
            </View>
          </If>
        </Card>
      </View>
      <Text
        testID={`growth-summary-status-${row().id}`}
        style={{
          fontSize: META,
          fontWeight:
            (row().gapAfterCraft ?? 0) > 0 || craft()?.enough
              ? "600"
              : "500",
          color: statusColor(),
          fontVariant: ["tabular-nums"],
          textAlign: "center",
          numberOfLines: 1,
        }}
      >
        {statusText()}
      </Text>
    </View>
  );
}

function GrowthPlanCard(props: {
  item: () => GrowthDashboardPlan;
  isDisabled: () => boolean;
  onToggleDisabled: (checked: boolean) => void;
  onOpen: () => void;
  onDelete: () => void;
  onStep: (
    index: number,
    delta: number,
    lower: number,
    upper: number,
  ) => void;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
}) {
  const item = () => props.item();
  return (
    <Card
      testID={planTestId(item().kind, item().key)}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        alignItems: "stretch",
        opacity: props.isDisabled() ? 0.6 : 1,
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
        <Icon markup={ICON_GRIP} color={p().mutedInk} size={16} />
        <ProfileAvatar
          icon={() => item().icon}
          size={44}
          testID={`${planTestId(item().kind, item().key)}-avatar`}
          accessibilityLabel={iconLabel(item().name, item().icon)}
        />
        <View
          style={{
            flex: 1,
            minWidth: 140,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Text
            testID={`${planTestId(item().kind, item().key)}-name`}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
            }}
          >
            {item().name}
          </Text>
          <PillBadge label={KIND_META[item().kind].subject} />
          <If when={item().ready}>
            <PillBadge
              testID={`${planTestId(item().kind, item().key)}-ready`}
              label="材料已齐备"
              tone="positive"
            />
          </If>
        </View>
        <ToggleSwitch
          testID={`${planTestId(item().kind, item().key)}-enabled`}
          label={`${item().name}启用`}
          compact
          checked={!props.isDisabled()}
          onChange={(checked) => props.onToggleDisabled(checked)}
        />
        <Button
          testID={`${planTestId(item().kind, item().key)}-open`}
          label="编辑"
          variant="secondary"
          onPress={props.onOpen}
        />
        <IconButton
          testID={`${planTestId(item().kind, item().key)}-delete`}
          icon={ICON_TRASH}
          label={`删除${item().name}计划`}
          tooltip="删除计划"
          size={28}
          onPress={props.onDelete}
        />
      </View>
      <GrowthStepBar
        kind={item().kind}
        name={() => item().name}
        current={() => item().current}
        target={() => item().target}
        testPrefix={planTestId(item().kind, item().key)}
        onStep={props.onStep}
      />
      <View
        testID={`${planTestId(item().kind, item().key)}-materials`}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <Each of={item().materials} key={(row) => String(row.id)}>
          {(row) => (
            <PlanMaterialCell
              item={item}
              row={row}
              onOpenCraft={props.onOpenCraft}
            />
          )}
        </Each>
        <If when={item().materials.length === 0}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>无需养成材料</Text>
        </If>
      </View>
    </Card>
  );
}

function PlanMaterialCell(props: {
  item: () => GrowthDashboardPlan;
  row: () => MaterialRow;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
}) {
  const row = () => props.row();
  const item = () => props.item();
  const craft = () => row().craft ?? null;
  const anchorRef = signal<ViewRef | null>(null);
  const statusText = () => {
    const gap = row().gapAfterCraft ?? 0;
    if (gap > 0) return `缺 ${gap}`;
    if (craft()?.enough) return "合成后足够";
    return `需求 ${row().needed ?? 0}`;
  };
  const statusColor = () => {
    if ((row().gapAfterCraft ?? 0) > 0) return p().warningInk;
    if (craft()?.enough) return p().warningBadgeInk;
    return p().mutedInk;
  };
  return (
    <View
      testID={`${planTestId(item().kind, item().key)}-material-${row().id}`}
      style={{ width: 72, gap: SPACE_1, alignItems: "center", minWidth: 0 }}
    >
      <View
        onMouseEnter={() => {
          if (craft()) {
            props.onOpenCraft(
              {
                testId: `${planTestId(item().kind, item().key)}-material-${row().id}`,
                craft: craft() as GrowthDashboardCraft,
                targetName: row().name ?? "",
                targetIcon: row().icon ?? null,
                targetRarity: row().rarity ?? 3,
              },
              anchorRef(),
            );
          }
        }}
      >
        <Card
          nested
          testID={`${planTestId(item().kind, item().key)}-material-${row().id}-trigger`}
          controlRef={(node) => anchorRef.set(node)}
          onPress={
            craft()
              ? () =>
                  props.onOpenCraft(
                    {
                      testId: `${planTestId(item().kind, item().key)}-material-${row().id}`,
                      craft: craft() as GrowthDashboardCraft,
                      targetName: row().name ?? "",
                      targetIcon: row().icon ?? null,
                      targetRarity: row().rarity ?? 3,
                    },
                    anchorRef(),
                  )
              : undefined
          }
          accessibilityLabel={`${row().name ?? "材料"} · ${statusText()}${craft() ? " · 合成换算" : ""}`}
          style={{ padding: SPACE_1, width: "auto", position: "relative" }}
        >
          <ProfileItemImage
            icon={() => row().icon ?? null}
            testId={`${planTestId(item().kind, item().key)}-material-icon-${row().id}`}
            size={52}
            rarity={row().rarity ?? 3}
            accessibilityLabel={row().name ?? "材料"}
          />
          <If when={craft() !== null}>
            <View
              testID={`${planTestId(item().kind, item().key)}-material-craft-${row().id}`}
              style={{
                position: "absolute",
                right: 2,
                top: 2,
                paddingHorizontal: SPACE_1,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().warningBorder,
                backgroundColor: p().warningBadgeBg,
              }}
            >
              <Text
                style={{
                  fontSize: EYEBROW,
                  fontWeight: "600",
                  color: p().warningBadgeInk,
                }}
              >
                合
              </Text>
            </View>
          </If>
        </Card>
      </View>
      <Text
        testID={`${planTestId(item().kind, item().key)}-material-status-${row().id}`}
        style={{
          fontSize: META,
          fontWeight:
            (row().gapAfterCraft ?? 0) > 0 || craft()?.enough ? "600" : "500",
          color: statusColor(),
          fontVariant: ["tabular-nums"],
          textAlign: "center",
          numberOfLines: 1,
        }}
      >
        {statusText()}
      </Text>
    </View>
  );
}

function CraftPopoverBody(props: { entry: () => ActiveCraft }) {
  const entry = () => props.entry();
  const craft = () => entry().craft;
  return (
    <View
      testID="growth-craft-detail"
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <ProfileItemImage
          icon={() => entry().targetIcon}
          testId="growth-craft-target-icon"
          size={36}
          rarity={entry().targetRarity}
          accessibilityLabel={entry().targetName}
        />
        <View style={{ flex: 1, minWidth: 0 }}>
          <Text style={{ fontSize: BODY, fontWeight: "600", color: p().ink }}>
            {entry().targetName}
          </Text>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`尚缺 ${craft().yield} · 合成后共有 ${craft().combinedHave}`}
          </Text>
        </View>
      </View>
      <Text
        testID="growth-craft-conversion"
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: BODY,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {craft().detail}
      </Text>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <ProfileItemImage
          icon={() => craft().sourceIcon}
          testId="growth-craft-source-icon"
          size={32}
          rarity={craft().sourceRarity}
          accessibilityLabel={craft().sourceName}
        />
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: META,
            color: p().bodyInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`${craft().sourceName} · 消耗 ×${craft().consume} · 库存 ${craft().sourceHave}`}
        </Text>
      </View>
    </View>
  );
}

function ProgressFieldRow(props: {
  prefix: string;
  stateKey: "current" | "target";
  stateLabel: string;
  plan: () => SelectedPlan;
  onUpdate: (index: number, value: string) => void;
  onAdjust: (index: number, delta: number) => void;
}) {
  const plan = () => props.plan();
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "flex-start",
        gap: SPACE_2,
      }}
    >
      <Each of={plan().fieldKeys} key={(key) => key}>
        {(key, index) => {
          const label = () =>
            `${props.stateLabel}${plan().fieldLabels[index()]}`;
          const testID = `${props.prefix}-${props.stateKey}-${key()}`;
          const labelText = () => label();
          return (
            <CompactField
              label={labelText()}
              testID={`${testID}-field`}
              labelTestID={`${testID}-label`}
            >
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                }}
              >
                <IconButton
                  testID={`${testID}-minus`}
                  icon={ICON_MINUS}
                  label={`${labelText()}减一`}
                  tooltip="减一"
                  size={28}
                  onPress={() => props.onAdjust(index(), -1)}
                />
                <TextInput
                  testID={testID}
                  accessibilityLabel={labelText()}
                  placeholder={labelText()}
                  value={plan()[props.stateKey][index()]}
                  onChange={({ value }) => props.onUpdate(index(), value)}
                  style={{ width: 64 }}
                />
                <IconButton
                  testID={`${testID}-plus`}
                  icon={ICON_PLUS}
                  label={`${labelText()}加一`}
                  tooltip="加一"
                  size={28}
                  onPress={() => props.onAdjust(index(), 1)}
                />
              </View>
            </CompactField>
          );
        }}
      </Each>
    </View>
  );
}

function StockSource(props: {
  stock: () => GrowthStock;
  onNavigate: (page: PageKey) => void;
}) {
  const stock = () => props.stock();
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
      <If
        when={stock().state === "available"}
        else={
          <If
            when={stock().state === "empty"}
            else={
              <AlertBanner
                testID="growth-stock-error"
                tone="danger"
                message={stock().error ?? ""}
              />
            }
          >
            <View
              style={{
                width: "100%",
                minWidth: 0,
                alignItems: "flex-start",
                gap: SPACE_1,
              }}
            >
              <View testID="growth-stock-empty">
                <Text
                  style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
                >
                  {stock().emptyTitle ?? ""}
                </Text>
              </View>
              <If when={stock().emptyHint}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>
                  {stock().emptyHint ?? ""}
                </Text>
              </If>
              <Button
                label={stock().actionLabel ?? "前往背包仓库"}
                variant="secondary"
                onPress={() => props.onNavigate("inventory")}
              />
            </View>
          </If>
        }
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
          <PropertyRow
            variant="compact"
            testID="growth-stock-captured-at"
            label={stock().capturedLabel ?? "采集时间"}
            value={stock().capturedValue ?? ""}
          />
          <If when={stock().staleLabel || null}>
            {(label) => (
              <PillBadge
                testID="growth-stock-stale"
                label={label()}
                tone="warning"
              />
            )}
          </If>
        </View>
      </If>
    </View>
  );
}

function MaterialLinkButton(props: { link: () => MaterialLink }) {
  const link = () => props.link();
  return (
    <Button
      testID={link().testId}
      label={link().linkLabel}
      variant="secondary"
      onPress={() =>
        openEncyclopediaDetail(
          { category: link().category, slug: link().slug },
          { trailName: link().name },
        )
      }
    />
  );
}

function GrowthMaterials(props: {
  rows: () => MaterialRow[];
  noMaterials: () => boolean;
  experience: () => GrowthExperience | null;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
}) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.noMaterials()}>
        <Text style={{ fontSize: META, color: p().mutedInk }}>无需养成材料</Text>
      </If>
      <View
        testID="growth-preview-materials"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <Each of={props.rows()} key={(row) => row.id}>
          {(row) => (
            <GrowthMaterialCard
              row={row}
              onOpenCraft={props.onOpenCraft}
            />
          )}
        </Each>
      </View>
      <If when={props.experience()}>
        {(experience) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Each
              of={experience().properties}
              key={(property) => property.label}
            >
              {(property) => (
                <PropertyRow
                  variant="compact"
                  label={property().label}
                  value={property().value}
                />
              )}
            </Each>
            <If when={experience().instruction}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                {experience().instruction}
              </Text>
            </If>
            <View
              testID="growth-experience-list"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "flex-start",
                gap: SPACE_3,
              }}
            >
              <Each of={experience().rows} key={(row) => row.id}>
                {(row) => (
                  <View
                    testID={row().testId}
                    style={{
                      gap: SPACE_1,
                      minWidth: 140,
                      alignItems: "flex-start",
                    }}
                  >
                    <View
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_2,
                      }}
                    >
                      <ProfileItemImage
                        icon={() => row().icon ?? null}
                        testId={`${row().testId}-icon`}
                        size={40}
                        rarity={row().rarity ?? 3}
                        accessibilityLabel={row().name ?? ""}
                      />
                      <View style={{ gap: SPACE_1, minWidth: 0 }}>
                        <Text
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {row().line}
                        </Text>
                        <If when={row().link}>
                          {(link) => <MaterialLinkButton link={link} />}
                        </If>
                      </View>
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}

function GrowthMaterialCard(props: {
  row: () => MaterialRow;
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
}) {
  const row = () => props.row();
  const craft = () => row().craft ?? null;
  const anchorRef = signal<ViewRef | null>(null);
  const openCraft = () => {
    const value = craft();
    if (!value) return;
    props.onOpenCraft(
      {
        testId: row().testId,
        craft: value,
        targetName: row().name ?? "",
        targetIcon: row().icon ?? null,
        targetRarity: row().rarity ?? 3,
      },
      anchorRef(),
    );
  };
  return (
    <View
      testID={row().testId}
      style={{ gap: SPACE_1, minWidth: 0, width: 164 }}
    >
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
        onMouseEnter={() => {
          if (craft()) openCraft();
        }}
      >
        <Card
          nested
          testID={`${row().testId}-trigger`}
          controlRef={(node) => anchorRef.set(node)}
          onPress={craft() ? openCraft : undefined}
          accessibilityLabel={`${row().name ?? "材料"}${craft() ? "合成换算" : ""}`}
          style={{ padding: SPACE_1, width: "auto", position: "relative" }}
        >
          <ProfileItemImage
            icon={() => row().icon ?? null}
            testId={`${row().testId}-icon`}
            size={52}
            rarity={row().rarity ?? 3}
            accessibilityLabel={row().name ?? "材料"}
          />
          <If when={craft() !== null}>
            <View
              testID={`${row().testId}-craft`}
              style={{
                position: "absolute",
                right: 2,
                top: 2,
                paddingHorizontal: SPACE_1,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().warningBorder,
                backgroundColor: p().warningBadgeBg,
              }}
            >
              <Text
                style={{
                  fontSize: EYEBROW,
                  fontWeight: "600",
                  color: p().warningBadgeInk,
                }}
              >
                合
              </Text>
            </View>
          </If>
        </Card>
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <Text
            style={{
              fontSize: BODY,
              fontWeight: "500",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {row().name ?? ""}
          </Text>
          <Text
            style={{
              fontSize: META,
              color:
                (row().gapAfterCraft ?? 0) > 0 ? p().warningInk : p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {(row().gapAfterCraft ?? 0) > 0
              ? `需求 ${row().needed ?? 0} · 库存 ${row().available ?? 0} · 缺口 ${row().gapAfterCraft ?? 0}`
              : craft()?.enough === true
                ? `需求 ${row().needed ?? 0} · 库存 ${row().available ?? 0} · 合成后足够`
                : `需求 ${row().needed ?? 0} · 库存 ${row().available ?? 0} · 充足`}
          </Text>
        </View>
      </View>
      <If when={row().link}>
        {(link) => <MaterialLinkButton link={link} />}
      </If>
    </View>
  );
}
