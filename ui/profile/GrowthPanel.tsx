//! Character and weapon growth planners over the native profile bridge.

import { Input } from "nsh/base";
import { Text, View, computed, effect, signal, untracked } from "nsh";
import { AlertBanner, Button, CardHeading, PillBadge, SegmentedControl } from "../design/components";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import {
  growthEditor,
  growthPlans,
  growthPreview,
  growthSave,
  growthSearch,
} from "./bridge";
import {
  EmptyState,
  NoticeBanner,
  PagerRow,
  PropertyLine,
  SMALL_BUTTON_STYLE,
  inputStyle,
} from "./parts";
import type {
  GrowthExperience,
  GrowthKind,
  GrowthPlansResponse,
  GrowthPreviewResponse,
  GrowthSearchResponse,
  GrowthStock,
  MaterialLink,
  MaterialRow,
  ProfileNotice,
  ProfileSnapshot,
} from "./types";

interface GrowthPanelProps {
  snapshot: () => ProfileSnapshot;
  onNavigate: (page: PageKey) => void;
}

interface KindMeta {
  subject: string;
  prefix: string;
  emptyStep: string;
  searchPlaceholder: string;
}

const KIND_META: Record<GrowthKind, KindMeta> = {
  character: {
    subject: "角色",
    prefix: "growth",
    emptyStep: "在下方搜索角色名称或 ID，点击「规划」填写等级、突破与天赋后保存。",
    searchPlaceholder: "搜索角色名称或 ID",
  },
  weapon: {
    subject: "武器",
    prefix: "weapon-growth",
    emptyStep: "在下方搜索武器名称或 ID，点击「规划」填写等级与突破阶段后保存。",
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

interface PlanPage {
  pageSize: number;
  total: number;
  pages: number;
  page: number;
  items: GrowthPlansResponse["items"];
}

function emptyPlans(kind: GrowthKind): GrowthPlansResponse {
  return { ok: true, kind, items: [], total: 0, pageSize: 8 };
}

export function GrowthPanel(props: GrowthPanelProps) {
  const activeUid = signal<string | null>(null);
  const kind = signal<GrowthKind>("character");
  const characterQuery = signal("");
  const weaponQuery = signal("");
  const characterSearchPage = signal(0);
  const weaponSearchPage = signal(0);
  const characterPlanPage = signal(0);
  const weaponPlanPage = signal(0);
  const plans = signal<Record<GrowthKind, GrowthPlansResponse>>({
    character: emptyPlans("character"),
    weapon: emptyPlans("weapon"),
  });
  const selected = signal<SelectedPlan | null>(null);
  const notice = signal<ProfileNotice | null>(null);

  effect(() => {
    const snap = props.snapshot();
    const uid = snap.activeUid;
    const nextPlans = uid
      ? {
          character: growthPlans("character", uid),
          weapon: growthPlans("weapon", uid),
        }
      : {
          character: emptyPlans("character"),
          weapon: emptyPlans("weapon"),
        };
    snap.roleData.growth;
    snap.roleData.inventory;
    snap.roleData.roster;
    untracked(() => {
      activeUid.set(uid);
      plans.set(nextPlans);
    });
  });

  effect(() => {
    activeUid();
    kind();
    untracked(() => {
      selected.set(null);
      notice.set(null);
      characterSearchPage.set(0);
      weaponSearchPage.set(0);
      characterPlanPage.set(0);
      weaponPlanPage.set(0);
    });
  });

  const meta = computed(() => KIND_META[kind()]);
  const searchPage = computed(() =>
    kind() === "character" ? characterSearchPage() : weaponSearchPage(),
  );
  const planPage = computed(() =>
    kind() === "character" ? characterPlanPage() : weaponPlanPage(),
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
  const setPlanPage = (page: number) => {
    if (kind() === "character") characterPlanPage.set(page);
    else weaponPlanPage.set(page);
  };

  const search = computed<GrowthSearchResponse>(() => {
    props.snapshot().activeUid;
    return growthSearch(kind(), queryValue(), searchPage());
  });

  const currentPlans = computed(() => plans()[kind()]);
  const planData = computed<PlanPage>(() => {
    const response = currentPlans();
    const pageSize = response.pageSize ?? 8;
    const total = response.items.length;
    const pages = Math.max(1, Math.ceil(total / pageSize));
    const page = Math.min(planPage(), pages - 1);
    return {
      pageSize,
      total,
      pages,
      page,
      items: response.items.slice(page * pageSize, (page + 1) * pageSize),
    };
  });

  const preview = computed<GrowthPreviewResponse | null>(() => {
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
    }
  };

  return (
    <View
      testID="profile-growth-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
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
        when={activeUid()}
        else={
          <EmptyState
            title={`尚未选择游戏 UID，暂无${meta().subject}养成计划`}
            description={`下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，即可为该 UID 创建${meta().subject}养成计划。`}
          />
        }
      >
        {(uid) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <View
              testID="profile-growth-planner"
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <Text
                style={{
                  fontSize: CARD_HEADING,
                  fontWeight: "600",
                  color: p().ink,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`UID ${uid()} 的${meta().subject}养成计划`}
              </Text>
              <If when={selected()}>
                {(plan) => (
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                    <CardHeading>{`${plan().name}的养成计划`}</CardHeading>
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      {plan().description}
                    </Text>
                    <ProgressFieldRow
                      prefix={meta().prefix}
                      stateKey="current"
                      stateLabel="当前"
                      plan={plan}
                      onUpdate={(index, value) =>
                        updateField("current", index, value)
                      }
                    />
                    <ProgressFieldRow
                      prefix={meta().prefix}
                      stateKey="target"
                      stateLabel="目标"
                      plan={plan}
                      onUpdate={(index, value) =>
                        updateField("target", index, value)
                      }
                    />
                    <If when={preview()}>
                      {(pv) => (
                        <View
                          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                        >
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
                              <AlertBanner
                                tone="danger"
                                message={error() ?? ""}
                              />
                            )}
                          </If>
                          <If when={!pv().error}>
                            <GrowthMaterials
                              rows={() => pv().materials ?? []}
                              noMaterials={() => pv().noMaterials ?? false}
                              experience={() => pv().experience ?? null}
                            />
                          </If>
                        </View>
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
                        label="保存养成计划"
                        variant="secondary"
                        onPress={savePlan}
                      />
                      <Button
                        label="关闭计划编辑"
                        variant="secondary"
                        onPress={() => {
                          selected.set(null);
                          notice.set(null);
                        }}
                      />
                    </View>
                    <NoticeBanner notice={notice} />
                  </View>
                )}
              </If>
              <If
                when={planData().total === 0}
                else={
                  <View
                    testID="growth-saved-plans"
                    style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                  >
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        flexWrap: "wrap",
                        gap: SPACE_2,
                      }}
                    >
                      <Each of={planData().items} key={(item) => item.key}>
                        {(item) => (
                          <Button
                            testID={item().testId}
                            label={item().label}
                            variant="secondary"
                            onPress={() => openPlan(kind(), item().key)}
                          />
                        )}
                      </Each>
                    </View>
                    <If when={planData().pages > 1}>
                      <PagerRow
                        testID="growth-plan-pager"
                        statusTestID="growth-plan-status"
                        status={`第 ${planData().page + 1} / ${planData().pages} 页 · 共 ${planData().total} 项`}
                        previous={
                          planData().page > 0
                            ? {
                                label: "上一页计划",
                                testID: "growth-plan-prev",
                                onPress: () =>
                                  setPlanPage(planData().page - 1),
                              }
                            : undefined
                        }
                        next={
                          planData().page + 1 < planData().pages
                            ? {
                                label: "下一页计划",
                                testID: "growth-plan-next",
                                onPress: () =>
                                  setPlanPage(planData().page + 1),
                              }
                            : undefined
                        }
                      />
                    </If>
                  </View>
                }
              >
                <EmptyState
                  title={`暂无${meta().subject}养成计划`}
                  description={`UID ${uid()} 暂无${meta().subject}养成计划。下一步：${meta().emptyStep}`}
                />
              </If>
            </View>
            <View
              testID="growth-picker"
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <Input
                testID={`${meta().prefix}-search`}
                accessibilityLabel={meta().searchPlaceholder}
                placeholder={meta().searchPlaceholder}
                value={queryValue()}
                onChange={({ value }) => setQuery(value)}
                style={inputStyle(320)}
                focusStyle={{ borderColor: p().focusRing }}
              />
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
                    <View
                      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                    >
                      <View
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          flexWrap: "wrap",
                          gap: SPACE_2,
                        }}
                      >
                        <Each of={search().items} key={(item) => item.key}>
                          {(item) => (
                            <Button
                              label={item().label}
                              variant="secondary"
                              onPress={() => openPlan(kind(), item().key)}
                            />
                          )}
                        </Each>
                      </View>
                      <If when={(search().pageCount ?? 1) > 1}>
                        <PagerRow
                          testID={`${meta().prefix}-picker-pager`}
                          statusTestID={`${meta().prefix}-picker-page-status`}
                          status={`第 ${(search().page ?? 0) + 1} / ${search().pageCount ?? 1} 页`}
                          previous={
                            (search().page ?? 0) > 0
                              ? {
                                  label: `上一页${meta().subject}`,
                                  testID: `${meta().prefix}-picker-prev`,
                                  onPress: () =>
                                    setSearchPage((search().page ?? 0) - 1),
                                }
                              : undefined
                          }
                          next={
                            (search().page ?? 0) + 1 <
                            (search().pageCount ?? 1)
                              ? {
                                  label: `下一页${meta().subject}`,
                                  testID: `${meta().prefix}-picker-next`,
                                  onPress: () =>
                                    setSearchPage((search().page ?? 0) + 1),
                                }
                              : undefined
                          }
                        />
                      </If>
                    </View>
                  }
                >
                  <EmptyState
                    title={`没有匹配的${meta().subject}`}
                    description="可以调整名称或 ID 关键词后重试。"
                    action={
                      queryValue().trim().length > 0 ? (
                        <Button
                          label="清除搜索"
                          variant="secondary"
                          onPress={() => setQuery("")}
                        />
                      ) : undefined
                    }
                  />
                </If>
              </If>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}

function ProgressFieldRow(props: {
  prefix: string;
  stateKey: "current" | "target";
  stateLabel: string;
  plan: () => SelectedPlan;
  onUpdate: (index: number, value: string) => void;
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
          return (
            <View style={{ gap: SPACE_1, minWidth: 0 }}>
              <Text
                style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
              >
                {label()}
              </Text>
              <Input
                testID={`${props.prefix}-${props.stateKey}-${key()}`}
                accessibilityLabel={label()}
                placeholder={label()}
                value={plan()[props.stateKey][index()]}
                onChange={({ value }) => props.onUpdate(index(), value)}
                style={inputStyle(112)}
                focusStyle={{ borderColor: p().focusRing }}
              />
            </View>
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
      <PropertyLine
        testID="growth-stock-source"
        label={stock().sourceLabel}
        value={stock().sourceValue}
      />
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
              <Text style={{ fontSize: META, color: p().mutedInk }}>
                {stock().emptyHint ?? ""}
              </Text>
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
          <PropertyLine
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
      style={SMALL_BUTTON_STYLE}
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
}) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <If when={props.noMaterials()}>
        <Text style={{ fontSize: META, color: p().mutedInk }}>无需养成材料</Text>
      </If>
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
        <Each of={props.rows()} key={(row) => row.id}>
          {(row) => (
            <View testID={row().testId} style={{ gap: SPACE_1, minWidth: 0 }}>
              <Text
                style={{
                  fontSize: BODY,
                  color: p().bodyInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {row().line}
              </Text>
              <If when={row().link}>
                {(link) => <MaterialLinkButton link={link} />}
              </If>
            </View>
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
                <PropertyLine
                  label={property().label}
                  value={property().value}
                />
              )}
            </Each>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {experience().instruction}
            </Text>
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
              <Each of={experience().rows} key={(row) => row.id}>
                {(row) => (
                  <View
                    testID={row().testId}
                    style={{ gap: SPACE_1, minWidth: 0 }}
                  >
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
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}
