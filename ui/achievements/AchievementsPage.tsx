//! TSX achievement workbench: master-detail collection directory, 4-cell KPI
//! strip, single-row toolbar with hidden/commission filters, collapsible
//! multi-stage groups and an on-demand 368px detail drawer.

import type { ViewRef } from "nsh";
import { Scroll, Text, View, computed, effect, keymap, linkedSignal, reduceMotion, signal, windowSize } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  ConfirmDialog,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  InlineField,
  ModalDialog,
  PageHeader,
  Pagination,
  SegmentedControl,
  SelectControl,
  SubtleCell,
  TextInput,
  ToolbarCard,
  ToolbarGroup,
} from "../design/components";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_7,
  TOOLBAR_SEARCH_WIDTH,
  TOOLBAR_SORT_WIDTH,
  TOOLBAR_VERSION_WIDTH,
} from "../design/spacing";
import { ICON_COMMISSION, ICON_EYE_OFF, ICON_HEART } from "../design/icons";
import { p } from "../design/tokens";
import { asTone, type Notice } from "../design/tone";
import { BODY, META } from "../design/typography";
import {
  MOTION_DRAWER_ENTER_MS,
  MOTION_DRAWER_EXIT_MS,
  MOTION_NONE_MS,
} from "../design/motion";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { EncyclopediaLinkRef as LinkRef } from "genshin-go/native";
import { pushNotification } from "../shell/notifications";
import { AchievementsBridge } from "genshin-go/native";
import type {
  AchievementBrowseResponse,
  AchievementCollectionItem,
  AchievementGroupProjection,
  AchievementRowProjection,
} from "genshin-go/native";
import {
  AchievementDrawer,
  AchievementGroupView,
  AchievementIcon,
  CollectionSidebar,
  CollectionSwitch,
  KpiStrip,
  PrimogemAmount,
  type CollectionQuickKind,
} from "./parts";

type AchievementNotice = Notice;
export interface AchievementsPageProps {
  active: () => boolean;
  uid: () => string | null;
  onOpenAccount: () => void;
  onOpenCapture?: () => void;
}

interface FilterState {
  category: "all" | "outside" | number;
  version: string | null;
  completed: boolean | null;
  hiddenOnly: boolean;
  commissionOnly: boolean;
  sort: "catalog" | "incomplete" | "rewardDesc" | "versionDesc";
}

const DEFAULT_FILTERS: FilterState = {
  category: "all",
  version: null,
  completed: null,
  hiddenOnly: false,
  commissionOnly: false,
  sort: "catalog",
};

const PAGE_SIZE = 30;
// Inline third column keeps at least ~560px for the main workbench after the
// 296px directory, 368px drawer and 24px gaps + shell padding are reserved.
const INLINE_DRAWER_MIN_WIDTH = 1304;

const SORT_OPTIONS = [
  { value: "catalog", label: "默认目录序" },
  { value: "incomplete", label: "未完成优先" },
  { value: "rewardDesc", label: "原石从高到低" },
  { value: "versionDesc", label: "版本从新到旧" },
] as const;

const STATUS_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "incomplete", label: "未完成" },
  { value: "complete", label: "已完成" },
] as const;

interface ImportPreview {
  uid: string;
  summary?: string;
  overlap?: string;
  error?: string;
  added?: number;
  updated?: number;
  unchanged?: number;
  duplicates?: number;
  conflicts?: number;
  hasChanges?: boolean;
}

interface PendingImport {
  token: number;
  recordCount: number;
  declaredUid: string | null;
  declaredMissing: boolean;
  uids: string[];
  previews: ImportPreview[];
  selectedUid: string | null;
}

function pushReceipt(
  notice: AchievementNotice,
  successTitle: string,
  failureTitle: string,
  testID: string,
) {
  pushNotification({
    tone: asTone(notice.tone),
    title:
      notice.tone === "danger" || notice.tone === "warning"
        ? failureTitle
        : successTitle,
    message: notice.message,
    source: "achievements",
    testID,
  });
}

function collectionItemMatches(
  item: AchievementCollectionItem,
  query: string,
  kind: CollectionQuickKind,
): boolean {
  if (query !== "" && !item.name.toLowerCase().includes(query)) return false;
  if (kind === "all") return true;
  if (kind === "incomplete") return (item.completed ?? 0) < (item.total ?? 0);
  return item.kind === kind;
}

export function AchievementsPage(props: AchievementsPageProps) {
  const width = signal(1040);
  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const inlineDrawer = computed(() => width() >= INLINE_DRAWER_MIN_WIDTH);
  const query = linkedSignal(() => {
    props.uid();
    return "";
  });
  const filters = linkedSignal<FilterState>(() => {
    props.uid();
    return { ...DEFAULT_FILTERS };
  });
  const page = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const collectionSearch = linkedSignal(() => {
    props.uid();
    return "";
  });
  const collectionKind = linkedSignal<CollectionQuickKind>(() => {
    props.uid();
    return "all";
  });
  const selectorOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const expandedOverrides = linkedSignal<Record<number, boolean>>(() => {
    props.uid();
    return {};
  });
  const selectedRowId = linkedSignal<number | null>(() => {
    props.uid();
    return null;
  });
  const drawerRow = signal<AchievementRowProjection | null>(null);
  const drawerGroup = signal<AchievementGroupProjection | null>(null);
  const drawerMounted = signal(false);
  const revision = signal(0);
  const importOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const importPath = linkedSignal(() => {
    props.uid();
    return "";
  });
  const pendingImport = linkedSignal<PendingImport | null>(() => {
    props.uid();
    return null;
  });
  const pendingBatch = linkedSignal<{
    name: string;
    completed: boolean;
    targets: number[];
  } | null>(() => {
    props.uid();
    return null;
  });
  let importButton: ViewRef | null = null;
  let batchTrigger: ViewRef | null = null;

  const data = computed<AchievementBrowseResponse | null>(() => {
    if (!props.active()) return null;
    props.uid();
    revision();
    return AchievementsBridge.browse({
      query: query(),
      filters: {
        category: String(filters().category),
        version: filters().version,
        completed: filters().completed,
        hiddenOnly: filters().hiddenOnly,
        commissionOnly: filters().commissionOnly,
        sort: filters().sort,
      },
      page: page(),
      pageSize: PAGE_SIZE,
    });
  });

  const resetPaging = () => {
    page.set(0);
  };

  const clearSelection = () => {
    selectedRowId.set(null);
  };

  const changeFilter = (update: (current: FilterState) => FilterState) => {
    filters.update((current) => update(current));
    resetPaging();
    selectorOpen.set(false);
    expandedOverrides.set({});
    clearSelection();
  };

  const resetAllFilters = () => {
    query.set("");
    filters.set({ ...DEFAULT_FILTERS, category: filters().category });
    resetPaging();
    selectorOpen.set(false);
    expandedOverrides.set({});
    clearSelection();
  };

  const selectCategory = (category: "all" | "outside" | number) => {
    changeFilter((current) => ({ ...current, category }));
    selectorOpen.set(false);
  };

  const applyToggle = (ids: number[], completed: boolean) => {
    AchievementsBridge.toggle({ changes: ids.map((id) => ({ id, completed })) })
      .then((response) => {
        if (!response.ok) {
          pushReceipt(
            response.message ?? { tone: "danger", message: "保存成就失败" },
            "成就进度已保存",
            "保存成就失败",
            "notification-achievement-toggle",
          );
          return;
        }
        revision.update((value) => value + 1);
      })
      .catch(() => {
        pushReceipt(
          { tone: "danger", message: "保存成就失败" },
          "成就进度已保存",
          "保存成就失败",
          "notification-achievement-toggle",
        );
      });
  };

  const openImportModal = () => {
    pendingImport.set(null);
    AchievementsBridge.cancelImport();
    importPath.set("");
    importOpen.set(true);
  };

  const closeImportModal = () => {
    importOpen.set(false);
    importButton?.focus();
  };

  const applyImport = (pending: PendingImport) => {
    const uid = pending.selectedUid;
    if (!uid) return;
    AchievementsBridge.commitImport({ token: pending.token, uid })
      .then((response) => {
        pendingImport.set(null);
        if (response.message) {
          pushReceipt(
            response.message,
            "成就进度已导入",
            "导入 UIAF 失败",
            "notification-achievement-import",
          );
        }
        if (response.ok && response.changed) {
          revision.update((value) => value + 1);
        }
      })
      .catch(() => {
        pendingImport.set(null);
        pushReceipt(
          { tone: "danger", message: "导入 UIAF 失败" },
          "成就进度已导入",
          "导入 UIAF 失败",
          "notification-achievement-import",
        );
      });
  };

  const loadFile = (path: string) => {
    pendingImport.set(null);
    const response = AchievementsBridge.readImport({ path });
    if (!response.ok || response.token == null) {
      const notice = response.message ?? { tone: "danger", message: "读取 UIAF 文件失败" };
      pushReceipt(
        notice,
        "已读取 UIAF 文件",
        "读取 UIAF 文件失败",
        "notification-achievement-import-read",
      );
      return;
    }
    const token = response.token;
    const uids = response.uids ?? [];
    const declaredUid = response.uid ?? null;
    const declaredMissing = response.declaredMissing ?? false;
    const previews = declaredMissing
      ? []
      : uids.map((uid) => {
          const preview = AchievementsBridge.previewImport({ token, uid });
          return {
            uid,
            summary: preview.summary ?? undefined,
            overlap: preview.overlap ?? undefined,
            added: preview.added ?? undefined,
            updated: preview.updated ?? undefined,
            unchanged: preview.unchanged ?? undefined,
            duplicates: preview.duplicates ?? undefined,
            conflicts: preview.conflicts ?? undefined,
            hasChanges: preview.hasChanges ?? undefined,
            error: preview.ok ? undefined : preview.message?.message,
          };
        });
    const selectedUid =
      declaredUid != null && uids.includes(declaredUid) ? declaredUid : null;
    importOpen.set(false);
    pendingImport.set({
      token,
      recordCount: response.recordCount ?? 0,
      declaredUid,
      declaredMissing,
      uids,
      previews,
      selectedUid,
    });
  };

  const pickFile = () => {
    AchievementsBridge.pickFile()
      .then((response) => {
        if (response.error) {
          pushReceipt(
            { tone: "danger", message: response.error },
            "已选择 UIAF 文件",
            "选择 UIAF 文件失败",
            "notification-achievement-import-pick",
          );
          return;
        }
        if (!response.path) return;
        importPath.set(response.path);
      })
      .catch(() => {});
  };

  const triggerRead = () => {
    const path = importPath().trim().replace(/^"+|"+$/g, "");
    if (!path) {
      pushReceipt(
        { tone: "warning", message: "请先选择 UIAF 文件" },
        "已读取 UIAF 文件",
        "读取 UIAF 文件失败",
        "notification-achievement-import-read",
      );
      return;
    }
    loadFile(path);
  };

  const cancelPendingImport = () => {
    AchievementsBridge.cancelImport();
    pendingImport.set(null);
    importButton?.focus();
  };

  const exportUiaf = () => {
    const uid = data()?.uid;
    if (!uid) {
      pushReceipt(
        { tone: "danger", message: "请先选择游戏 UID" },
        "UIAF 已导出",
        "导出 UIAF 失败",
        "notification-achievement-export",
      );
      return;
    }
    const response = AchievementsBridge.exportUiaf({ uid });
    if (response.message) {
      pushReceipt(
        response.message,
        "UIAF 已导出",
        "导出 UIAF 失败",
        "notification-achievement-export",
      );
    }
  };

  const openSpec = () => {
    AchievementsBridge.openSpec()
      .then((response) => {
        if (!response.ok && response.message) {
          pushReceipt(
            response.message,
            "已打开 UIAF 规范",
            "无法打开 UIAF 规范",
            "notification-achievement-spec",
          );
        }
      })
      .catch(() => {});
  };

  const openDetail = (link: LinkRef) => {
    openEncyclopediaDetail(
      { category: link.category, slug: link.slug },
      { origin: "achievements", trailName: link.trailName ?? link.name },
    );
  };

  const selectImportTarget = (uid: string) => {
    pendingImport.update((pending) =>
      pending ? { ...pending, selectedUid: uid } : pending,
    );
  };

  const importPreview = () => {
    const pending = pendingImport();
    if (!pending || pending.selectedUid == null) return null;
    return pending.previews.find((preview) => preview.uid === pending.selectedUid) ?? null;
  };

  const confirmDisabled = () => {
    const pending = pendingImport();
    if (!pending) return true;
    if (pending.declaredMissing || pending.selectedUid == null) return true;
    const preview = importPreview();
    return preview == null || preview.error != null;
  };

  const confirmDescription = () => {
    const pending = pendingImport();
    if (!pending?.selectedUid) return undefined;
    return `导入前会自动备份 UID ${pending.selectedUid} 的当前成就进度。`;
  };

  const filteredPreviewError = () => {
    const preview = importPreview();
    return preview?.error ?? null;
  };

  const collectionItems = () => {
    const collections = data()?.collections;
    if (!collections) return [];
    const text = collectionSearch().trim().toLowerCase();
    const kind = collectionKind();
    return collections.items.filter((item) => collectionItemMatches(item, text, kind));
  };

  const selectedCollection = () => {
    const collections = data()?.collections;
    if (!collections) return null;
    if (collections.all.selected) return collections.all;
    if (collections.outside?.selected) return collections.outside;
    return collections.items.find((item) => item.selected) ?? null;
  };

  const selectedRow = () => {
    const id = selectedRowId();
    if (id == null) return null;
    for (const group of data()?.groups ?? []) {
      const rows = group.stageRows ?? group.rows;
      const row = rows.find((candidate) => candidate.id === id);
      if (row) return { row, group };
    }
    return null;
  };

  const groupExpanded = (group: AchievementGroupProjection) => {
    const override = expandedOverrides()[group.id];
    if (override !== undefined) return override;
    return !(group.allCompleted ?? false);
  };

  const toggleGroupExpand = (group: AchievementGroupProjection) => {
    expandedOverrides.update((current) => ({
      ...current,
      [group.id]: !groupExpanded(group),
    }));
  };

  effect(() => {
    const selection = selectedRow();
    if (!selection) return;
    drawerRow.set(selection.row);
    drawerGroup.set(selection.group);
    drawerMounted.set(true);
  });

  effect(() => {
    if (
      !props.active() ||
      selectedRow() === null ||
      importOpen() ||
      pendingImport() !== null ||
      pendingBatch() !== null
    ) {
      return;
    }
    const removeEscape = keymap.bind("escape", () => {
      selectedRowId.set(null);
    }, { when: "notEditing" });
    return () => {
      removeEscape();
    };
  });

  const statusValue = () =>
    filters().completed === null
      ? "all"
      : filters().completed
        ? "complete"
        : "incomplete";

  const setStatus = (value: string) => {
    changeFilter((current) => ({
      ...current,
      completed: value === "complete" ? true : value === "incomplete" ? false : null,
    }));
  };

  const versionOptions = () => {
    const versions = data()?.filters?.versions ?? [];
    return [
      { value: "all", label: `全部版本 (${versions.length})` },
      ...versions.map((item) => ({
        value: item.value,
        label: item.label,
      })),
    ];
  };

  const headerMeta = () => {
    const catalog = data()?.catalog;
    if (!catalog) return "";
    const parts = [`原神 ${catalog.version}`, `共 ${catalog.totalAchievements} 项`];
    if (catalog.lastSync) parts.push(`最近同步 ${catalog.lastSync}`);
    return parts.join(" · ");
  };

  const hasActiveFilters = () => {
    const current = filters();
    return (
      query().trim() !== "" ||
      current.version != null ||
      current.completed != null ||
      current.hiddenOnly ||
      current.commissionOnly ||
      current.sort !== "catalog"
    );
  };

  const headerImportVariant = computed(() => {
    if (
      importOpen() ||
      pendingImport() != null ||
      data()?.hasRecords === false
    ) {
      return "secondary" as const;
    }
    return "primary" as const;
  });

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const workspaceHeight = () => Math.max(360, windowSize().height - 330);
  const currentData = () => data();
  const currentOverview = () => data()?.overview ?? undefined;
  const currentFilters = () => data()?.filters;
  const currentFiltered = () => data()?.filtered;
  const currentPage = () => data()?.page;
  const currentCollections = () => data()?.collections ?? undefined;
  const currentGroups = () => data()?.groups ?? [];
  const currentBatch = () => data()?.batch ?? null;

  return (
    <>
      <Scroll testID="launcher-achievements-scroll" style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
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
              title="成就管理"
              meta={headerMeta()}
              metaTestID="achievement-header-meta"
              actions={
                currentData()?.available === true &&
                currentData()?.uid != null &&
                currentData()?.hasRecords === true ? (
                  <>
                    <Button
                      testID="achievement-uiaf-import"
                      label="导入 UIAF"
                      variant={headerImportVariant()}
                      controlRef={(node) => {
                        importButton = node;
                      }}
                      onPress={openImportModal}
                    />
                    <Button
                      testID="achievement-uiaf-export"
                      label="导出 UIAF"
                      variant="secondary"
                      onPress={exportUiaf}
                    />
                    <Button
                      testID="achievement-uiaf-spec"
                      label="UIAF 规范"
                      variant="ghost"
                      onPress={openSpec}
                    />
                  </>
                ) : undefined
              }
            />

            <If when={currentData()?.available === false}>
              <If
                when={currentData()?.warning != null}
                else={
                  <AlertBanner
                    testID="achievement-page-alert"
                    tone="danger"
                    message={currentData()?.error ?? "无法读取成就数据"}
                  />
                }
              >
                <AlertBanner
                  testID="achievement-page-alert"
                  tone="warning"
                  message={currentData()?.warning ?? ""}
                />
              </If>
            </If>

            <If when={currentData()?.available === true && currentData()?.uid == null}>
              <EmptyState
                testID="achievements-empty-state"
                centered
                title="尚未选择游戏 UID"
                action={
                  <Button
                    testID="achievements-empty-cta"
                    label="前往账号管理"
                    variant="primary"
                    onPress={props.onOpenAccount}
                  />
                }
              />
            </If>

            <If
              when={
                currentData()?.available === true &&
                currentData()?.uid != null &&
                currentData()?.hasRecords === false
              }
            >
              <EmptyState
                testID="achievements-no-records-empty"
                centered
                title="暂无成就进度"
                action={
                  <View
                    style={{
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <Button
                      testID="achievements-no-records-cta"
                      label="导入 UIAF"
                      variant="primary"
                      onPress={openImportModal}
                    />
                    <Button
                      testID="achievements-no-records-capture"
                      label="前往抓包"
                      variant="secondary"
                      onPress={() => {
                        if (props.onOpenCapture) props.onOpenCapture();
                        else props.onOpenAccount();
                      }}
                    />
                  </View>
                }
              />
            </If>

            <If
              when={
                currentData()?.available === true &&
                currentData()?.uid != null &&
                currentData()?.hasRecords === true
              }
            >
              <If when={narrow()}>
                <CollectionSwitch
                  collection={currentCollections}
                  open={selectorOpen()}
                  onToggle={() => selectorOpen.update((open) => !open)}
                  onSelect={selectCategory}
                />
              </If>
              <View
                testID="achievement-workbench"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: narrow() ? "column" : "row",
                  alignItems: "stretch",
                  gap: SPACE_3,
                  height: narrow() ? undefined : workspaceHeight(),
                  position: "relative",
                }}
              >
                <If when={!narrow()}>
                  <CollectionSidebar
                    collection={currentCollections}
                    items={collectionItems}
                    query={collectionSearch}
                    onQueryChange={(value) => collectionSearch.set(value)}
                    kind={collectionKind}
                    onKindChange={(kind) => collectionKind.set(kind)}
                    onSelect={selectCategory}
                  />
                </If>
                <View
                  testID="achievement-main"
                  style={{
                    flex: 1,
                    width: narrow() ? "100%" : undefined,
                    minWidth: 0,
                    minHeight: 0,
                    height: narrow() ? undefined : "100%",
                    gap: SPACE_3,
                  }}
                >
                  <KpiStrip overview={currentOverview} />

                  <ToolbarCard testID="achievement-toolbar">
                    <ToolbarGroup testID="achievement-toolbar-left">
                      <SegmentedControl
                        label="完成状态筛选"
                        testID="achievement-status-filter"
                        options={STATUS_OPTIONS}
                        value={statusValue()}
                        onChange={setStatus}
                      />
                      <FilterChip
                        testID="achievement-hide-filter"
                        label="仅隐藏"
                        accessibilityLabel="仅隐藏成就"
                        icon={ICON_EYE_OFF}
                        selected={currentFilters()?.hiddenOnly ?? false}
                        onPress={() =>
                          changeFilter((current) => ({
                            ...current,
                            hiddenOnly: !current.hiddenOnly,
                          }))
                        }
                      />
                      <FilterChip
                        testID="achievement-commission-filter"
                        label="仅委托任务"
                        icon={ICON_COMMISSION}
                        selected={currentFilters()?.commissionOnly ?? false}
                        onPress={() =>
                          changeFilter((current) => ({
                            ...current,
                            commissionOnly: !current.commissionOnly,
                          }))
                        }
                      />
                      <InlineField
                        label="版本"
                        testID="achievement-version-field"
                        labelTestID="achievement-version-label"
                      >
                        <SelectControl
                          label="版本筛选"
                          size="sm"
                          testID="achievement-version-select"
                          value={currentFilters()?.version ?? "all"}
                          options={versionOptions()}
                          onChange={(value) =>
                            changeFilter((current) => ({
                              ...current,
                              version: value === "all" ? null : value,
                            }))
                          }
                          style={{ width: TOOLBAR_VERSION_WIDTH }}
                        />
                      </InlineField>
                      <InlineField
                        label="排序"
                        testID="achievement-sort-field"
                        labelTestID="achievement-sort-label"
                      >
                        <SelectControl
                          label="成就排序"
                          size="sm"
                          testID="achievement-sort-select"
                          value={currentFilters()?.sort ?? "catalog"}
                          options={SORT_OPTIONS}
                          onChange={(value) =>
                            changeFilter((current) => ({
                              ...current,
                              sort: value as FilterState["sort"],
                            }))
                          }
                          style={{ width: TOOLBAR_SORT_WIDTH }}
                        />
                      </InlineField>
                    </ToolbarGroup>
                    <ToolbarGroup align="end" testID="achievement-toolbar-right">
                      <InlineField
                        label="搜索"
                        testID="achievement-search-field"
                        labelTestID="achievement-search-label"
                      >
                        <TextInput
                          testID="achievement-search"
                          size="sm"
                          accessibilityLabel="搜索"
                          placeholder="名称、描述或编号"
                          value={query()}
                          onChange={({ value }) => {
                            query.set(value);
                            resetPaging();
                            clearSelection();
                          }}
                          style={{ width: TOOLBAR_SEARCH_WIDTH }}
                        />
                      </InlineField>
                      <If when={hasActiveFilters()}>
                        <Button
                          testID="achievement-reset-filters"
                          label="重置"
                          variant="ghost"
                          size="xs"
                          onPress={resetAllFilters}
                        />
                      </If>
                    </ToolbarGroup>
                  </ToolbarCard>

                  <Card
                    testID="achievement-list-card"
                    style={{
                      flex: narrow() ? undefined : 1,
                      height: narrow() ? 480 : undefined,
                      width: "100%",
                      minWidth: 0,
                      minHeight: 0,
                      padding: 0,
                      gap: 0,
                      alignItems: "stretch",
                      overflow: "hidden",
                    }}
                  >
                    <View
                      testID="achievement-list-summary"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        flexWrap: "wrap",
                        alignItems: "center",
                        gap: SPACE_2,
                        paddingHorizontal: SPACE_3,
                        paddingVertical: SPACE_2,
                        borderBottomWidth: 1,
                        borderBottomColor: p().border,
                      }}
                    >
                      <Text
                        testID="achievement-list-count"
                        style={{
                          fontSize: BODY,
                          fontWeight: "500",
                          color: p().ink,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {`显示 ${currentFiltered()?.total ?? 0} 项`}
                      </Text>
                      <View
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_1,
                        }}
                      >
                        <Text style={{ fontSize: META, color: p().mutedInk }}>
                          待领原石
                        </Text>
                        <PrimogemAmount
                          testID="achievement-filtered-remaining"
                          value={() => currentFiltered()?.remainingReward ?? 0}
                          size={16}
                        />
                      </View>
                      <If when={selectedCollection()?.reward}>
                        {(reward) => (
                          <View
                            testID="achievement-collection-reward"
                            style={{
                              flexDirection: "row",
                              alignItems: "center",
                              gap: SPACE_1,
                            }}
                          >
                            <Text style={{ fontSize: META, color: p().mutedInk }}>合辑奖励</Text>
                            <AchievementIcon
                              kind="item"
                              id={() => reward().id}
                              testId="achievement-collection-reward-icon"
                              size={24}
                              placeholder={ICON_HEART}
                              accessibilityLabel={`${reward().name}图标`}
                            />
                            <Text
                              testID="achievement-collection-reward-name"
                              style={{
                                fontSize: BODY,
                                fontWeight: "500",
                                color: p().ink,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {reward().name}
                            </Text>
                          </View>
                        )}
                      </If>
                      <View style={{ flex: 1, minWidth: 0 }} />
                      <If when={currentBatch()}>
                        {(batch) => (
                          <Button
                            testID={batch().toggleTestId}
                            label={batch().label}
                            variant="secondary"
                            controlRef={(node) => {
                              batchTrigger = node;
                            }}
                            onPress={() => pendingBatch.set(currentBatch())}
                          />
                        )}
                      </If>
                    </View>
                    <Scroll
                      testID="achievement-list-scroll"
                      style={{ flex: 1, minWidth: 0, minHeight: 0 }}
                      contentStyle={{ padding: SPACE_2, gap: SPACE_1 }}
                    >
                      <If
                        when={currentPage()?.hasGroups ?? false}
                        else={
                          <EmptyState
                            testID="achievement-empty-results"
                            centered
                            title="未找到匹配的成就"
                            action={
                              <Button
                                testID="achievement-clear-filters"
                                label="重置筛选"
                                variant="secondary"
                                onPress={resetAllFilters}
                              />
                            }
                          />
                        }
                      >
                        <View
                          testID="achievement-list"
                          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                        >
                          <Each of={currentGroups()} key={(group) => group.id}>
                            {(group, index) => (
                              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                                <If when={index() > 0}>
                                  <Hairline />
                                </If>
                                <AchievementGroupView
                                  group={() => group()}
                                  expanded={groupExpanded}
                                  onToggleExpand={toggleGroupExpand}
                                  onToggle={applyToggle}
                                  onOpen={(id) => selectedRowId.set(id)}
                                />
                              </View>
                            )}
                          </Each>
                        </View>
                      </If>
                    </Scroll>
                    <If when={currentPage()?.hasGroups ?? false}>
                      <View
                        style={{
                          width: "100%",
                          minWidth: 0,
                          paddingHorizontal: SPACE_3,
                          paddingVertical: SPACE_2,
                          borderTopWidth: 1,
                          borderTopColor: p().border,
                        }}
                      >
                        <Pagination
                          testID="achievement-pager"
                          page={currentPage()?.page ?? 0}
                          pageCount={currentPage()?.pageCount ?? 1}
                          status={currentPage()?.status ?? ""}
                          statusTestID={
                            currentPage()?.statusTestId ?? "achievement-page-status"
                          }
                          prevTestID={
                            currentPage()?.prevTestId ?? "achievement-page-prev"
                          }
                          nextTestID={
                            currentPage()?.nextTestId ?? "achievement-page-next"
                          }
                          hideDisabled
                          onChange={(next) => {
                            page.set(next);
                            clearSelection();
                          }}
                        />
                      </View>
                    </If>
                  </Card>
                </View>

                <If when={drawerMounted() && !inlineDrawer()}>
                  <BaseButton
                    testID="achievement-detail-backdrop"
                    role="button"
                    accessibilityLabel="关闭成就详情"
                    onPress={() => selectedRowId.set(null)}
                    style={{
                      position: "absolute",
                      top: 0,
                      right: 0,
                      bottom: 0,
                      left: 0,
                      zIndex: 1,
                      borderWidth: 0,
                      padding: 0,
                      backgroundColor: p().dialogBackdrop,
                      opacity: selectedRow() ? 0.45 : 0,
                      pointerEvents: selectedRow() ? "auto" : "none",
                      transitionProperty: "opacity",
                      transitionDuration: reduceMotion()
                        ? MOTION_NONE_MS
                        : selectedRow()
                          ? MOTION_DRAWER_ENTER_MS
                          : MOTION_DRAWER_EXIT_MS,
                    }}
                  />
                </If>
                <If when={drawerMounted() && drawerRow() !== null}>
                  <AchievementDrawer
                    row={() => drawerRow()!}
                    group={() => drawerGroup()}
                    inline={() => inlineDrawer()}
                    open={() => selectedRow() !== null}
                    onClosed={() => drawerMounted.set(false)}
                    onClose={() => selectedRowId.set(null)}
                    onSelectStage={(row: AchievementRowProjection) =>
                      selectedRowId.set(row.id)
                    }
                    onOpenLink={openDetail}
                  />
                </If>
              </View>
            </If>
          </View>
        </View>
      </Scroll>

      <ModalDialog
        open={importOpen()}
        title="选择 UIAF 文件"
        testID="achievement-import-file-dialog"
        cardTestID="achievement-import-file-card"
        cancelLabel="取消"
        cancelTestID="achievement-import-file-cancel"
        maxWidth={600}
        restoreFocus={() => importButton?.focus()}
        onCancel={closeImportModal}
        footer={
          <Button
            testID="achievement-uiaf-read"
            label="读取文件"
            variant="primary"
            onPress={triggerRead}
          />
        }
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <FormRow
            label="UIAF 文件路径"
            testID="uiaf-file-field"
            labelTestID="uiaf-file-label"
          >
            <TextInput
              testID="uiaf-file"
              accessibilityLabel="UIAF 文件路径"
              placeholder="UIAF 文件路径"
              value={importPath()}
              onChange={({ value }) => importPath.set(value)}
              style={{ maxWidth: 520 }}
            />
          </FormRow>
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
              testID="achievement-uiaf-pick"
              label="选择文件…"
              variant="secondary"
              onPress={pickFile}
            />
          </View>
        </View>
      </ModalDialog>

      <ConfirmDialog
        open={pendingImport() != null}
        testID="uiaf-import-dialog"
        cardTestID="uiaf-import-card"
        cancelTestID="uiaf-import-cancel"
        confirmTestID="uiaf-import-confirm"
        title="导入 UIAF"
        description={confirmDescription()}
        cancelLabel="取消"
        confirmLabel="备份并导入"
        destructive={false}
        width={560}
        confirmDisabled={confirmDisabled()}
        restoreFocus={() => importButton?.focus()}
        onCancel={cancelPendingImport}
        onConfirm={() => {
          const pending = pendingImport();
          if (pending) applyImport(pending);
        }}
      >
        <If when={pendingImport() != null}>
          {() => {
            const pending = () => pendingImport()!;
            const preview = () => importPreview();
            return (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <Text
                  testID="uiaf-import-record-count"
                  style={{
                    fontSize: BODY,
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`已读取 ${pending().recordCount} 项成就`}
                </Text>
                <If when={pending().declaredMissing}>
                  <Text
                    testID="uiaf-import-declared-missing"
                    style={{ fontSize: BODY, color: p().mutedInk }}
                  >
                    {`文件声明的 UID 为 ${pending().declaredUid ?? ""}，请先在账号管理中创建该 UID`}
                  </Text>
                </If>
                <If
                  when={
                    pending().declaredUid == null &&
                    pending().uids.length === 0
                  }
                >
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    文件未声明 UID，请先在账号管理中创建 UID
                  </Text>
                </If>
                <If
                  when={
                    pending().declaredUid == null &&
                    pending().uids.length > 0
                  }
                >
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      文件未声明 UID，请选择导入目标
                    </Text>
                    <Scroll
                      testID="uiaf-import-targets-scroll"
                      style={{ width: "100%", minWidth: 0, maxHeight: 144 }}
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
                        <Each of={pending().uids} key={(uid) => uid}>
                          {(uid) => (
                            <FilterChip
                              testID={`achievement-import-target-${uid()}`}
                              label={
                                pending().selectedUid === uid()
                                  ? `已选 UID ${uid()}`
                                  : `导入至 UID ${uid()}`
                              }
                              selected={pending().selectedUid === uid()}
                              onPress={() => selectImportTarget(uid())}
                            />
                          )}
                        </Each>
                      </View>
                    </Scroll>
                  </View>
                </If>
                <If
                  when={
                    pending().declaredMissing ||
                    (pending().declaredUid == null && pending().uids.length === 0)
                  }
                >
                  <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                    <Button
                      testID="uiaf-import-open-account"
                      label="前往账号管理"
                      variant="secondary"
                      onPress={() => {
                        cancelPendingImport();
                        props.onOpenAccount();
                      }}
                    />
                  </View>
                </If>
                <If when={pending().selectedUid != null}>
                  <Text
                    testID="uiaf-import-target-label"
                    style={{
                      fontSize: BODY,
                      color: p().bodyInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {`导入至 UID ${pending().selectedUid ?? ""}`}
                  </Text>
                </If>
                <If when={preview() != null && preview()?.error == null}>
                  <View
                    testID="uiaf-import-counts"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(4, minmax(0, 1fr))",
                      gap: SPACE_2,
                    }}
                  >
                    <SubtleCell
                      testID="uiaf-import-added"
                      label="新增"
                      value={`${preview()?.added ?? 0}`}
                    />
                    <SubtleCell
                      testID="uiaf-import-updated"
                      label="更新"
                      value={`${preview()?.updated ?? 0}`}
                    />
                    <SubtleCell
                      testID="uiaf-import-conflicts"
                      label="冲突合并"
                      value={`${preview()?.conflicts ?? 0}`}
                    />
                    <SubtleCell
                      testID="uiaf-import-unchanged"
                      label="无变化"
                      value={`${preview()?.unchanged ?? 0}`}
                    />
                  </View>
                </If>
                <If when={filteredPreviewError() != null}>
                  <Text
                    testID="uiaf-import-preview-error"
                    style={{ fontSize: BODY, color: p().dangerInk }}
                  >
                    {filteredPreviewError() ?? ""}
                  </Text>
                </If>
              </View>
            );
          }}
        </If>
      </ConfirmDialog>

      <ConfirmDialog
        open={pendingBatch() != null}
        testID="achievement-batch-dialog"
        cancelTestID="achievement-batch-cancel"
        confirmTestID="achievement-batch-confirm"
        title={`${pendingBatch()?.completed ? "全选本合辑" : "取消全选本合辑"}？`}
        description={
          pendingBatch()
            ? `UID ${data()?.uid ?? ""} · 合辑「${pendingBatch()?.name ?? ""}」将变更 ${pendingBatch()?.targets.length ?? 0} 项成就。${
                pendingBatch()?.completed
                  ? "已完成项的进度数值与完成时间会保留。"
                  : "进度数值会保留，完成时间与来源将清除。"
              }`
            : ""
        }
        confirmLabel={pendingBatch()?.completed ? "全选本合辑" : "取消全选本合辑"}
        cancelLabel="取消"
        destructive={pendingBatch()?.completed === false}
        restoreFocus={() => batchTrigger?.focus()}
        onCancel={() => pendingBatch.set(null)}
        onConfirm={() => {
          const pending = pendingBatch();
          pendingBatch.set(null);
          if (pending) applyToggle(pending.targets, pending.completed);
        }}
      />
    </>
  );
}
