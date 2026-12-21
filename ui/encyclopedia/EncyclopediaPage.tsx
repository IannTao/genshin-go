//! TSX game library page: nine catalog tabs, collapsible multi-condition
//! filters, grouped Chinese search, detail stack and live calculations.

import { Scroll, Text, View, computed, signal } from "nsh";
import { Button as BaseButton, Input as BaseInput } from "nsh/base";
import {
  Card,
  CardHeading,
  Icon,
  PillBadge,
  RarityBadge,
} from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
} from "../design/spacing";
import { p } from "../design/tokens";
import {
  BODY,
  CARD_HEADING,
  CONTROL,
  META,
  PAGE_TITLE,
} from "../design/typography";
import type { PageKey } from "../shell/navigation";
import {
  browseEncyclopedia,
  detailEncyclopedia,
  encyclopediaStatus,
  searchEncyclopedia,
  searchEncyclopediaGroup,
} from "./bridge";
import { DetailView } from "./DetailView";
import {
  EntryImage,
  EmptyPanel,
  EncyclopediaPager,
  focusRing,
  motionMs,
} from "./parts";
import type { EncyclopediaBrowseState } from "./state";
import type {
  DetailResponse,
  DetailState,
  EncyclopediaCard,
  EncyclopediaRouteEntry,
  EncyclopediaTabKey,
  LinkRef,
  SearchEntry,
} from "./types";

export interface EncyclopediaPageProps {
  active: () => boolean;
  browse: EncyclopediaBrowseState;
  stack: () => EncyclopediaRouteEntry[];
  origin: () => PageKey | null;
  onBack: () => void;
  onOpenDetail: (target: LinkRef) => void;
  onUpdateState: (patch: Partial<DetailState>) => void;
}

const PAGE_SIZE = 8;

function defaultDetailState(): DetailState {
  return {
    level: 1,
    phase: 0,
    rank: 1,
    talentLevel: 1,
    memberPage: 0,
    characterPage: 0,
    weaponPage: 0,
  };
}

function FilterChip(props: {
  label: string;
  selected: boolean;
  testID?: string;
  onPress: () => void;
}) {
  return (
    <BaseButton
      testID={props.testID}
      selected={props.selected}
      accessibilityLabel={props.label}
      accessibilityState={{ selected: props.selected }}
      onPress={props.onPress}
      style={{
        minHeight: 28,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: props.selected ? p().navActiveBg : p().card,
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().controlHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text
        style={{
          fontSize: BODY,
          fontWeight: props.selected ? "600" : "400",
          color: props.selected ? p().navActiveInk : p().mutedInk,
        }}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}

function EntryCardButton(props: {
  card: EncyclopediaCard;
  onPress: () => void;
}) {
  const card = props.card;
  const suffix = `${card.category}-${card.slug}`;
  return (
    <BaseButton
      testID={`encyclopedia-card-${suffix}`}
      role="button"
      accessibilityLabel={card.name}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_3,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        flexDirection: "column",
        alignItems: "stretch",
        overflow: "hidden",
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().cardHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <EntryImage category={card.category} slug={card.slug} size={56} />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <Text
            testID={`encyclopedia-title-${suffix}`}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              minWidth: 0,
            }}
          >
            {card.name}
          </Text>
          <View
            testID={`encyclopedia-meta-${suffix}`}
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <If when={card.rarity != null}>
              <RarityBadge rarity={card.rarity ?? 0} />
            </If>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {card.facts}
            </Text>
          </View>
        </View>
      </View>
      <If when={card.blurb.length > 0}>
        <Text
          testID={`encyclopedia-blurb-${suffix}`}
          style={{
            fontSize: META,
            color: p().mutedInk,
            minWidth: 0,
          }}
        >
          {card.blurb}
        </Text>
      </If>
    </BaseButton>
  );
}

function SearchRow(props: { entry: SearchEntry; onPress: () => void }) {
  const entry = props.entry;
  return (
    <BaseButton
      testID={`encyclopedia-result-${entry.category}-${entry.slug}`}
      role="button"
      accessibilityLabel={entry.name}
      onPress={props.onPress}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        paddingVertical: SPACE_2,
        paddingHorizontal: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().cardHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <EntryImage category={entry.category} slug={entry.slug} size={32} />
      <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
        <Text
          style={{
            fontSize: CONTROL,
            fontWeight: "600",
            color: p().ink,
            minWidth: 0,
          }}
        >
          {entry.name}
        </Text>
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {`${entry.categoryLabel} · ${entry.facts}`}
        </Text>
      </View>
    </BaseButton>
  );
}

export function EncyclopediaPage(props: EncyclopediaPageProps) {
  const width = signal(1040);
  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const columns = computed(() => {
    const current = width();
    if (current < OVERVIEW_ONE_COLUMN_WIDTH) return 1;
    if (current < OVERVIEW_TWO_COLUMN_WIDTH) return 2;
    return 4;
  });
  const detailColumns = computed(() =>
    width() < OVERVIEW_ONE_COLUMN_WIDTH ? 1 : 2,
  );
  const status = computed(() => {
    props.active();
    return encyclopediaStatus();
  });
  const queryText = computed(() => props.browse.query().trim());
  const stackLength = computed(() => props.stack().length);
  const topState = () => {
    const stack = props.stack();
    return stack.length > 0 ? stack[stack.length - 1].state : defaultDetailState();
  };
  const browseData = computed(() => {
    if (!status().available) return null;
    if (queryText().length > 0) return null;
    props.active();
    return browseEncyclopedia(
      props.browse.tab(),
      props.browse.filters(),
      props.browse.page(),
      PAGE_SIZE,
    );
  });
  const searchData = computed(() => {
    if (!status().available) return null;
    const query = queryText();
    if (query.length === 0) return null;
    props.active();
    return searchEncyclopedia(query);
  });
  const detailData = computed<DetailResponse | null>(() => {
    if (!status().available) return null;
    const stack = props.stack();
    const top = stack[stack.length - 1];
    if (!top) return null;
    props.active();
    return detailEncyclopedia(top.target, top.state);
  });

  const activeTab = computed(() => {
    const key = props.browse.tab();
    return status().tabs.find((tab) => tab.key === key)?.label ?? "";
  });
  const setFilter = (field: string, value: string | undefined) => {
    props.browse.filters.update((current) => {
      const next = { ...current };
      if (value === undefined) {
        delete next[field as keyof typeof next];
      } else {
        next[field as keyof typeof next] = value;
      }
      return next;
    });
    props.browse.page.set(0);
  };
  const clearFilters = () => {
    props.browse.filters.set({});
    props.browse.page.set(0);
  };
  const selectTab = (key: EncyclopediaTabKey) => {
    props.browse.tab.set(key);
    props.browse.query.set("");
    props.browse.filters.set({});
    props.browse.filterOpen.set(false);
    props.browse.page.set(0);
    props.browse.expandedGroups.set({});
  };
  const openCard = (card: EncyclopediaCard) => {
    props.onOpenDetail({
      category: card.category,
      slug: card.slug,
      name: card.plainName,
      trailName: card.plainName,
    });
  };
  const openSearchEntry = (entry: SearchEntry) => {
    props.onOpenDetail({
      category: entry.category,
      slug: entry.slug,
      name: entry.plainName,
      trailName: entry.plainName,
    });
  };
  const toggleSearchGroup = (groupKey: EncyclopediaTabKey) => {
    const existing = props.browse.expandedGroups()[groupKey];
    if (existing) {
      props.browse.expandedGroups.update((current) => {
        const next = { ...current };
        delete next[groupKey];
        return next;
      });
      return;
    }
    const response = searchEncyclopediaGroup(queryText(), groupKey);
    props.browse.expandedGroups.update((current) => ({
      ...current,
      [groupKey]: response.entries ?? [],
    }));
  };

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const tabMeta = computed(() =>
    status().tabs.find((tab) => tab.key === props.browse.tab()),
  );
  const summaryValues = computed(() => browseData()?.summary ?? []);
  const filterGroups = computed(() => browseData()?.filterGroups ?? []);
  const filtersActive = computed(() => summaryValues().length > 0);
  const filterValue = (field: string): string | undefined => {
    const filters = props.browse.filters();
    return filters[field as keyof typeof filters];
  };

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
          <View
            testID="launcher-page-title"
            style={{
              width: "100%",
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "flex-start",
              gap: SPACE_3,
            }}
          >
            <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
              <Text
                style={{
                  fontSize: PAGE_TITLE,
                  fontWeight: "400",
                  color: p().ink,
                }}
              >
                游戏资料库
              </Text>
            </View>
          </View>

          <If
            when={status().available}
            else={
              <View testID="encyclopedia-page" style={{ width: "100%", minWidth: 0 }}>
                <EmptyPanel
                  testID="encyclopedia-unavailable"
                  title="游戏资料暂时不可用"
                  message="可以稍后重新打开本页；游戏管理、祈愿与成就记录不受影响。"
                />
              </View>
            }
          >
            <View
              testID="encyclopedia-page"
              style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
            >
              <View
                testID="encyclopedia-header"
                style={{
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <PillBadge
                  testID="encyclopedia-version"
                  label={`资料版本 ${status().gameVersion}`}
                />
              </View>

              <If when={stackLength() === 0}>
                <View
                  testID="encyclopedia-controls"
                  style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                >
                  <View
                    testID="encyclopedia-tabs"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                      padding: SPACE_2,
                      borderRadius: RADIUS_CONTROL,
                      borderWidth: 1,
                      borderColor: p().border,
                      backgroundColor: p().card,
                    }}
                  >
                    <Each of={status().tabs} key={(tab) => tab.key}>
                      {(tab) => (
                        <FilterChip
                          label={tab().label}
                          testID={`encyclopedia-tab-${tab().key}`}
                          selected={props.browse.tab() === tab().key}
                          onPress={() => selectTab(tab().key)}
                        />
                      )}
                    </Each>
                  </View>
                  <View
                    testID="encyclopedia-search-row"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <BaseInput
                      testID="encyclopedia-search"
                      accessibilityLabel="搜索中文名称、称号、材料或效果关键词"
                      placeholder="搜索中文名称、称号、材料或效果关键词"
                      value={props.browse.query()}
                      onChange={(event) => {
                        props.browse.query.set(event.value);
                        props.browse.expandedGroups.set({});
                      }}
                      style={{
                        width: "100%",
                        maxWidth: 320,
                        height: 36,
                        minWidth: 0,
                        paddingHorizontal: SPACE_3,
                        borderRadius: RADIUS_CONTROL,
                        borderWidth: 1,
                        borderColor: p().border,
                        backgroundColor: p().card,
                        fontSize: CONTROL,
                        color: p().ink,
                        placeholderColor: p().mutedInk,
                        caretColor: p().ink,
                      }}
                      focusVisibleStyle={focusRing()}
                    />
                    <If when={queryText().length > 0}>
                      <ButtonClearSearch onPress={() => {
                        props.browse.query.set("");
                        props.browse.expandedGroups.set({});
                      }} />
                    </If>
                  </View>
                </View>
              </If>

              <If
                when={stackLength() > 0 && detailData() != null}
                else={
                  <If
                    when={searchData() != null}
                    else={
                      <If when={browseData() != null}>
                        <View
                          testID="encyclopedia-browse"
                          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                        >
                          <View
                            testID="encyclopedia-browse-toolbar"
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
                            <If when={browseData()?.hasFilters ?? false}>
                              <BaseButton
                                testID="encyclopedia-filter-toggle"
                                accessibilityLabel="筛选"
                                expanded={props.browse.filterOpen()}
                                accessibilityState={{
                                  expanded: props.browse.filterOpen(),
                                }}
                                onPress={() =>
                                  props.browse.filterOpen.update((open) => !open)
                                }
                                style={{
                                  minHeight: 36,
                                  paddingHorizontal: SPACE_4,
                                  paddingVertical: SPACE_2,
                                  borderRadius: RADIUS_CONTROL,
                                  borderWidth: 1,
                                  borderColor: p().border,
                                  backgroundColor: p().card,
                                  flexDirection: "row",
                                  alignItems: "center",
                                  gap: SPACE_2,
                                  transitionProperty: "background-color",
                                  transitionDuration: motionMs(120),
                                }}
                                hoverStyle={{ backgroundColor: p().buttonHoverBg }}
                                activeStyle={{ backgroundColor: p().buttonPressBg }}
                                focusVisibleStyle={focusRing()}
                              >
                                <Text
                                  style={{
                                    fontSize: CONTROL,
                                    fontWeight: "600",
                                    color: p().ink,
                                  }}
                                >
                                  筛选
                                </Text>
                                <Icon
                                  markup={
                                    props.browse.filterOpen()
                                      ? ICON_CHEVRON_UP
                                      : ICON_CHEVRON_DOWN
                                  }
                                  color={p().mutedInk}
                                  size={16}
                                />
                              </BaseButton>
                            </If>
                          </View>

                          <If when={filtersActive()}>
                            <View
                              testID="encyclopedia-filter-summary"
                              style={{
                                width: "100%",
                                minWidth: 0,
                                flexDirection: "row",
                                flexWrap: "wrap",
                                alignItems: "center",
                                gap: SPACE_2,
                              }}
                            >
                              <Text style={{ fontSize: META, color: p().mutedInk }}>
                                已选条件
                              </Text>
                              <Each of={summaryValues()} key="index">
                                {(summary) => <PillBadge label={summary()} />}
                              </Each>
                              <BaseButton
                                testID="encyclopedia-filter-clear"
                                accessibilityLabel="清除筛选"
                                onPress={clearFilters}
                                style={{
                                  minHeight: 28,
                                  paddingHorizontal: SPACE_2,
                                  paddingVertical: SPACE_1,
                                  borderRadius: RADIUS_CONTROL,
                                  borderWidth: 1,
                                  borderColor: p().border,
                                  backgroundColor: p().card,
                                }}
                                hoverStyle={{ backgroundColor: p().buttonHoverBg }}
                                activeStyle={{ backgroundColor: p().buttonPressBg }}
                                focusVisibleStyle={focusRing()}
                              >
                                <Text
                                  style={{
                                    fontSize: BODY,
                                    fontWeight: "600",
                                    color: p().ink,
                                  }}
                                >
                                  清除筛选
                                </Text>
                              </BaseButton>
                            </View>
                          </If>

                          <If when={props.browse.filterOpen()}>
                            <Card
                              testID="encyclopedia-filters"
                              style={{
                                width: "100%",
                                minWidth: 0,
                                padding: SPACE_3,
                                gap: SPACE_2,
                                alignItems: "stretch",
                              }}
                            >
                              <Each of={filterGroups()} key={(group) => group.field}>
                                {(group) => (
                                  <View
                                    testID={group().testId}
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                      flexDirection: "row",
                                      flexWrap: "wrap",
                                      alignItems: "center",
                                      gap: SPACE_2,
                                    }}
                                  >
                                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                                      {group().label}
                                    </Text>
                                    <FilterChip
                                      label="全部"
                                      selected={filterValue(group().field) === undefined}
                                      onPress={() => setFilter(group().field, undefined)}
                                    />
                                    <Each
                                      of={group().options}
                                      key={(option) => `${group().field}-${option.value}`}
                                    >
                                      {(option) => (
                                        <FilterChip
                                          label={option().label}
                                          selected={
                                            filterValue(group().field) === option().value
                                          }
                                          onPress={() =>
                                            setFilter(group().field, option().value)
                                          }
                                        />
                                      )}
                                    </Each>
                                  </View>
                                )}
                              </Each>
                            </Card>
                          </If>

                          <If
                            when={(browseData()?.total ?? 0) > 0}
                            else={
                              <EmptyPanel
                                testID="encyclopedia-empty"
                                title={
                                  filtersActive()
                                    ? `没有符合当前筛选条件的${activeTab()}`
                                    : `暂无${activeTab()}资料`
                                }
                                message="可以调整筛选条件，或换一个分类继续浏览。"
                                action={
                                  <If when={filtersActive()}>
                                    <BaseButton
                                      testID="encyclopedia-clear-filters"
                                      accessibilityLabel="清除筛选"
                                      onPress={clearFilters}
                                      style={{
                                        minHeight: 28,
                                        paddingHorizontal: SPACE_2,
                                        paddingVertical: SPACE_1,
                                        borderRadius: RADIUS_CONTROL,
                                        borderWidth: 1,
                                        borderColor: p().border,
                                        backgroundColor: p().card,
                                      }}
                                      hoverStyle={{ backgroundColor: p().buttonHoverBg }}
                                      activeStyle={{ backgroundColor: p().buttonPressBg }}
                                      focusVisibleStyle={focusRing()}
                                    >
                                      <Text
                                        style={{
                                          fontSize: BODY,
                                          fontWeight: "600",
                                          color: p().ink,
                                        }}
                                      >
                                        清除筛选
                                      </Text>
                                    </BaseButton>
                                  </If>
                                }
                              />
                            }
                          >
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
                                of={browseData()?.cards ?? []}
                                key={(card) => `${card.category}-${card.slug}`}
                              >
                                {(card) => (
                                  <EntryCardButton
                                    card={card()}
                                    onPress={() => openCard(card())}
                                  />
                                )}
                              </Each>
                            </View>
                          </If>

                          <If when={(browseData()?.pageCount ?? 0) > 1}>
                            <Card
                              testID="encyclopedia-pagination"
                              style={{
                                width: "100%",
                                minWidth: 0,
                                padding: SPACE_3,
                                alignItems: "stretch",
                              }}
                            >
                              <EncyclopediaPager
                                testID="encyclopedia-pager"
                                page={browseData()?.page ?? 0}
                                pageCount={browseData()?.pageCount ?? 1}
                                status={`共 ${browseData()?.total ?? 0} ${tabMeta()?.unit ?? ""} · 第 ${(browseData()?.page ?? 0) + 1} / ${browseData()?.pageCount ?? 1} 页`}
                                statusTestID="encyclopedia-page-status"
                                prevTestID="encyclopedia-prev"
                                nextTestID="encyclopedia-next"
                                onChange={(page) => props.browse.page.set(page)}
                              />
                            </Card>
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
                          <View style={{ gap: SPACE_2 }}>
                            <Text
                              style={{
                                fontSize: CONTROL,
                                fontWeight: "600",
                                color: p().ink,
                              }}
                            >
                              {`没有找到与「${queryText()}」相关的资料`}
                            </Text>
                            <Text style={{ fontSize: META, color: p().mutedInk }}>
                              可以换个中文名称、称号、材料或效果关键词再试一次。
                            </Text>
                          </View>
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
                        <Each
                          of={searchData()?.groups ?? []}
                          key={(group) => group.key}
                        >
                          {(group) => (
                            <Card
                              testID={`encyclopedia-search-group-${group().key}`}
                              style={{
                                width: "100%",
                                minWidth: 0,
                                padding: SPACE_3,
                                gap: SPACE_1,
                                alignItems: "stretch",
                              }}
                            >
                              <CardHeading>
                                {`${group().label} · ${group().total} 项`}
                              </CardHeading>
                              <If when={group().total > group().entries.length}>
                                <BaseButton
                                  testID={`encyclopedia-search-expand-${group().key}`}
                                  accessibilityLabel={
                                    props.browse.expandedGroups()[group().key]
                                      ? "收起搜索结果"
                                      : `查看全部 ${group().total} 条`
                                  }
                                  onPress={() => toggleSearchGroup(group().key)}
                                  style={{
                                    alignSelf: "flex-start",
                                    minHeight: 32,
                                    paddingHorizontal: SPACE_3,
                                    paddingVertical: SPACE_1,
                                    borderRadius: RADIUS_CONTROL,
                                    borderWidth: 1,
                                    borderColor: p().border,
                                    backgroundColor: p().card,
                                  }}
                                  hoverStyle={{ backgroundColor: p().buttonHoverBg }}
                                  activeStyle={{ backgroundColor: p().buttonPressBg }}
                                  focusVisibleStyle={focusRing()}
                                >
                                  <Text
                                    style={{
                                      fontSize: BODY,
                                      fontWeight: "600",
                                      color: p().ink,
                                    }}
                                  >
                                    {props.browse.expandedGroups()[group().key]
                                      ? "收起搜索结果"
                                      : `查看全部 ${group().total} 条`}
                                  </Text>
                                </BaseButton>
                              </If>
                              <If
                                when={props.browse.expandedGroups()[group().key] != null}
                                else={
                                  <View
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                      gap: SPACE_1,
                                    }}
                                  >
                                    <Each
                                      of={group().entries}
                                      key={(entry) => `${entry.category}-${entry.slug}`}
                                    >
                                      {(entry) => (
                                        <SearchRow
                                          entry={entry()}
                                          onPress={() => openSearchEntry(entry())}
                                        />
                                      )}
                                    </Each>
                                  </View>
                                }
                              >
                                <View
                                  testID="encyclopedia-search-rows"
                                  style={{
                                    width: "100%",
                                    minWidth: 0,
                                    gap: SPACE_1,
                                  }}
                                >
                                  <Each
                                    of={props.browse.expandedGroups()[group().key] ?? []}
                                    key={(entry) => `${entry.category}-${entry.slug}`}
                                  >
                                    {(entry) => (
                                      <SearchRow
                                        entry={entry()}
                                        onPress={() => openSearchEntry(entry())}
                                      />
                                    )}
                                  </Each>
                                </View>
                              </If>
                            </Card>
                          )}
                        </Each>
                      </If>
                    </View>
                  </If>
                }
              >
                <If when={detailData()}>
                  {(detail) => (
                    <Each
                      of={[`${detail().category}-${detail().slug}`]}
                      key={(key) => key}
                    >
                      {() => (
                        <DetailView
                          detail={() => detail()}
                          stack={props.stack}
                          origin={props.origin}
                          state={() => topState()}
                          columns={detailColumns()}
                          onBack={props.onBack}
                          onOpenLink={props.onOpenDetail}
                          onUpdateState={props.onUpdateState}
                        />
                      )}
                    </Each>
                  )}
                </If>
              </If>
            </View>
          </If>
        </View>
      </View>
    </Scroll>
  );
}

function ButtonClearSearch(props: { onPress: () => void }) {
  return (
    <BaseButton
      testID="encyclopedia-search-clear"
      accessibilityLabel="清除搜索"
      onPress={props.onPress}
      style={{
        minHeight: 36,
        paddingHorizontal: SPACE_4,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
      hoverStyle={{ backgroundColor: p().buttonHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
        清除搜索
      </Text>
    </BaseButton>
  );
}
