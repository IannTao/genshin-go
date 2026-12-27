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
  ICON_GRIP,
  ICON_MINUS,
  ICON_PLUS,
  ICON_REFRESH,
} from "../design/icons";
import {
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
}

interface ActiveCraft {
  testId: string;
  craft: GrowthDashboardCraft;
  targetName: string;
  targetIcon: IconRef | null;
  targetRarity: number;
}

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
      const response = growthEditor("character", focus, uid);
      if (response.ok) {
        selected.set({
          kind: "character",
          key: focus,
          name: response.name ?? focus,
          description: response.description ?? "",
          current: [...response.current],
          target: [...response.target],
          fieldKeys: [...response.fieldKeys],
          fieldLabels: [...response.fieldLabels],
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

  const currentPlans = computed(() => plans()[kind()]);
  const currentDashboardPlans = computed<GrowthDashboardPlan[]>(
    () => dashboard().plans[kind()] ?? [],
  );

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

  const selectedDashboardPlan = () => {
    const plan = selected();
    if (!plan) return null;
    return currentDashboardPlans().find((item) => item.key === plan.key) ?? null;
  };

  const openPlan = (targetKind: GrowthKind, key: string) => {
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
    selected.set({
      kind: targetKind,
      key,
      name: response.name ?? key,
      description: response.description ?? "",
      current: [...response.current],
      target: [...response.target],
      fieldKeys: [...response.fieldKeys],
      fieldLabels: [...response.fieldLabels],
    });
    notice.set(null);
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
      plans.set({
        character: growthPlans("character", uid),
        weapon: growthPlans("weapon", uid),
      });
      dashboard.set(growthDashboard(uid));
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
      plans.set({
        character: growthPlans("character", uid),
        weapon: growthPlans("weapon", uid),
      });
      dashboard.set(growthDashboard(uid));
      if (selected()?.kind === plan.kind && selected()?.key === plan.key) {
        selected.set(null);
      }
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

  const selectedDayInfo = () => {
    const days = dashboard().today.weekdays;
    const index = selectedDay() ?? dashboard().today.weekday;
    return days.find((item) => item.index === index) ?? null;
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
              >
                <If
                  when={dashboard().upgradeable.length > 0}
                  else={
                    <Text
                      testID="growth-upgradeable-empty"
                      style={{ fontSize: BODY, color: p().mutedInk }}
                    >
                      暂无就绪的可升级项
                    </Text>
                  }
                >
                  <Each
                    of={dashboard().upgradeable}
                    key={(item) => `${item.kind}:${item.key}`}
                  >
                    {(item) => (
                      <View
                        testID={`growth-upgradeable-${item().kind}-${item().key}`}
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
                        <Button
                          testID={`growth-upgradeable-open-${item().key}`}
                          label="查看"
                          variant="secondary"
                          onPress={() => openPlan(item().kind, item().key)}
                        />
                      </View>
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
              >
                <Checkbox
                  testID="growth-summary-only-short"
                  label="仅显示不足"
                  checked={onlyShort()}
                  onChange={(checked) => onlyShort.set(checked)}
                />
                <If
                  when={summaryRows().length > 0}
                  else={
                    <Text
                      testID="growth-summary-empty"
                      style={{ fontSize: META, color: p().mutedInk }}
                    >
                      暂无缺口材料
                    </Text>
                  }
                >
                  <View
                    testID="growth-summary-grid"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fill, minmax(76px, 1fr))",
                      gap: SPACE_2,
                    }}
                  >
                    <Each of={summaryRows()} key={(row) => String(row.id)}>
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
              </ProfileSectionCard>
            </View>

            <View
              testID="growth-right-column"
              style={{ flex: 1, minWidth: 360, minHeight: 0, gap: SPACE_3 }}
            >
              <SegmentedControl
                label="养成计划类型"
                testID="growth-tab"
                value={kind()}
                options={[
                  { value: "character", label: "角色养成计划" },
                  { value: "weapon", label: "武器养成计划" },
                ]}
                onChange={(value) => kind.set(value as GrowthKind)}
              />
              <If
                when={currentPlans().total === 0}
                else={
                  <View
                    testID="growth-plan-cards"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                  >
                    <Each
                      of={currentDashboardPlans()}
                      key={(item) => item.key}
                    >
                      {(item) => (
                        <GrowthPlanCard
                          item={item}
                          isDisabled={() => disabled(item())}
                          onToggleDisabled={(checked) =>
                            toggleDisabled(item(), checked)
                          }
                          onOpen={() => openPlan(item().kind, item().key)}
                          onDelete={() => deletingPlan.set(item())}
                          onOpenCraft={openCraft}
                        />
                      )}
                    </Each>
                  </View>
                }
              >
                <EmptyState
                  testID="growth-plan-empty"
                  title={`暂无${meta().subject}养成计划`}
                  action={
                    <Button
                      testID="growth-plan-empty-add"
                      label={`添加${meta().subject}`}
                      variant="primary"
                      onPress={() => growthSearchRef()?.focus()}
                    />
                  }
                />
              </If>

              <If when={selected()}>
                {(plan) => (
                  <ProfileSectionCard
                    testID="profile-growth-editor"
                    title={`${plan().name}的养成计划`}
                    titleTestID="profile-growth-editor-title"
                    gap={SPACE_3}
                    actions={
                      <View
                        style={{
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "center",
                          gap: SPACE_2,
                        }}
                      >
                        <If
                          when={
                            selectedDashboardPlan()?.ready ||
                            preview()?.upgradeable ||
                            false
                          }
                        >
                          <PillBadge label="可升级" tone="positive" />
                        </If>
                      </View>
                    }
                  >
                    <Text
                      style={{
                        width: "100%",
                        minWidth: 0,
                        fontSize: BODY,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {`UID ${activeUid()} · ${meta().subject}`}
                    </Text>
                    <ProfileNestedCard testID="profile-growth-progress">
                      <ProgressFieldRow
                        prefix={meta().prefix}
                        stateKey="current"
                        stateLabel="当前"
                        plan={plan}
                        onUpdate={(index, value) =>
                          updateField("current", index, value)
                        }
                        onAdjust={(index, delta) =>
                          adjustField("current", index, delta)
                        }
                      />
                      <Hairline />
                      <ProgressFieldRow
                        prefix={meta().prefix}
                        stateKey="target"
                        stateLabel="目标"
                        plan={plan}
                        onUpdate={(index, value) =>
                          updateField("target", index, value)
                        }
                        onAdjust={(index, delta) =>
                          adjustField("target", index, delta)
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
                            onPress={syncFromRoster}
                          />
                        </View>
                      </If>
                    </ProfileNestedCard>
                    <If when={preview()}>
                      {(pv) => (
                        <ProfileNestedCard testID="profile-growth-preview" gap={SPACE_3}>
                          <If when={pv().stock}>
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
                              onOpenCraft={openCraft}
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
                        onPress={savePlan}
                      />
                      <Button
                        testID="growth-close-editor"
                        label="关闭计划编辑"
                        variant="secondary"
                        onPress={() => {
                          selected.set(null);
                          notice.set(null);
                        }}
                      />
                    </View>
                    <NoticeBanner notice={notice()} />
                  </ProfileSectionCard>
                )}
              </If>

              <ProfileSectionCard
                testID="growth-picker"
                title={`添加${meta().subject}`}
                gap={SPACE_2}
              >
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
                                    onPress={() => openPlan(kind(), item().key)}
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
  return (
    <View
      testID={`growth-summary-${row().id}`}
      style={{ gap: SPACE_1, alignItems: "center", minWidth: 0 }}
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
          accessibilityLabel={
            hasCraft()
              ? `${row().name}合成换算`
              : row().name
          }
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
          <If when={hasCraft() && craft()?.enough}>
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
        style={{
          fontSize: META,
          color: p().bodyInk,
          fontVariant: ["tabular-nums"],
          textAlign: "center",
        }}
      >
        {row().name}
      </Text>
      <Text
        style={{
          fontSize: EYEBROW,
          fontWeight: "500",
          color:
            row().gapAfterCraft > 0 ? p().warningInk : p().mutedInk,
          fontVariant: ["tabular-nums"],
          textAlign: "center",
        }}
      >
        {row().gapAfterCraft > 0
          ? `缺 ${row().gapAfterCraft}`
          : craft()?.enough
            ? "合成后足够"
            : `充足 ${row().available}`}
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
  onOpenCraft: (entry: ActiveCraft, anchor: ViewRef | null) => void;
}) {
  const item = () => props.item();
  return (
    <Card
      testID={planTestId(item().kind, item().key)}
      accessibilityLabel={`编辑${item().name}养成计划`}
      onPress={props.onOpen}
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
        <View style={{ flex: 1, minWidth: 140, gap: SPACE_1 }}>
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
          <Text
            testID={`${planTestId(item().kind, item().key)}-progress`}
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {item().currentLine}
          </Text>
        </View>
        <If when={item().ready}>
          <PillBadge label="可升级" tone="positive" />
        </If>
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
        <Button
          testID={`${planTestId(item().kind, item().key)}-delete`}
          label="删除"
          variant="dangerQuiet"
          onPress={props.onDelete}
        />
      </View>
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
  return (
    <View
      testID={`${planTestId(item().kind, item().key)}-material-${row().id}`}
      style={{ width: 76, gap: SPACE_1, alignItems: "center" }}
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
          accessibilityLabel={`${row().name ?? "材料"}${craft() ? "合成换算" : ""}`}
          style={{ padding: SPACE_1, width: "auto", position: "relative" }}
        >
          <ProfileItemImage
            icon={() => row().icon ?? null}
            testId={`${planTestId(item().kind, item().key)}-material-icon-${row().id}`}
            size={52}
            rarity={row().rarity ?? 3}
            accessibilityLabel={row().name ?? "材料"}
          />
          <If when={craft()?.enough === true}>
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
        style={{
          fontSize: META,
          color: p().bodyInk,
          fontVariant: ["tabular-nums"],
          textAlign: "center",
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {row().name ?? ""}
      </Text>
      <Text
        style={{
          fontSize: EYEBROW,
          fontWeight: "500",
          color:
            (row().gapAfterCraft ?? 0) > 0 ? p().warningInk : p().mutedInk,
          fontVariant: ["tabular-nums"],
          textAlign: "center",
        }}
      >
        {craft()?.enough === true
          ? "合成后足够"
          : `${row().needed ?? 0}/${row().available ?? 0}`}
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
          <If when={craft()?.enough === true}>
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
