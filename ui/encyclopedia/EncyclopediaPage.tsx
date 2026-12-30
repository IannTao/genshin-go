//! Game library master-detail workbench: nine underline catalog tabs, a
//! single-line persistent filter strip, a 3-column grid / compact table master
//! and the persistent 40% detail inspection panel with full-width expansion.

import type { InputRef, ViewRef } from "nsh";
import { Scroll, Text, View, computed, effect, keymap, linkedSignal, signal } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  ConfirmDialog,
  DataTable,
  EmptyState,
  FilterChip,
  Hairline,
  Icon,
  IconButton,
  InlineField,
  PageHeader,
  PageTabs,
  Pagination,
  PillBadge,
  Popover,
  RarityBadge,
  SegmentedControl,
  SelectControl,
  TextInput,
  ToolbarCard,
  ToolbarGroup,
  focusRing,
  type DataTableColumn,
} from "../design/components";
import {
  ICON_CHECK,
  ICON_CHEVRON_DOWN,
  ICON_ELEMENT_ANEMO,
  ICON_ELEMENT_CRYO,
  ICON_ELEMENT_DENDRO,
  ICON_ELEMENT_ELECTRO,
  ICON_ELEMENT_GEO,
  ICON_ELEMENT_HYDRO,
  ICON_ELEMENT_PYRO,
  ICON_GEM,
  ICON_LAYERS,
  ICON_REFRESH,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  FILTER_BAR_SEARCH_WIDTH_220,
  MICRO,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_7,
  TOOLBAR_CARD_GAP,
  TOOLBAR_CONTROL_HEIGHT,
  TOOLBAR_CONTROL_PADDING_X,
  TOOLBAR_SORT_WIDTH,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { pushNotification } from "../shell/notifications";
import { EncyclopediaBridge } from "genshin-go/native";
import type {
  EncyclopediaBrowseResponse as BrowseResponse,
  EncyclopediaCard,
  EncyclopediaDetailResponse as DetailResponse,
  EncyclopediaFilterGroup as FilterGroup,
  EncyclopediaFilters,
  EncyclopediaLinkRef as LinkRef,
  EncyclopediaSearchEntry as SearchEntry,
  EncyclopediaSearchResponse,
  EncyclopediaStatusResponse as StatusResponse,
} from "genshin-go/native";
import { DetailView } from "./DetailView";
import {
  EntryImage,
  HighlightedText,
  OwnedBadge,
  motionMs,
} from "./parts";
import type { EncyclopediaBrowseState } from "./state";
import {
  createDetailState,
  type DetailState,
  type EncyclopediaRouteEntry,
  type EncyclopediaSort,
  type EncyclopediaTabKey,
  type EncyclopediaView,
} from "./types";
export interface EncyclopediaPageProps {
  active: () => boolean;
  browse: EncyclopediaBrowseState;
  stack: () => EncyclopediaRouteEntry[];
  origin: () => PageKey | null;
  uid: () => string | null;
  onBack: () => void;
  onBackTo: (index: number) => void;
  onStayInLibrary: () => void;
  onClearSelection: () => void;
  onSelectCard: (target: LinkRef) => void;
  onOpenDetail: (target: LinkRef) => void;
  onUpdateState: (patch: Partial<DetailState>) => void;
  onOpenPanel: (tab: "roster" | "growth") => void;
}

const PAGE_SIZE = 24;

const ELEMENT_ORDER = [
  { label: "火", key: "pyro", icon: ICON_ELEMENT_PYRO },
  { label: "水", key: "hydro", icon: ICON_ELEMENT_HYDRO },
  { label: "风", key: "anemo", icon: ICON_ELEMENT_ANEMO },
  { label: "雷", key: "electro", icon: ICON_ELEMENT_ELECTRO },
  { label: "草", key: "dendro", icon: ICON_ELEMENT_DENDRO },
  { label: "冰", key: "cryo", icon: ICON_ELEMENT_CRYO },
  { label: "岩", key: "geo", icon: ICON_ELEMENT_GEO },
] as const;

const SORT_OPTIONS: readonly { value: EncyclopediaSort; label: string }[] = [
  { value: "rarity", label: "星级" },
  { value: "owned", label: "已拥有优先" },
  { value: "name", label: "名称" },
];

const VIEW_OPTIONS: readonly { value: EncyclopediaView; label: string; testID?: string }[] = [
  { value: "grid", label: "网格", testID: "encyclopedia-view-grid" },
  { value: "table", label: "表格", testID: "encyclopedia-view-table" },
];

function defaultPreviewState(): DetailState {
  return createDetailState();
}

function cardKey(category: string, slug: string): string {
  return `${category}-${slug}`;
}

function previewTarget(
  stack: EncyclopediaRouteEntry[],
  browse: BrowseResponse | null,
  search: EncyclopediaSearchResponse | null,
  searchCategory: string | null,
  searchGroupEntries: SearchEntry[] | null,
): LinkRef | null {
  const top = stack[stack.length - 1];
  if (top) {
    return {
      category: top.target.category,
      slug: top.target.slug,
      name: top.trailName ?? "",
      trailName: top.trailName,
    };
  }
  if (search) {
    if (searchCategory && searchGroupEntries && searchGroupEntries.length > 0) {
      const first = searchGroupEntries[0];
      return {
        category: first.category,
        slug: first.slug,
        name: first.plainName,
        trailName: first.plainName,
      };
    }
    for (const group of search.groups) {
      const first = group.entries[0];
      if (first) {
        return {
          category: first.category,
          slug: first.slug,
          name: first.plainName,
          trailName: first.plainName,
        };
      }
    }
    return null;
  }
  const card = browse?.cards?.[0];
  if (card) {
    return {
      category: card.category,
      slug: card.slug,
      name: card.plainName,
      trailName: card.plainName,
    };
  }
  return null;
}

function EntryCard(props: {
  card: EncyclopediaCard;
  selected: boolean;
  onPress: () => void;
}) {
  const card = () => props.card;
  const selected = () => props.selected === true;
  const suffix = () => `${card().category}-${card().slug}`;
  return (
    <Card
      testID={`encyclopedia-card-${suffix()}`}
      accessibilityLabel={card().name}
      selected={selected()}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        flexDirection: "column",
        alignItems: "stretch",
        overflow: "hidden",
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
        <EntryImage
          category={card().category}
          slug={card().slug}
          size={48}
          rarity={card().rarity}
          accessibilityLabel={`${card().name}${card().rarity != null ? ` · ${card().rarity} 星` : ""}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <Text
            testID={`encyclopedia-title-${suffix()}`}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: selected() ? p().navActiveInk : p().ink,
              minWidth: 0,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {card().name}
          </Text>
          <View
            testID={`encyclopedia-meta-${suffix()}`}
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <If when={card().rarity != null}>
              <RarityBadge rarity={card().rarity ?? 0} />
            </If>
            <If when={card().facts.length > 0}>
              <Text
                style={{
                  fontSize: META,
                  color: selected() ? p().navActiveInk : p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  minWidth: 0,
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                }}
              >
                {card().facts}
              </Text>
            </If>
          </View>
        </View>
      </View>
      <If when={card().blurb.length > 0}>
        <Text
          testID={`encyclopedia-blurb-${suffix()}`}
          style={{
            fontSize: META,
            color: p().mutedInk,
            minWidth: 0,
            numberOfLines: 2,
            textOverflow: "ellipsis",
          }}
        >
          {card().blurb}
        </Text>
      </If>
      <If when={card().ownedLabel}>
        {(label) => (
          <View style={{ flexDirection: "row", minWidth: 0 }}>
            <OwnedBadge
              testID={`encyclopedia-owned-${suffix()}`}
              label={label()}
            />
          </View>
        )}
      </If>
    </Card>
  );
}

function SearchRow(props: {
  entry: SearchEntry;
  query: string;
  selected: boolean;
  onPress: () => void;
}) {
  const entry = () => props.entry;
  const selected = () => props.selected === true;
  const query = () => props.query;
  return (
    <BaseButton
      testID={`encyclopedia-result-${entry().category}-${entry().slug}`}
      role="button"
      selected={selected()}
      accessibilityLabel={entry().name}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingVertical: SPACE_2,
        paddingHorizontal: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: selected() ? p().navActiveBg : "transparent",
        transitionProperty: "background-color",
        transitionDuration: motionMs(0),
      }}
      hoverStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().cardHoverBg,
      }}
      activeStyle={{
        backgroundColor: selected() ? p().navActiveBg : p().buttonPressBg,
      }}
      focusVisibleStyle={focusRing()}
    >
      <EntryImage
        category={entry().category}
        slug={entry().slug}
        size={32}
        rarity={entry().rarity}
        accessibilityLabel={`${entry().name}${entry().rarity != null ? ` · ${entry().rarity} 星` : ""}`}
      />
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
        <HighlightedText
          text={entry().name}
          query={query()}
          bold
          testID={`encyclopedia-result-name-${entry().category}-${entry().slug}`}
        />
        <View
          style={{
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
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`${entry().categoryLabel} · `}
          </Text>
          <HighlightedText text={entry().facts} query={query()} muted />
        </View>
      </View>
      <If when={entry().rarity != null}>
        <RarityBadge rarity={entry().rarity ?? 0} />
      </If>
    </BaseButton>
  );
}

function SetFilterPopover(props: {
  options: readonly { value: string; label: string }[];
  value: string | undefined;
  onChange: (value: string | undefined) => void;
}) {
  const open = signal(false);
  const trigger = signal<ViewRef | null>(null);
  const selected = () =>
    props.options.find((option) => option.value === props.value) ?? null;
  const selectedLabel = () => selected()?.label ?? "全部套装";
  const choose = (value: string | undefined) => {
    open.set(false);
    trigger()?.focus();
    props.onChange(value);
  };
  const OptionRow = (row: {
    testID: string;
    label: string;
    selected: () => boolean;
    slug: string | null;
    onPress: () => void;
  }) => (
    <BaseButton
      testID={row.testID}
      role="option"
      selected={row.selected()}
      accessibilityLabel={row.label}
      accessibilityState={{ selected: row.selected() }}
      onPress={row.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 34,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_INNER,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        backgroundColor: row.selected() ? p().navActiveBg : "transparent",
        transitionProperty: "background-color",
        transitionDuration: motionMs(0),
      }}
      hoverStyle={{
        backgroundColor: row.selected() ? p().navActiveBg : p().controlHoverBg,
      }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <If
        when={row.slug}
        else={
          <View
            style={{
              width: 24,
              height: 24,
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
            }}
          >
            <Icon markup={ICON_LAYERS} color={p().mutedInk} size={16} />
          </View>
        }
      >
        {(slug) => (
          <EntryImage
            category="artifact-sets"
            slug={slug()}
            kind="slot"
            slot="flower"
            size={24}
            testID={`encyclopedia-set-icon-${slug()}`}
            accessibilityLabel={row.label}
          />
        )}
      </If>
      <Text
        style={{
          flex: 1,
          minWidth: 0,
          fontSize: BODY,
          fontWeight: row.selected() ? "500" : "400",
          color: row.selected() ? p().navActiveInk : p().ink,
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {row.label}
      </Text>
      <If when={row.selected()}>
        <View
          style={{
            width: 16,
            height: 16,
            alignItems: "center",
            justifyContent: "center",
            flexShrink: 0,
          }}
        >
          <Icon markup={ICON_CHECK} color={p().navActiveInk} size={14} />
        </View>
      </If>
    </BaseButton>
  );
  return (
    <View style={{ minWidth: 0, flexShrink: 0 }}>
      <Button
        variant="outline"
        testID="encyclopedia-filter-set"
        accessibilityLabel={selectedLabel()}
        controlRef={(node) => trigger.set(node)}
        expanded={open()}
        trailingIcon={ICON_CHEVRON_DOWN}
        onPress={() => open.update((current) => !current)}
        style={{
          minWidth: 196,
          minHeight: TOOLBAR_CONTROL_HEIGHT,
          height: TOOLBAR_CONTROL_HEIGHT,
          paddingHorizontal: TOOLBAR_CONTROL_PADDING_X,
          paddingVertical: 0,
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
          <If when={selected()}>
            {(option) => (
              <EntryImage
                category="artifact-sets"
                slug={option().value}
                kind="slot"
                slot="flower"
                size={20}
                testID="encyclopedia-set-trigger-icon"
                accessibilityLabel={`${option().label} 生之花图标`}
              />
            )}
          </If>
          <Text
            style={{
              minWidth: 0,
              fontSize: META,
              fontWeight: "500",
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {selectedLabel()}
          </Text>
        </View>
      </Button>
      <Popover
        open={open()}
        onOpenChange={(next) => open.set(next)}
        anchor={trigger()}
        label="套装筛选"
        testID="encyclopedia-set-popover"
        width={300}
        padding={SPACE_2}
      >
        <View
          role="listbox"
          accessibilityLabel="套装"
          style={{ width: "100%", minWidth: 0, gap: 2 }}
        >
          <Scroll style={{ maxHeight: 360, width: "100%" }}>
            <View style={{ width: "100%", minWidth: 0, gap: 2 }}>
              {OptionRow({
                testID: "encyclopedia-set-option-all",
                label: "全部套装",
                selected: () => props.value === undefined,
                slug: null,
                onPress: () => choose(undefined),
              })}
              <View
                testID="encyclopedia-set-divider"
                style={{ width: "100%", minWidth: 0, paddingVertical: MICRO }}
              >
                <Hairline />
              </View>
              <Each of={props.options} key={(option) => option.value}>
                {(option) => (
                  <>
                    {OptionRow({
                      testID: `encyclopedia-set-option-${option().value}`,
                      label: option().label,
                      selected: () => props.value === option().value,
                      slug: option().value,
                      onPress: () => choose(option().value),
                    })}
                  </>
                )}
              </Each>
            </View>
          </Scroll>
        </View>
      </Popover>
    </View>
  );
}

function SourcePopover(props: {
  status: () => StatusResponse;
  anchor: () => ViewRef | null;
  open: () => boolean;
  setOpen: (open: boolean) => void;
  busy: () => boolean;
  onRefresh: () => void;
  onResetRequest: () => void;
}) {
  const status = () => props.status();
  return (
    <Popover
      open={props.open()}
      onOpenChange={props.setOpen}
      anchor={props.anchor()}
      label="资料包版本与来源"
      align="end"
      placement="bottom"
      testID="encyclopedia-source-popover"
      width={360}
      padding={SPACE_3}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_2,
          }}
        >
          <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
            资料包版本与来源
          </Text>
          <PillBadge
            testID="encyclopedia-source-version"
            label={`版本 ${status().gameVersion}`}
            tone="neutral"
          />
        </View>
        <View style={{ gap: SPACE_1 }}>
          <View style={{ flexDirection: "row", justifyContent: "space-between", gap: SPACE_2 }}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>来源</Text>
            <Text
              testID="encyclopedia-source-label"
              style={{ fontSize: META, color: p().bodyInk, fontVariant: ["tabular-nums"] }}
            >
              {status().sourceLabel ?? "内置资料包"}
            </Text>
          </View>
          <View style={{ flexDirection: "row", justifyContent: "space-between", gap: SPACE_2 }}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>检查时间</Text>
            <Text
              testID="encyclopedia-source-checked"
              style={{ fontSize: META, color: p().bodyInk, fontVariant: ["tabular-nums"] }}
            >
              {status().checkedAt ?? "尚未检查"}
            </Text>
          </View>
          <If when={status().generatedAt}>
            {(generated) => (
              <View
                style={{
                  flexDirection: "row",
                  justifyContent: "space-between",
                  gap: SPACE_2,
                }}
              >
                <Text style={{ fontSize: META, color: p().mutedInk }}>生成时间</Text>
                <Text
                  style={{
                    fontSize: META,
                    color: p().bodyInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {generated()}
                </Text>
              </View>
            )}
          </If>
        </View>
        <View
          testID="encyclopedia-source-actions"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Button
            label="检查更新"
            variant="primary"
            icon={ICON_REFRESH}
            loading={props.busy()}
            testID="encyclopedia-check-update"
            onPress={props.onRefresh}
          />
          <Button
            label="重置资料包缓存"
            variant="outline"
            testID="encyclopedia-reset-cache"
            disabled={props.busy()}
            onPress={props.onResetRequest}
          />
        </View>
      </View>
    </Popover>
  );
}

export function EncyclopediaPage(props: EncyclopediaPageProps) {
  const width = signal(1040);
  const retryRevision = signal(0);
  const statusRevision = signal(0);
  const refreshBusy = signal(false);
  const sourceOpen = signal(false);
  const sourceAnchor = signal<ViewRef | null>(null);
  const resetDialogOpen = signal(false);
  const searchRef = signal<InputRef | null>(null);
  const searchCategory = signal<string | null>(null);

  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const stacked = computed(() => width() < 980);
  const columns = computed(() => {
    const current = width();
    const leftWidth = stacked() ? current : current * 0.6;
    if (leftWidth >= 840) return 3;
    if (leftWidth >= 520) return 2;
    return 1;
  });
  const detailColumns = computed(() =>
    props.browse.expanded() || !stacked() ? 2 : 1,
  );
  const status = computed<StatusResponse>(() => {
    props.active();
    retryRevision();
    statusRevision();
    return EncyclopediaBridge.status();
  });
  const queryText = computed(() => props.browse.query().trim());
  const stackLength = computed(() => props.stack().length);
  const origin = computed(() => props.origin());
  const topState = () => {
    const stack = props.stack();
    return stack.length > 0 ? stack[stack.length - 1].state : previewState();
  };
  const browseData = computed<BrowseResponse | null>(() => {
    if (!status().available) return null;
    if (queryText().length > 0) return null;
    props.active();
    return EncyclopediaBridge.browse({
      tab: props.browse.tab(),
      filters: props.browse.filters(),
      page: props.browse.page(),
      pageSize: PAGE_SIZE,
      sort: props.browse.sort(),
      uid: props.uid(),
    });
  });
  const searchData = computed(() => {
    if (!status().available) return null;
    const query = queryText();
    if (query.length === 0) return null;
    props.active();
    searchCategory();
    return EncyclopediaBridge.search({ query });
  });
  const searchGroupData = computed(() => {
    if (!status().available) return null;
    const query = queryText();
    const key = searchCategory();
    if (query.length === 0 || key == null) return null;
    props.active();
    return EncyclopediaBridge.searchGroup({ query, key });
  });
  const previewKey = computed(() => {
    const target = previewTarget(
      props.stack(),
      browseData(),
      searchData(),
      searchCategory(),
      searchGroupData()?.entries ?? null,
    );
    return target ? cardKey(target.category, target.slug) : "";
  });
  const previewState = linkedSignal<DetailState>(() => {
    previewKey();
    return defaultPreviewState();
  });
  const detailData = computed<DetailResponse | null>(() => {
    if (!status().available) return null;
    const stack = props.stack();
    const target = previewTarget(
      stack,
      browseData(),
      searchData(),
      searchCategory(),
      searchGroupData()?.entries ?? null,
    );
    if (!target) return null;
    props.active();
    const state = stack.length > 0 ? stack[stack.length - 1].state : previewState();
    return EncyclopediaBridge.detail({ ...target, state, uid: props.uid() });
  });
  const activeTab = computed(() => {
    const key = props.browse.tab();
    return status().tabs.find((tab) => tab.key === key)?.label ?? "";
  });
  const tabMeta = computed(() =>
    status().tabs.find((tab) => tab.key === props.browse.tab()),
  );
  const filterGroups = computed(() => browseData()?.filterGroups ?? []);
  const summaryValues = computed(() => browseData()?.summary ?? []);
  const filtersActive = computed(() => summaryValues().length > 0);
  const filterValue = (field: string): string | undefined => {
    const filters = props.browse.filters();
    return filters[field as keyof EncyclopediaFilters] as string | undefined;
  };
  const selectedKey = computed(() => {
    const stack = props.stack();
    const top = stack[stack.length - 1];
    if (top) return cardKey(top.target.category, top.target.slug);
    const detail = detailData();
    if (detail) return cardKey(detail.category, detail.slug);
    return "";
  });

  const updateDetailState = (patch: Partial<DetailState>) => {
    if (props.stack().length > 0) {
      props.onUpdateState(patch);
    } else {
      previewState.update((state) => ({ ...state, ...patch }));
    }
  };
  const setFilter = (field: string, value: string | undefined) => {
    props.browse.filters.update((current) => {
      const next = { ...current };
      if (value === undefined) {
        delete next[field as keyof typeof next];
      } else {
        (next as Record<string, string | boolean | undefined>)[field] = value;
      }
      return next;
    });
    props.browse.page.set(0);
    props.onClearSelection();
  };
  const toggleOwnedFilter = () => {
    props.browse.filters.update((current) => {
      const next = { ...current };
      if (next.owned) delete next.owned;
      else next.owned = true;
      return next;
    });
    props.browse.page.set(0);
    props.onClearSelection();
  };
  const toggleCompletedFilter = () => {
    props.browse.filters.update((current) => {
      const next = { ...current };
      if (next.completed) delete next.completed;
      else next.completed = true;
      return next;
    });
    props.browse.page.set(0);
    props.onClearSelection();
  };
  const clearFilters = () => {
    props.browse.filters.set({});
    props.browse.page.set(0);
    props.onClearSelection();
  };
  const clearSearch = () => {
    props.browse.query.set("");
    props.browse.expandedGroups.set({});
    searchCategory.set(null);
    props.onClearSelection();
  };
  const selectTab = (key: EncyclopediaTabKey) => {
    props.browse.tab.set(key);
    props.browse.query.set("");
    props.browse.filters.set({});
    props.browse.filterOpen.set(false);
    props.browse.page.set(0);
    props.browse.expandedGroups.set({});
    props.browse.expanded.set(false);
    searchCategory.set(null);
    props.onClearSelection();
  };
  const openCard = (card: EncyclopediaCard) => {
    props.onSelectCard({
      category: card.category,
      slug: card.slug,
      name: card.plainName,
      trailName: card.plainName,
    });
  };
  const openSearchEntry = (entry: SearchEntry) => {
    props.onSelectCard({
      category: entry.category,
      slug: entry.slug,
      name: entry.plainName,
      trailName: entry.plainName,
    });
  };
  const runRefresh = () => {
    if (refreshBusy()) return;
    refreshBusy.set(true);
    EncyclopediaBridge.refresh()
      .then((receipt) => {
        refreshBusy.set(false);
        statusRevision.update((value) => value + 1);
        retryRevision.update((value) => value + 1);
        pushNotification({
          tone: receipt.ok ? "accent" : "warning",
          title: "游戏资料库",
          message: receipt.message,
          source: "encyclopedia",
          testID: "encyclopedia-refresh-notification",
        });
      })
      .catch(() => {
        refreshBusy.set(false);
        pushNotification({
          tone: "warning",
          title: "游戏资料库",
          message: "检查更新暂时不可用",
          source: "encyclopedia",
          testID: "encyclopedia-refresh-notification",
        });
      });
  };
  const confirmReset = () => {
    resetDialogOpen.set(false);
    const receipt = EncyclopediaBridge.resetCache();
    statusRevision.update((value) => value + 1);
    retryRevision.update((value) => value + 1);
    pushNotification({
      tone: receipt.ok ? "accent" : "warning",
      title: "游戏资料库",
      message: receipt.message,
      source: "encyclopedia",
      testID: "encyclopedia-reset-notification",
    });
    if (receipt.ok) sourceOpen.set(false);
  };

  effect(() => {
    if (!props.active()) return;
    const removeFocus = keymap.bind(
      "mod+f",
      () => {
        if (props.browse.expanded()) props.browse.expanded.set(false);
        Promise.resolve().then(() => searchRef()?.focus());
      },
      { when: "always" },
    );
    return () => {
      removeFocus();
    };
  });

  effect(() => {
    if (!props.active() || sourceOpen() || resetDialogOpen()) return;
    const removeEscape = keymap.bind(
      "escape",
      () => {
        if (props.browse.query().length > 0) {
          clearSearch();
          Promise.resolve().then(() => searchRef()?.focus());
        } else if (props.browse.expanded()) {
          props.browse.expanded.set(false);
        }
      },
      { when: "always" },
    );
    return () => {
      removeEscape();
    };
  });

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const hasOwnedFilter = () =>
    props.uid() != null &&
    ["characters", "weapons", "artifacts", "materials"].includes(props.browse.tab());
  const hasCompletedFilter = () =>
    props.uid() != null && props.browse.tab() === "achievements";
  const isGrid = () => props.browse.view() === "grid";
  const renderedSearchEntries = (): SearchEntry[] => {
    if (searchCategory() != null) return searchGroupData()?.entries ?? [];
    return [];
  };
  const tableColumns: DataTableColumn<EncyclopediaCard>[] = [
    {
      key: "name",
      label: "名称",
      flex: 1.8,
      minWidth: 140,
      render: (row, state) => (
        <View style={{ minWidth: 0, flexDirection: "row", alignItems: "center", gap: SPACE_2, flex: 1 }}>
          <EntryImage
            category={row.category}
            slug={row.slug}
            size={24}
            rarity={row.rarity}
            accessibilityLabel={row.name}
          />
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: BODY,
              fontWeight: state.selected ? "500" : "400",
              color: state.selected ? p().navActiveInk : p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.name}
          </Text>
        </View>
      ),
    },
    {
      key: "rarity",
      label: "星级",
      numeric: true,
      flex: 0.5,
      minWidth: 56,
      value: (row) => (row.rarity != null ? `${row.rarity} 星` : "—"),
    },
    {
      key: "facts",
      label: "概览",
      flex: 1.4,
      minWidth: 90,
      value: (row) => row.facts,
    },
    {
      key: "owned",
      label: "状态",
      flex: 0.9,
      minWidth: 84,
      render: (row) => (
        <If when={row.ownedLabel}>
          {(label) => (
            <OwnedBadge
              testID={`encyclopedia-owned-${row.category}-${row.slug}`}
              label={label()}
            />
          )}
        </If>
      ),
    },
  ];
  const detail = () => detailData();
  const cards = () => browseData()?.cards ?? [];
  const expanded = () => props.browse.expanded();
  const splitTemplate = () =>
    detailData() == null
      ? "minmax(0, 1fr)"
      : stacked()
        ? "minmax(0, 1fr)"
        : "minmax(0, 3fr) minmax(0, 2fr)";

  const renderDetail = () => (
    <If when={detail()}>
      {(item) => (
        <Each of={[`${item().category}-${item().slug}`]} key={(key) => key}>
          {() => (
            <DetailView
              detail={() => item()}
              stack={props.stack}
              origin={props.origin}
              state={topState}
              columns={detailColumns()}
              expanded={expanded()}
              uid={props.uid}
              onBack={props.onBack}
              onBackTo={props.onBackTo}
              onStayInLibrary={props.onStayInLibrary}
              onOpenLink={props.onOpenDetail}
              onUpdateState={updateDetailState}
              onToggleExpand={() =>
                props.browse.expanded.update((value) => !value)
              }
              onOpenPanel={props.onOpenPanel}
            />
          )}
        </Each>
      )}
    </If>
  );

  const renderMaster = () => (
    <View
      testID="encyclopedia-master"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <If
        when={searchData() != null}
        else={
          <If when={browseData() != null}>
            <View
              testID="encyclopedia-browse"
              style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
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
                <Text
                  testID="encyclopedia-count"
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`共 ${browseData()?.total ?? 0} ${tabMeta()?.unit ?? ""}`}
                </Text>
                <View style={{ flex: 1, minWidth: 0 }} />
                <If when={summaryValues().length > 0}>
                  <PillBadge testID="encyclopedia-filter-summary" label={`已筛选 ${summaryValues().length} 项`} tone="accent" />
                </If>
              </View>
              <If when={(browseData()?.total ?? 0) > 0}>
                <If when={isGrid()}>
                  <View
                    testID="encyclopedia-list"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: `repeat(${columns()}, minmax(0, 1fr))`,
                      gap: SPACE_3,
                    }}
                  >
                    <Each
                      of={cards()}
                      key={(card) => cardKey(card.category, card.slug)}
                    >
                      {(card) => (
                        <EntryCard
                          card={card()}
                          selected={selectedKey() === cardKey(card().category, card().slug)}
                          onPress={() => openCard(card())}
                        />
                      )}
                    </Each>
                  </View>
                </If>
                <If when={!isGrid()}>
                  <DataTable
                    testID="encyclopedia-table"
                    label={`${activeTab()}资料表`}
                    columns={tableColumns}
                    rows={cards()}
                    rowKey={(row) => cardKey(row.category, row.slug)}
                    rowTestID={(row) =>
                      `encyclopedia-table-row-${row.category}-${row.slug}`
                    }
                    selectedKey={selectedKey()}
                    onRowPress={(row) => openCard(row)}
                  />
                </If>
              </If>
              <If
                when={(browseData()?.total ?? 0) === 0}
                else={
                  <If when={(browseData()?.pageCount ?? 0) > 1}>
                    <View
                      testID="encyclopedia-pagination"
                      style={{ width: "100%", minWidth: 0 }}
                    >
                      <Pagination
                        testID="encyclopedia-pager"
                        page={browseData()?.page ?? 0}
                        pageCount={browseData()?.pageCount ?? 1}
                        status={`共 ${browseData()?.total ?? 0} ${tabMeta()?.unit ?? ""} · 第 ${(browseData()?.page ?? 0) + 1} / ${browseData()?.pageCount ?? 1} 页`}
                        statusTestID="encyclopedia-page-status"
                        prevTestID="encyclopedia-prev"
                        nextTestID="encyclopedia-next"
                        onChange={(page) => {
                          props.browse.page.set(page);
                          props.onClearSelection();
                        }}
                      />
                    </View>
                  </If>
                }
              >
                <EmptyState
                  testID="encyclopedia-empty"
                  title={
                    filtersActive()
                      ? `没有符合当前筛选条件的${activeTab()}`
                      : `没有${activeTab()}资料`
                  }
                  action={
                    <If when={filtersActive()}>
                      <Button
                        testID="encyclopedia-clear-filters"
                        label="清除筛选"
                        variant="primary"
                        onPress={clearFilters}
                      />
                    </If>
                  }
                />
              </If>
            </View>
          </If>
        }
      >
        <View
          testID="encyclopedia-search-results"
          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
        >
          <If
            when={(searchData()?.total ?? 0) > 0}
            else={
              <EmptyState
                testID="encyclopedia-search-empty"
                title={`没有找到与「${queryText()}」相关的资料`}
                action={
                  <Button
                    testID="encyclopedia-search-empty-clear"
                    label="清空搜索并返回目录"
                    variant="primary"
                    onPress={clearSearch}
                  />
                }
              />
            }
          >
            <Text
              testID="encyclopedia-search-summary"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {searchData()?.summary ?? ""}
            </Text>
            <View
              testID="encyclopedia-search-categories"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <FilterChip
                label={`全部 ${searchData()?.total ?? 0}`}
                testID="encyclopedia-search-category-all"
                selected={searchCategory() === null}
                onPress={() => searchCategory.set(null)}
              />
              <Each of={searchData()?.groups ?? []} key={(group) => group.key}>
                {(group) => (
                  <FilterChip
                    label={`${group().label} ${group().total}`}
                    testID={`encyclopedia-search-category-${group().key}`}
                    selected={searchCategory() === group().key}
                    onPress={() => searchCategory.set(group().key)}
                  />
                )}
              </Each>
            </View>
            <View
              testID="encyclopedia-search-stream"
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <If
                when={searchCategory() != null}
                else={
                  <Each of={searchData()?.groups ?? []} key={(group) => group.key}>
                    {(group) => (
                      <View
                        testID={`encyclopedia-search-group-${group().key}`}
                        style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
                      >
                        <View
                          style={{
                            width: "100%",
                            minWidth: 0,
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: SPACE_2,
                            paddingVertical: SPACE_1,
                          }}
                        >
                          <Text
                            style={{
                              fontSize: CONTROL,
                              fontWeight: "600",
                              color: p().ink,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {`${group().label} · ${group().total} 项`}
                          </Text>
                          <If when={group().total > group().entries.length}>
                            <Button
                              testID={`encyclopedia-search-expand-${group().key}`}
                              label={`查看全部 ${group().total} 条`}
                              variant="secondary"
                              onPress={() => searchCategory.set(group().key)}
                            />
                          </If>
                        </View>
                        <Each
                          of={group().entries}
                          key={(entry) => `${entry.category}-${entry.slug}`}
                        >
                          {(entry) => (
                            <SearchRow
                              entry={entry()}
                              query={queryText()}
                              selected={
                                selectedKey() ===
                                cardKey(entry().category, entry().slug)
                              }
                              onPress={() => openSearchEntry(entry())}
                            />
                          )}
                        </Each>
                      </View>
                    )}
                  </Each>
                }
              >
                <Each
                  of={renderedSearchEntries()}
                  key={(entry) => `${entry.category}-${entry.slug}`}
                >
                  {(entry) => (
                    <SearchRow
                      entry={entry()}
                      query={queryText()}
                      selected={
                        selectedKey() === cardKey(entry().category, entry().slug)
                      }
                      onPress={() => openSearchEntry(entry())}
                    />
                  )}
                </Each>
              </If>
            </View>
          </If>
        </View>
      </If>
    </View>
  );

  const renderFilters = () => (
    <ToolbarCard testID="encyclopedia-filter-bar" style={{ alignItems: "center" }}>
      <View
        testID="encyclopedia-filter-row"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: TOOLBAR_CARD_GAP,
        }}
      >
        <ToolbarGroup
          testID="encyclopedia-filter-left"
          style={{ maxWidth: "100%" }}
        >
          <InlineField
            label="搜索资料"
            testID="encyclopedia-search-field"
            labelTestID="encyclopedia-search-label"
          >
            <TextInput
              testID="encyclopedia-search"
              clearTestID="encyclopedia-search-clear"
              size="sm"
              accessibilityLabel="搜索资料"
              placeholder="全局搜索名称、效果、版本…"
              value={props.browse.query()}
              controlRef={(node) => searchRef.set(node)}
              onClear={clearSearch}
              onChange={(event) => {
                props.browse.query.set(event.value);
                props.browse.expandedGroups.set({});
                searchCategory.set(null);
                props.onClearSelection();
              }}
              style={{ width: FILTER_BAR_SEARCH_WIDTH_220 }}
            />
          </InlineField>
          <If when={browseData() != null}>
            <Each of={filterGroups()} key={(group) => group.field}>
              {(group, index) => {
                const spec = group();
                const field = spec.field;
                if (field === "element") {
                  return (
                    <View
                      testID={spec.testId}
                      style={{
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_1,
                        flexWrap: "wrap",
                      }}
                    >
                      <Each of={ELEMENT_ORDER} key={(item) => item.key}>
                        {(item) => (
                          <IconButton
                            icon={item().icon}
                            label={item().label}
                            tooltip={item().label}
                            variant="outline"
                            testID={`encyclopedia-filter-element-${item().key}`}
                            selected={filterValue(field) === item().label}
                            size={28}
                            onPress={() =>
                              setFilter(
                                field,
                                filterValue(field) === item().label
                                  ? undefined
                                  : item().label,
                              )
                            }
                          />
                        )}
                      </Each>
                    </View>
                  );
                }
                if (field === "set") {
                  return (
                    <InlineField
                      label={spec.label}
                      testID={`${spec.testId}-field`}
                      labelTestID={`${spec.testId}-label`}
                    >
                      <SetFilterPopover
                        options={spec.options}
                        value={filterValue(field)}
                        onChange={(value) => setFilter(field, value)}
                      />
                    </InlineField>
                  );
                }
                return (
                  <InlineField
                    label={spec.label}
                    testID={`${spec.testId}-field`}
                    labelTestID={`${spec.testId}-label`}
                  >
                    <SelectControl
                      label={spec.label}
                      testID={spec.testId}
                      menuTestID={`${spec.testId}-menu`}
                      size="sm"
                      value={filterValue(field) ?? ""}
                      options={[
                        { value: "", label: `全部${spec.label}` },
                        ...spec.options.map((option) => ({
                          value: option.value,
                          label: option.label,
                        })),
                      ]}
                      onChange={(value) =>
                        setFilter(field, value.length > 0 ? value : undefined)
                      }
                      style={{ width: TOOLBAR_SORT_WIDTH }}
                    />
                  </InlineField>
                );
              }}
            </Each>
            <If when={hasOwnedFilter()}>
              <FilterChip
                label="仅看已拥有"
                icon={ICON_CHECK}
                testID="encyclopedia-only-owned"
                selected={props.browse.filters().owned === true}
                onPress={toggleOwnedFilter}
              />
            </If>
            <If when={hasCompletedFilter()}>
              <FilterChip
                label="仅看已完成"
                icon={ICON_CHECK}
                testID="encyclopedia-only-completed"
                selected={props.browse.filters().completed === true}
                onPress={toggleCompletedFilter}
              />
            </If>
            <If when={filtersActive()}>
              <Button
                label="重置筛选"
                variant="ghost"
                size="xs"
                testID="encyclopedia-filter-clear"
                onPress={clearFilters}
              />
            </If>
          </If>
        </ToolbarGroup>
        <ToolbarGroup
          align="end"
          testID="encyclopedia-filter-right"
          style={{ maxWidth: "100%" }}
        >
          <If when={browseData() != null}>
            <InlineField
              label="排序"
              testID="encyclopedia-sort-field"
              labelTestID="encyclopedia-sort-label"
            >
              <SelectControl
                label="排序"
                testID="encyclopedia-sort"
                menuTestID="encyclopedia-sort-menu"
                size="sm"
                value={props.browse.sort()}
                options={SORT_OPTIONS}
                onChange={(value) => {
                  props.browse.sort.set(value as EncyclopediaSort);
                  props.browse.page.set(0);
                  props.onClearSelection();
                }}
                style={{ width: TOOLBAR_SORT_WIDTH }}
              />
            </InlineField>
            <View style={{ minWidth: 0, flexShrink: 0 }}>
              <SegmentedControl
                label="浏览视图"
                testID="encyclopedia-view"
                value={props.browse.view()}
                options={VIEW_OPTIONS}
                onChange={(value) => props.browse.view.set(value as EncyclopediaView)}
              />
            </View>
          </If>
        </ToolbarGroup>
      </View>
    </ToolbarCard>
  );

  return (
    <Scroll style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
      <View
        onLayout={(event) => {
          const measured = event.bounds.size.width;
          if (measured > 0 && Math.abs(measured - width()) > 0.5) {
            width.set(measured);
          }
        }}
        style={{
          width: "100%",
          minWidth: 0,
          alignItems: "center",
        }}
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
            title="游戏资料库"
            actions={
              <View
                testID="encyclopedia-header-actions"
                style={{
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <Button
                  label={`资料版本 ${status().gameVersion || "—"}`}
                  variant="outline"
                  testID="encyclopedia-source-trigger"
                  controlRef={(node) => sourceAnchor.set(node)}
                  expanded={sourceOpen()}
                  trailingIcon={ICON_CHEVRON_DOWN}
                  onPress={() => sourceOpen.update((value) => !value)}
                />
                <SourcePopover
                  status={status}
                  anchor={sourceAnchor}
                  open={sourceOpen}
                  setOpen={(value) => sourceOpen.set(value)}
                  busy={refreshBusy}
                  onRefresh={runRefresh}
                  onResetRequest={() => {
                    sourceOpen.set(false);
                    resetDialogOpen.set(true);
                  }}
                />
              </View>
            }
          />

          <If when={status().available}>
            <If when={status().warning}>
              {(warning) => (
                <AlertBanner
                  testID="encyclopedia-warning-banner"
                  tone="warning"
                  message={warning()}
                />
              )}
            </If>
            <View
              testID="encyclopedia-page"
              style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
            >
              <PageTabs
                label="资料分类"
                testIDPrefix="encyclopedia-tab"
                value={props.browse.tab()}
                options={status().tabs.map((tab) => ({
                  value: tab.key,
                  label: tab.label,
                }))}
                onChange={(value) => selectTab(value as EncyclopediaTabKey)}
              />
              <If when={!expanded()}>{renderFilters()}</If>
              <If when={expanded()}>
                <Card
                  testID="encyclopedia-detail-panel"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    padding: SPACE_3,
                    alignItems: "stretch",
                  }}
                >
                  {renderDetail()}
                </Card>
              </If>
              <If
                when={!expanded()}
                else={<></>}
              >
                <View
                  testID="encyclopedia-split"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: "grid",
                    gridTemplateColumns: splitTemplate(),
                    gap: SPACE_3,
                    alignItems: "start",
                  }}
                >
                  {renderMaster()}
                  <If when={detailData() != null}>
                    <Card
                      testID="encyclopedia-detail-panel"
                      style={{
                        width: "100%",
                        minWidth: 0,
                        padding: SPACE_3,
                        alignItems: "stretch",
                      }}
                    >
                      {renderDetail()}
                    </Card>
                  </If>
                </View>
              </If>
            </View>
          </If>
          <If
            when={!status().available}
            else={<></>}
          >
            <View testID="encyclopedia-page" style={{ width: "100%", minWidth: 0 }}>
              <EmptyState
                testID="encyclopedia-unavailable"
                title="游戏资料暂时不可用"
                action={
                  <Button
                    testID="encyclopedia-retry"
                    label="重试"
                    variant="primary"
                    onPress={() => {
                      EncyclopediaBridge.retry();
                      retryRevision.update((value) => value + 1);
                    }}
                  />
                }
              />
            </View>
          </If>
          <ConfirmDialog
            open={resetDialogOpen()}
            title="重置资料包缓存"
            description="清除已下载的资料包缓存并恢复内置资料包；本地数据与设置保持不变。"
            confirmLabel="重置资料包缓存"
            destructive={false}
            testID="encyclopedia-reset-dialog"
            restoreFocus={() => sourceAnchor()?.focus()}
            onCancel={() => resetDialogOpen.set(false)}
            onConfirm={confirmReset}
          />
        </View>
      </View>
    </Scroll>
  );
}
