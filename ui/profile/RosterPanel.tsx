//! Owned roster list, character detail, artifact slots and preset editor.

import { Text, View, effect, signal, untracked, windowSize, type Signal, type ViewRef } from "nsh";
import { List, Scroll } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  CompactField,
  ConfirmDialog,
  DisclosureSection,
  EmptyState,
  FilterChip,
  focusRing,
  FormRow,
  Hairline,
  Icon,
  IconButton,
  LoadingNote,
  NoticeBanner,
  PillBadge,
  QuietLink,
  SelectControl,
  SelectableButton,
  StatusDot,
  TextInput,
  ToggleSwitch,
} from "../design/components";
import {
  ICON_EXTERNAL,
  ICON_GRID,
  ICON_SEARCH,
} from "../design/icons";
import {
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, DETAIL_TITLE, EYEBROW, META } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import { pushNotification } from "../shell/notifications";
import {
  backToRoster,
  presetAutoConfig,
  presetAutoToggle,
  presetCloseEditor,
  presetCreate,
  presetDeleteCancel,
  presetDeleteConfirm,
  presetDeleteRequest,
  presetEdit,
  presetPickerClose,
  presetPickerFilter,
  presetPickerSelect,
  presetPickerSort,
  presetSave,
  presetSceneAdd,
  presetSceneAddCurrent,
  presetSceneRemove,
  presetSetName,
  presetSlotClear,
  presetSlotCurrent,
  presetSlotWarehouse,
  presetTeamClear,
  presetTeamToggle,
  presetWearCancel,
  presetWearConfirm,
  presetWearOpen,
  presetWearPreview,
  presetWearTarget,
  selectProfileCharacter,
} from "./bridge";
import {
  ELEMENT_OPTIONS,
  ElementGlyph,
  Labeled,
  ProfileAvatar,
  ProfileIcon,
  ProfileItemImage,
  ProfileNestedCard,
  ProfilePortrait,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import type {
  ArtifactSlotRow,
  ArtifactsSnapshot,
  AutomationPanel,
  CharacterDetail,
  IconRef,
  PresetCard,
  PresetEditor,
  PresetPicker,
  PresetWearPreview,
  PresetsSnapshot,
  ProfileSnapshot,
  ProfileStatus,
  RosterCard,
} from "./types";

interface PanelProps {
  snapshot: () => ProfileSnapshot;
  apply: (next: ProfileSnapshot) => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  active?: () => boolean;
  pendingIdentity?: () => string | null;
  selectCharacter?: (identity: string) => void;
  onNavigate: (page: PageKey) => void;
  onOpenGrowth: (growthKey: string) => void;
  onOpenPresets: (identity: string) => void;
}

export function RosterPanel(props: PanelProps) {
  const detail = () => props.snapshot().detail;
  const rosterCards = () => props.snapshot().roster.cards;
  const active = () => props.active?.() ?? true;
  const pending = () => props.pendingIdentity?.() ?? null;
  const loading = () => {
    const identity = pending();
    if (!identity) return null;
    const current = detail();
    return current?.identity === identity ? null : identity;
  };
  const open = (identity: string) => {
    if (props.selectCharacter) props.selectCharacter(identity);
    else props.run(selectProfileCharacter(identity));
  };
  return (
    <View
      testID="profile-roster-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <If when={active() && loading()}>
        <CharacterDetailLoading
          rosterCount={rosterCards().length}
          onBack={() => props.run(backToRoster())}
        />
      </If>
      <If when={active() && !loading()}>
        <If when={detail()} else={null}>
          {(character) => (
            <CharacterDetailView
              detail={character}
              snapshot={props.snapshot}
              run={props.run}
              onSelect={open}
              onNavigate={props.onNavigate}
              onOpenGrowth={props.onOpenGrowth}
              onOpenPresets={props.onOpenPresets}
            />
          )}
        </If>
      </If>
      <If when={!detail()}>
        <RosterList
          snapshot={props.snapshot}
          run={props.run}
          active={() => active() && !loading()}
          onSelect={props.selectCharacter}
          onNavigate={props.onNavigate}
        />
      </If>
    </View>
  );
}

const ROSTER_SORTS = [
  { value: "level", label: "等级优先" },
  { value: "rarity", label: "稀有度优先" },
  { value: "constellation", label: "命座优先" },
  { value: "talent", label: "天赋总和" },
  { value: "name", label: "名称排序" },
] as const;

const CONSTELLATION_LAYERS = [
  "第一层",
  "第二层",
  "第三层",
  "第四层",
  "第五层",
  "第六层",
] as const;

function talentTotal(card: RosterCard): number {
  return card.talents.reduce((sum, value) => sum + value, 0);
}

function RosterList(props: {
  snapshot: () => ProfileSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
  active: () => boolean;
  onSelect?: (identity: string) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const roster = () => props.snapshot().roster;
  const query = signal("");
  const weaponFilter = signal("all");
  const sort = signal("level");
  const element = signal("all");

  const weaponOptions = () => {
    const seen = new Map<string, string>();
    for (const card of roster().cards) {
      if (card.weaponTypeKey && !seen.has(card.weaponTypeKey)) {
        seen.set(card.weaponTypeKey, card.weaponTypeLabel);
      }
    }
    return [
      { value: "all", label: "全部武器" },
      ...[...seen.entries()].map(([value, label]) => ({ value, label })),
    ];
  };

  const filtered = () => {
    const keyword = query().trim().toLowerCase();
    const selectedElement = element();
    const selectedWeapon = weaponFilter();
    const rows = roster().cards.filter((card) => {
      if (selectedElement !== "all" && card.elementKey !== selectedElement) {
        return false;
      }
      if (selectedWeapon !== "all" && card.weaponTypeKey !== selectedWeapon) {
        return false;
      }
      if (keyword.length > 0) {
        const haystack = `${card.name} ${card.key}`.toLowerCase();
        if (!haystack.includes(keyword)) return false;
      }
      return true;
    });
    const sorted = [...rows];
    switch (sort()) {
      case "rarity":
        sorted.sort((a, b) => (b.rarity ?? 0) - (a.rarity ?? 0) || b.level - a.level);
        break;
      case "constellation":
        sorted.sort((a, b) => b.constellation - a.constellation || b.level - a.level);
        break;
      case "talent":
        sorted.sort(
          (a, b) => talentTotal(b) - talentTotal(a) || b.level - a.level,
        );
        break;
      case "name":
        sorted.sort((a, b) => a.name.localeCompare(b.name, "zh-Hans-CN"));
        break;
      default:
        sorted.sort((a, b) => b.level - a.level || (b.rarity ?? 0) - (a.rarity ?? 0));
        break;
    }
    return sorted;
  };

  const resetFilters = () => {
    query.set("");
    weaponFilter.set("all");
    sort.set("level");
    element.set("all");
  };

  const rosterColumns = () => {
    const width = windowSize().width;
    if (width >= 1400) return 4;
    const usable = width - 212 - 56 + SPACE_3;
    return Math.max(1, Math.min(4, Math.floor(usable / (280 + SPACE_3))));
  };

  const open = (identity: string) => {
    if (props.onSelect) props.onSelect(identity);
    else props.run(selectProfileCharacter(identity));
  };

  return (
    <If when={props.active()}>
    <If
      when={roster().state === "list"}
      else={
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <If when={roster().state === "noUid"}>
            <EmptyState
              testID="roster-no-uid-empty-state"
              title="尚未选择游戏 UID"
              action={
                <Button
                  testID="roster-no-uid-cta"
                  label="前往账号管理"
                  variant="primary"
                  onPress={() => props.onNavigate("account")}
                />
              }
            />
          </If>
          <If when={roster().state === "empty"}>
            <EmptyState
              testID="roster-empty-state"
              title="已拥有角色尚未同步"
              action={
                <View
                  testID="roster-empty-actions"
                  style={{
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <Button
                    testID="roster-empty-cta"
                    label="前往首页"
                    variant="primary"
                    onPress={() => props.onNavigate("home")}
                  />
                  <Button
                    testID="roster-empty-planner-cta"
                    label="先按图鉴规划养成"
                    variant="outline"
                    onPress={() => props.onNavigate("encyclopedia")}
                  />
                </View>
              }
            />
          </If>
          <If when={roster().state === "error" && !props.snapshot().loadError}>
            <AlertBanner tone="danger" message={roster().error ?? ""} />
          </If>
        </View>
      }
    >
      {() => (
        <View
          testID="roster-list"
          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
        >
          <View
            testID="roster-toolbar"
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_3,
            }}
          >
            <View
              testID="roster-search-field"
              style={{
                flex: 1,
                minWidth: 260,
                maxWidth: 560,
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <View
                testID="roster-search-label"
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                  flexShrink: 0,
                }}
              >
                <View testID="roster-search-icon" style={{ flexShrink: 0 }}>
                  <Icon markup={ICON_SEARCH} color={p().mutedInk} size={14} />
                </View>
                <Text
                  style={{
                    fontSize: META,
                    fontWeight: "500",
                    color: p().mutedInk,
                  }}
                >
                  搜索
                </Text>
              </View>
              <View style={{ flex: 1, minWidth: 120 }}>
                <TextInput
                  testID="roster-search"
                  dense
                  accessibilityLabel="搜索角色名"
                  placeholder="搜索角色名"
                  value={query()}
                  onChange={({ value }) => query.set(value)}
                  style={{ width: "100%" }}
                />
              </View>
            </View>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_3,
              }}
            >
              <View
                testID="roster-weapon-field"
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <View testID="roster-weapon-label" style={{ minWidth: 0 }}>
                  <Text
                    style={{
                      fontSize: META,
                      fontWeight: "500",
                      color: p().mutedInk,
                    }}
                  >
                    武器
                  </Text>
                </View>
                <SelectControl
                  label="武器类型筛选"
                  testID="roster-filter-weapon"
                  dense
                  value={weaponFilter()}
                  options={weaponOptions()}
                  onChange={(value) => weaponFilter.set(value)}
                  style={{ width: 132 }}
                />
              </View>
              <View
                testID="roster-sort-field"
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <View testID="roster-sort-label" style={{ minWidth: 0 }}>
                  <Text
                    style={{
                      fontSize: META,
                      fontWeight: "500",
                      color: p().mutedInk,
                    }}
                  >
                    排序
                  </Text>
                </View>
                <SelectControl
                  label="角色排序"
                  testID="roster-sort"
                  dense
                  value={sort()}
                  options={ROSTER_SORTS}
                  onChange={(value) => sort.set(value)}
                  style={{ width: 148 }}
                />
              </View>
            </View>
          </View>
          <View
            testID="roster-element-filter"
            role="group"
            accessibilityLabel="元素筛选"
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
              testID="roster-element-all"
              label="全部"
              accessibilityLabel="全部元素"
              selected={element() === "all"}
              onPress={() => element.set("all")}
            />
            <Each of={ELEMENT_OPTIONS} key={(item) => item.key}>
              {(item) => (
                <IconButton
                  testID={`roster-element-${item().key.toLowerCase()}`}
                  icon={item().icon}
                  label={`${item().label}元素`}
                  tooltip={`${item().label}元素`}
                  variant="outline"
                  selected={element() === item().key}
                  onPress={() => element.set(item().key)}
                />
              )}
            </Each>
            <View style={{ flex: 1, minWidth: 0 }} />
            <Text
              testID="roster-count"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`共 ${filtered().length} / ${roster().cards.length} 名角色 · 点击卡片进入角色详情`}
            </Text>
          </View>
          <If
            when={filtered().length > 0}
            else={
              <View
                testID="roster-filter-empty"
                style={{
                  width: "100%",
                  minWidth: 0,
                  alignItems: "flex-start",
                  gap: SPACE_2,
                  paddingVertical: SPACE_4,
                }}
              >
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  没有符合当前筛选条件的角色
                </Text>
                <Button
                  testID="roster-filter-clear"
                  label="重置筛选"
                  variant="secondary"
                  onPress={resetFilters}
                />
              </View>
            }
          >
            <List
              testID="roster-grid"
              each={filtered()}
              keyExtractor={(card) => card.identity}
              viewport="parent"
              numColumns={rosterColumns()}
              estimatedItemSize={176}
              contentStyle={{ rowGap: SPACE_3, columnGap: SPACE_3 }}
              style={{ width: "100%", minWidth: 0 }}
            >
              {(card) => (
                <RosterCardButton
                  card={card}
                  onOpen={() => open(card().identity)}
                />
              )}
            </List>
          </If>
        </View>
      )}
    </If>
    </If>
  );
}

function fallbackWeaponIcon(card: RosterCard): IconRef {
  return card.weapon?.icon ?? { kind: "weapon", key: "", rarity: 4 };
}

function fallbackArtifactIcon(card: RosterCard, slot: string): IconRef {
  return (
    card.artifactSet?.icon ?? {
      kind: "artifact",
      setKey: "",
      slot,
      rarity: 5,
    }
  );
}

function RosterCardButton(props: {
  card: () => RosterCard;
  onOpen: () => void;
}) {
  const card = () => props.card();
  const weaponIcon = () => fallbackWeaponIcon(card());
  const artifactIcon = () => fallbackArtifactIcon(card(), "flower");
  const weaponLabel = () => {
    const weapon = card().weapon;
    return weapon ? iconLabel(weapon.name, weapon.icon) : "武器";
  };
  const weaponLine = () => {
    const weapon = card().weapon;
    return weapon
      ? `${weapon.name} 精炼${weapon.refinement}阶 ${weapon.level}级`
      : `未装备 · ${card().weaponTypeLabel}`;
  };
  const artifactLine = () =>
    `圣遗物套装：${card().artifactSet?.name ?? "未穿戴"}`;
  const artifactLabel = () => {
    const set = card().artifactSet;
    return set ? set.name : "圣遗物";
  };
  const talentLine = () =>
    card().talents.length > 0
      ? `天赋：${card().talents.join("、")}`
      : card().talentLine;
  return (
    <Card
      testID={card().testIdOpen}
      accessibilityLabel={`查看详情：${card().name}`}
      onPress={props.onOpen}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 0,
        padding: SPACE_3,
        gap: SPACE_3,
        flexDirection: "row",
        alignItems: "stretch",
        overflow: "hidden",
      }}
    >
      <View style={{ width: 84, height: 96, flexShrink: 0, position: "relative" }}>
        <ProfileIcon
          icon={() => card().gachaIcon}
          testId={card().testIdIcon}
          width={84}
          height={96}
          accessibilityLabel={iconLabel(card().name, card().gachaIcon)}
        />
        <View
          testID={`roster-level-${card().key}-${card().elementKey}`}
          style={{
            position: "absolute",
            right: 4,
            bottom: 4,
            paddingHorizontal: SPACE_1,
            paddingVertical: 1,
            borderRadius: RADIUS_CONTROL,
            backgroundColor: p().primaryBg,
          }}
        >
          <Text
            style={{
              fontSize: EYEBROW,
              fontWeight: "600",
              color: p().primaryInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`Lv.${card().level}`}
          </Text>
        </View>
      </View>
      <View
        style={{
          flex: 1,
          minWidth: 0,
          gap: SPACE_1,
          justifyContent: "space-between",
        }}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_1,
          }}
        >
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {card().name}
          </Text>
          <View
            testID={`roster-element-icon-${card().key}-${card().elementKey}`}
            accessibilityLabel={`${card().elementLabel}元素`}
            style={{
              width: 17,
              height: 17,
              flexShrink: 0,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <ElementGlyph
              elementKey={card().elementKey}
              size={17}
              color={p().ink}
            />
          </View>
        </View>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View
            testID={`roster-constellation-${card().key}-${card().elementKey}`}
            style={{
              height: 18,
              paddingHorizontal: SPACE_1,
              borderRadius: RADIUS_INNER,
              borderWidth: 1,
              borderColor: p().subtleCellBorder,
              backgroundColor: p().subtleBadgeBg,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: EYEBROW,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
              }}
            >
              {card().constellationLabel}
            </Text>
          </View>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
            }}
          >
            {card().weaponTypeLabel}
          </Text>
        </View>
        <View
          testID={`roster-weapon-${card().key}-${card().elementKey}`}
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <ProfileIcon
            icon={weaponIcon}
            testId={`roster-weapon-icon-${card().key}-${card().elementKey}`}
            size={18}
            accessibilityLabel={weaponLabel()}
          />
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: META,
              color: p().bodyInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {weaponLine()}
          </Text>
        </View>
        <View
          testID={`roster-artifact-${card().key}-${card().elementKey}`}
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <ProfileIcon
            icon={artifactIcon}
            testId={`roster-artifact-icon-${card().key}-${card().elementKey}`}
            size={18}
            artifact
            accessibilityLabel={artifactLabel()}
          />
          <Text
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: META,
              color: p().mutedInk,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {artifactLine()}
          </Text>
        </View>
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {talentLine()}
        </Text>
      </View>
    </Card>
  );
}

function DetailAvatarButton(props: {
  card: () => RosterCard;
  selected: boolean;
  onPress: () => void;
}) {
  const card = () => props.card();
  const selected = () => props.selected;
  return (
    <BaseButton
      testID={`detail-avatar-${card().identity}`}
      role="button"
      selected={selected()}
      accessibilityLabel={`查看${card().name}详情`}
      accessibilityState={{ selected: selected() }}
      onPress={props.onPress}
      style={{
        padding: 0,
        flexShrink: 0,
        flexDirection: "column",
        alignItems: "center",
        gap: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        borderWidth: 0,
        transitionProperty: "background-color",
        transitionDuration: 120,
      }}
      hoverStyle={{ backgroundColor: p().navActiveBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <ProfileAvatar
        icon={() =>
          selected()
            ? (card().icon ?? card().gachaIcon)
            : (card().gachaIcon ?? card().icon)
        }
        size={44}
        selected={selected()}
        testID={`detail-avatar-image-${card().identity}`}
        accessibilityLabel={card().name}
      />
      <View style={{ height: 6, alignItems: "center", justifyContent: "center" }}>
        <If when={selected()}>
          <StatusDot tone="accent" size={6} testID={`detail-avatar-dot-${card().identity}`} />
        </If>
      </View>
    </BaseButton>
  );
}

function CharacterDetailLoading(props: { rosterCount: number; onBack: () => void }) {
  return (
    <View
      testID="profile-character-detail-loading"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <View
        testID="profile-character-detail-loading-topbar"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "flex-start",
          gap: SPACE_3,
        }}
      >
        <Button
          testID="profile-character-detail-back"
          label={`全部角色 · ${props.rosterCount}`}
          icon={ICON_GRID}
          variant="secondary"
          onPress={props.onBack}
        />
      </View>
      <ProfileSectionCard testID="profile-character-detail-loading-card">
        <LoadingNote delayMs={0} />
      </ProfileSectionCard>
    </View>
  );
}

function CharacterDetailView(props: {
  detail: () => CharacterDetail;
  snapshot: () => ProfileSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
  onSelect: (identity: string) => void;
  onNavigate: (page: PageKey) => void;
  onOpenGrowth: (growthKey: string) => void;
  onOpenPresets: (identity: string) => void;
}) {
  const detail = () => props.detail();
  const rosterCards = () => props.snapshot().roster.cards;
  const weaponIcon = (): IconRef =>
    detail().weapon.icon ?? { kind: "weapon", key: "", rarity: 4 };
  const weaponSecondary = () => {
    const weapon = detail().weapon;
    if (!weapon.secondaryLabel) return null;
    const value = weapon.secondaryValue ?? "";
    return value.startsWith("+") || value.startsWith("-")
      ? `${weapon.secondaryLabel} ${value}`
      : `${weapon.secondaryLabel} +${value}`;
  };
  const artifactSetSummary = () => {
    const counts = new Map<string, { name: string; count: number }>();
    for (const slot of detail().artifacts.slots) {
      if (!slot.hasArtifact || !slot.setKey) continue;
      const existing = counts.get(slot.setKey);
      if (existing) {
        existing.count += 1;
      } else {
        counts.set(slot.setKey, { name: slot.setName ?? "未知套装", count: 1 });
      }
    }
    let best: { name: string; count: number } | null = null;
    for (const entry of counts.values()) {
      if (!best || entry.count > best.count) best = entry;
    }
    return best ? `${best.name} ${best.count} 件` : "未穿戴套装";
  };
  const setEffectRows = () =>
    detail().artifacts.setEffects.flatMap((effect) =>
      effect.effects.map((row) => ({
        testId: `profile-character-detail-set-effect-${effect.setKey}-${row.pieces}`,
        label: `${effect.setName} · ${row.pieces}件套`,
        text: row.text,
      })),
    );
  return (
    <View
      testID="profile-character-detail"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <Card
        testID="profile-character-detail-topbar"
        style={{
          width: "100%",
          minWidth: 0,
          paddingVertical: SPACE_3,
          paddingHorizontal: SPACE_4,
          gap: SPACE_3,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <Scroll
          testID="profile-character-detail-avatar-scroll"
          horizontal
          style={{ flex: 1, minWidth: 200, maxWidth: "100%" }}
        >
          <View
            testID="profile-character-detail-avatar-strip"
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_2,
              paddingBottom: SPACE_1,
            }}
          >
            <Each of={rosterCards()} key={(card) => card.identity}>
              {(card) => (
                <DetailAvatarButton
                  card={card}
                  selected={card().identity === detail().identity}
                  onPress={() => props.onSelect(card().identity)}
                />
              )}
            </Each>
          </View>
        </Scroll>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
            flexShrink: 0,
          }}
        >
          <Button
            testID="profile-character-detail-back"
            label={`全部角色 · ${rosterCards().length}`}
            icon={ICON_GRID}
            variant="secondary"
            onPress={() => props.run(backToRoster())}
          />
          <Button
            testID="profile-character-detail-add-plan"
            label="加入养成计划"
            variant="outline"
            onPress={() => props.onOpenGrowth(detail().growthKey)}
          />
        </View>
      </Card>
      <View
        testID="profile-character-detail-layout"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "stretch",
          gap: SPACE_4,
        }}
      >
        <Card
          testID="profile-character-detail-summary"
          style={{
            width: 276,
            minWidth: 0,
            flexShrink: 0,
            alignSelf: "stretch",
            padding: 0,
            gap: 0,
            flexDirection: "column",
            justifyContent: "space-between",
            alignItems: "stretch",
            overflow: "hidden",
          }}
        >
          <ProfilePortrait
            icon={() => detail().gachaIcon}
            testId="profile-character-detail-gacha"
            minHeight={500}
            accessibilityLabel={iconLabel(detail().name, detail().gachaIcon)}
          />
          <View
            testID="profile-character-detail-foot"
            style={{
              width: "100%",
              minWidth: 0,
              paddingVertical: SPACE_3,
              paddingHorizontal: SPACE_4,
              gap: SPACE_2,
              backgroundColor: p().card,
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
              <View
                testID="profile-character-detail-element"
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                  minWidth: 0,
                }}
              >
                <ElementGlyph
                  elementKey={detail().elementKey}
                  size={18}
                  color={p().ink}
                />
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`${detail().weaponTypeLabel} · ${detail().rarity} 星`}
                </Text>
              </View>
              <View style={{ flex: 1, minWidth: 0 }} />
              <View
                testID="profile-character-detail-constellation"
                accessibilityLabel={`${detail().constellationLevel}命`}
                style={{
                  height: 18,
                  paddingHorizontal: SPACE_1,
                  borderRadius: RADIUS_INNER,
                  borderWidth: 1,
                  borderColor: p().subtleCellBorder,
                  backgroundColor: p().subtleBadgeBg,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text
                  style={{
                    fontSize: EYEBROW,
                    fontWeight: "600",
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                    numberOfLines: 1,
                  }}
                >
                  {`${detail().constellationLevel}命`}
                </Text>
              </View>
            </View>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "baseline",
                justifyContent: "space-between",
                gap: SPACE_2,
              }}
            >
              <View testID="profile-character-detail-name" style={{ minWidth: 0 }}>
                <Text
                  role="header"
                  accessibilityLevel={2}
                  style={{
                    fontSize: DETAIL_TITLE,
                    fontWeight: "600",
                    color: p().ink,
                    numberOfLines: 1,
                  }}
                >
                  {detail().name}
                </Text>
              </View>
              <View testID="profile-character-detail-level" style={{ minWidth: 0 }}>
                <Text
                  style={{
                    fontSize: 16,
                    fontWeight: "600",
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`Lv.${detail().level}`}
                </Text>
              </View>
            </View>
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
              <View
                testID="profile-character-detail-talents"
                style={{ flex: 1, minWidth: 0 }}
              >
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                    numberOfLines: 1,
                    textOverflow: "ellipsis",
                  }}
                >
                  {`突破 ${detail().ascension} · ${detail().talentsLine}`}
                </Text>
              </View>
              <If when={detail().libraryLink}>
                {(link) => (
                  <QuietLink
                    testID={link().testId}
                    label={link().label}
                    icon={ICON_EXTERNAL}
                    hideChevron
                    onPress={() =>
                      openEncyclopediaDetail(
                        { category: link().category, slug: link().slug },
                        { trailName: link().name },
                      )
                    }
                  />
                )}
              </If>
            </View>
          </View>
        </Card>

        <View
          testID="profile-character-detail-rows"
          style={{
            flex: 1,
            minWidth: 0,
            gap: SPACE_3,
          }}
        >
          <View
            testID="profile-character-detail-row-top"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "minmax(0, 0.92fr) minmax(0, 1.38fr)",
              alignItems: "stretch",
              gap: SPACE_3,
            }}
          >
            <ProfileSectionCard
              testID={detail().weapon.testId}
              title="武器"
              gap={SPACE_2}
              style={{ paddingVertical: SPACE_3, paddingHorizontal: SPACE_4 }}
              actions={
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                  }}
                >
                  {detail().weapon.weaponTypeLabel}
                </Text>
              }
            >
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "nowrap",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: SPACE_3,
                }}
              >
                <View style={{ flex: 1, minWidth: 0, gap: SPACE_2 }}>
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
                      style={{
                        flexShrink: 1,
                        minWidth: 0,
                        fontSize: 16,
                        fontWeight: "600",
                        color: p().ink,
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {detail().weapon.name}
                    </Text>
                    <If when={detail().weapon.equipped}>
                      <View
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_1,
                          minWidth: 0,
                        }}
                      >
                        <Text style={{ fontSize: META, color: p().mutedInk }}>
                          基础攻击力：
                        </Text>
                        <Text
                          testID="profile-character-detail-weapon-attack"
                          style={{
                            fontSize: BODY,
                            fontWeight: "600",
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {detail().weapon.baseAttack ?? "—"}
                        </Text>
                      </View>
                    </If>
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
                    <If
                      when={detail().weapon.equipped}
                      else={
                        <Text
                          testID="profile-character-detail-weapon-meta"
                          style={{
                            fontSize: BODY,
                            color: p().bodyInk,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {detail().weapon.weaponTypeLabel}
                        </Text>
                      }
                    >
                      {() => (
                        <>
                          <Text
                            testID="profile-character-detail-weapon-meta"
                            style={{
                              fontSize: BODY,
                              color: p().bodyInk,
                              fontVariant: ["tabular-nums"],
                            }}
                          >
                            {`Lv.${detail().weapon.level} · 精炼 ${detail().weapon.refinement} 阶`}
                          </Text>
                          <If when={weaponSecondary()}>
                            {(label) => (
                              <PillBadge
                                testID="profile-character-detail-weapon-secondary"
                                label={label()}
                                tone="accent"
                              />
                            )}
                          </If>
                        </>
                      )}
                    </If>
                  </View>
                </View>
                <View
                  style={{
                    width: 68,
                    height: 68,
                    flexShrink: 0,
                    position: "relative",
                  }}
                >
                  <ProfileIcon
                    icon={weaponIcon}
                    testId={detail().weapon.iconTestId}
                    width={68}
                    height={68}
                    accessibilityLabel={iconLabel(
                      detail().weapon.name,
                      detail().weapon.icon,
                    )}
                  />
                  <If when={detail().weapon.equipped}>
                    <View
                      testID="profile-character-detail-weapon-refinement-badge"
                      style={{
                        position: "absolute",
                        right: 4,
                        bottom: 4,
                        paddingHorizontal: SPACE_1,
                        borderRadius: RADIUS_INNER,
                        backgroundColor: p().primaryBg,
                      }}
                    >
                      <Text
                        style={{
                          fontSize: EYEBROW,
                          fontWeight: "600",
                          color: p().primaryInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {`精${detail().weapon.refinement}`}
                      </Text>
                    </View>
                  </If>
                </View>
              </View>
            </ProfileSectionCard>

            <ProfileSectionCard
              testID="profile-character-detail-talents-card"
              title="天赋"
              gap={SPACE_2}
              style={{ paddingVertical: SPACE_3, paddingHorizontal: SPACE_4 }}
              actions={
                <View
                  style={{
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <If when={detail().talents.passives.length > 0}>
                    <View
                      testID="profile-character-detail-passives"
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_1,
                      }}
                    >
                      <Each
                        of={detail().talents.passives}
                        key={(passive) => String(passive.index)}
                      >
                        {(passive) => (
                          <ProfileIcon
                            icon={() => passive().icon}
                            testId={`${passive().testId}-icon`}
                            size={28}
                            circle
                            accessibilityLabel={passive().name}
                          />
                        )}
                      </Each>
                    </View>
                  </If>
                  <Button
                    testID="profile-character-detail-plan-talents"
                    label={detail().talents.planLabel}
                    variant="secondary"
                    onPress={() => props.onOpenGrowth(detail().growthKey)}
                  />
                </View>
              }
            >
              <View
                testID="profile-character-detail-combat-talents"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
                  gap: SPACE_2,
                }}
              >
                <Each of={detail().talents.combat} key={(talent) => talent.slot}>
                  {(talent) => (
                    <View
                      testID={talent().testId}
                      accessibilityLabel={`${talent().name} ${talent().label} Lv.${talent().level}`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        paddingVertical: SPACE_2,
                        paddingHorizontal: SPACE_2,
                        gap: SPACE_1,
                        alignItems: "center",
                        borderRadius: RADIUS_CONTROL,
                        borderWidth: 1,
                        borderColor: p().subtleCellBorder,
                        backgroundColor: p().subtleCellBg,
                      }}
                    >
                      <ProfileIcon
                        icon={() => talent().icon}
                        testId={`${talent().testId}-icon`}
                        size={34}
                        circle
                        accessibilityLabel={`${talent().name} ${talent().label}`}
                      />
                      <Text
                        style={{
                          width: "100%",
                          minWidth: 0,
                          fontSize: BODY,
                          fontWeight: "600",
                          color: p().ink,
                          textAlign: "center",
                          numberOfLines: 1,
                          textOverflow: "ellipsis",
                        }}
                      >
                        {talent().name}
                      </Text>
                      <Text
                        style={{
                          fontSize: META,
                          color: p().mutedInk,
                          fontVariant: ["tabular-nums"],
                          textAlign: "center",
                          numberOfLines: 1,
                          textOverflow: "ellipsis",
                        }}
                      >
                        {`${talent().label} Lv.${talent().level}`}
                      </Text>
                    </View>
                  )}
                </Each>
              </View>
            </ProfileSectionCard>
          </View>

          <ProfileSectionCard
            testID="profile-character-detail-artifacts"
            title="圣遗物"
            titleTestID="profile-character-detail-artifacts-title"
            titleMeta={
              <View
                style={{
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                  minWidth: 0,
                }}
              >
                <PillBadge
                  testID="profile-character-detail-artifact-count"
                  label={`${detail().artifacts.count} / 5`}
                  tone="neutral"
                />
                <If when={!detail().artifacts.error && detail().artifacts.hasSnapshot}>
                  <Text
                    testID="profile-character-detail-artifact-summary"
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      numberOfLines: 1,
                      textOverflow: "ellipsis",
                    }}
                  >
                    {`${artifactSetSummary()} · 最近抓包快照`}
                  </Text>
                </If>
              </View>
            }
            gap={SPACE_3}
            actions={
              <Button
                testID="profile-character-detail-manage-presets"
                label={`管理预设与穿戴（${detail().presets.cards.length}）`}
                variant="primary"
                onPress={() => props.onOpenPresets(detail().identity)}
              />
            }
          >
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <If when={!detail().artifacts.error && detail().artifacts.hasSnapshot}>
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
                    testID="profile-character-detail-artifact-time"
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {detail().artifacts.capturedText ?? ""}
                  </Text>
                  <If when={detail().artifacts.staleLabel || null}>
                    {(label) => <PillBadge label={label()} tone="warning" />}
                  </If>
                </View>
              </If>
              <If when={detail().artifacts.error}>
                {(error) => <AlertBanner tone="danger" message={error() ?? ""} />}
              </If>
              <If when={!detail().artifacts.error && !detail().artifacts.hasSnapshot}>
                <Labeled testID="profile-character-detail-artifact-empty">
                  {detail().artifacts.emptyText}
                </Labeled>
              </If>
            </View>
            <If when={!detail().artifacts.error && detail().artifacts.hasSnapshot}>
              <>
                <View
                  testID="profile-character-detail-artifact-list"
                  style={{ width: "100%", minWidth: 0 }}
                >
                  <View
                    testID="profile-character-detail-artifact-columns"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(5, minmax(0, 1fr))",
                      alignItems: "stretch",
                      gap: SPACE_2,
                    }}
                  >
                    <Each of={detail().artifacts.slots} key={(slot) => slot.slotKey}>
                      {(slot) => <ArtifactSlotColumn slot={slot} />}
                    </Each>
                  </View>
                </View>
                <View
                  testID="profile-character-detail-artifact-set-effects"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: "grid",
                    gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                    columnGap: SPACE_3,
                    rowGap: SPACE_2,
                    paddingTop: SPACE_2,
                    borderTopWidth: 1,
                    borderTopColor: p().border,
                  }}
                >
                  <Each of={setEffectRows()} key={(row) => row.testId}>
                    {(row) => (
                      <View
                        testID={row().testId}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          alignItems: "baseline",
                          gap: SPACE_2,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: META,
                            fontWeight: "600",
                            color: p().navActiveInk,
                            flexShrink: 0,
                            numberOfLines: 1,
                          }}
                        >
                          {row().label}
                        </Text>
                        <Text
                          style={{
                            flex: 1,
                            minWidth: 0,
                            fontSize: META,
                            color: p().mutedInk,
                            numberOfLines: 1,
                            textOverflow: "ellipsis",
                          }}
                        >
                          {row().text}
                        </Text>
                      </View>
                    )}
                  </Each>
                  <If when={setEffectRows().length === 0}>
                    <Text
                      testID="profile-character-detail-set-effects-empty"
                      style={{ fontSize: META, color: p().mutedInk }}
                    >
                      未激活套装效果
                    </Text>
                  </If>
                </View>
                <If when={detail().artifacts.refreshed}>
                  {(refreshed) => (
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                      <Hairline />
                      <Text
                        style={{ fontSize: META, fontWeight: "500", color: p().ink }}
                      >
                        {refreshed().title}
                      </Text>
                      <Each of={refreshed().slots} key={(slot) => slot.slotKey}>
                        {(slot) => (
                          <Labeled testID={slot().testId}>{slot().content}</Labeled>
                        )}
                      </Each>
                    </View>
                  )}
                </If>
              </>
            </If>
          </ProfileSectionCard>

          <View
            testID="profile-character-detail-row-bottom"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "minmax(0, 0.95fr) minmax(0, 1.35fr)",
              alignItems: "stretch",
              gap: SPACE_3,
            }}
          >
            <ProfileSectionCard
              testID="profile-character-detail-stats-card"
              title="角色面板"
              gap={SPACE_2}
              style={{ paddingVertical: SPACE_3, paddingHorizontal: SPACE_4 }}
              actions={
                <PillBadge
                  testID="profile-character-detail-stats-summary"
                  label={detail().stats.summary}
                  tone="neutral"
                />
              }
            >
              <View
                testID="profile-character-detail-stats-grid"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                  columnGap: SPACE_3,
                  rowGap: SPACE_1,
                }}
              >
                <Each of={detail().stats.rows} key={(row) => row.testId}>
                  {(row, index) => (
                    <View
                      testID={`${row().testId}-row`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: SPACE_2,
                        paddingVertical: SPACE_1,
                        borderBottomWidth:
                          index() < detail().stats.rows.length - 2 ? 1 : 0,
                        borderBottomColor: p().border,
                      }}
                    >
                      <Text
                        style={{
                          minWidth: 0,
                          flexShrink: 1,
                          fontSize: BODY,
                          color: p().mutedInk,
                          numberOfLines: 1,
                        }}
                      >
                        {row().label}
                      </Text>
                      <Text
                        testID={row().testId}
                        style={{
                          flexShrink: 0,
                          fontSize: BODY,
                          fontWeight: "600",
                          color: p().ink,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {row().value}
                      </Text>
                    </View>
                  )}
                </Each>
              </View>
            </ProfileSectionCard>

            <ProfileSectionCard
              testID="profile-character-detail-constellations-card"
              title="命之座"
              gap={SPACE_2}
              style={{ paddingVertical: SPACE_3, paddingHorizontal: SPACE_4 }}
              actions={
                <View
                  testID="profile-character-detail-constellation-count"
                  style={{ minWidth: 0 }}
                >
                  <Text
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {`${detail().constellationLevel} / 6`}
                  </Text>
                </View>
              }
            >
              <View
                testID="profile-character-detail-constellation-grid"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
                  alignItems: "stretch",
                  gap: SPACE_2,
                }}
              >
                <Each of={detail().constellations} key={(row) => String(row.level)}>
                  {(row) => (
                    <View
                      testID={row().testId}
                      accessibilityLabel={`${row().name}${row().unlocked ? "已解锁" : "未解锁"}`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_2,
                        paddingVertical: SPACE_2,
                        paddingHorizontal: SPACE_2,
                        borderRadius: RADIUS_CONTROL,
                        borderWidth: 1,
                        borderColor: row().unlocked ? p().accent : p().subtleCellBorder,
                        backgroundColor: row().unlocked
                          ? p().navActiveBg
                          : p().subtleCellBg,
                        opacity: row().unlocked ? 1 : 0.65,
                      }}
                    >
                      <ProfileIcon
                        icon={() => row().icon}
                        testId={`profile-character-detail-constellation-icon-${row().level}`}
                        size={28}
                        circle
                        accessibilityLabel={row().name}
                      />
                      <View style={{ flex: 1, minWidth: 0, gap: 1 }}>
                        <View
                          testID={`profile-character-detail-constellation-level-${row().level}`}
                          style={{ minWidth: 0 }}
                        >
                          <Text
                            style={{
                              fontSize: EYEBROW,
                              color: row().unlocked ? p().navActiveInk : p().mutedInk,
                            }}
                          >
                            {CONSTELLATION_LAYERS[row().level - 1] ?? `第${row().level}层`}
                          </Text>
                        </View>
                        <Text
                          style={{
                            width: "100%",
                            minWidth: 0,
                            fontSize: META,
                            fontWeight: "500",
                            color: p().ink,
                            numberOfLines: 1,
                            textOverflow: "ellipsis",
                          }}
                        >
                          {row().name}
                        </Text>
                      </View>
                    </View>
                  )}
                </Each>
              </View>
            </ProfileSectionCard>
          </View>
        </View>
      </View>
    </View>
  );
}

function ArtifactSlotColumn(props: { slot: () => ArtifactSlotRow }) {
  const slot = () => props.slot();
  const icon = (): IconRef =>
    slot().icon ?? {
      kind: "artifact",
      setKey: "",
      slot: slot().slotKey,
      rarity: 5,
    };
  return (
    <View
      testID={slot().testId}
      accessibilityLabel={slot().content}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_2,
        alignItems: "stretch",
        padding: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().subtleCellBorder,
        backgroundColor: p().subtleCellBg,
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
        <View style={{ width: 48, height: 48, position: "relative", flexShrink: 0 }}>
          <ProfileIcon
            icon={icon}
            testId={slot().iconTestId ?? `${slot().testId}-icon`}
            size={48}
            artifact
            accessibilityLabel={slot().setName ?? slot().slotLabel}
          />
          <If when={slot().hasArtifact}>
            <View
              testID={`${slot().testId}-level`}
              style={{
                position: "absolute",
                right: 2,
                bottom: 2,
                paddingHorizontal: SPACE_1,
                borderRadius: RADIUS_INNER,
                backgroundColor: p().primaryBg,
              }}
            >
              <Text
                style={{
                  fontSize: EYEBROW,
                  fontWeight: "600",
                  color: p().primaryInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`+${slot().level ?? 0}`}
              </Text>
            </View>
          </If>
        </View>
        <View style={{ flex: 1, minWidth: 0, gap: 1 }}>
          <Text
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              fontWeight: "600",
              color: p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {slot().hasArtifact ? slot().setName : "空位"}
          </Text>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {slot().slotLabel}
          </Text>
        </View>
      </View>
      <View
        testID={`${slot().testId}-main-stat`}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "baseline",
          justifyContent: "space-between",
          gap: SPACE_1,
          padding: SPACE_2,
          borderRadius: RADIUS_INNER,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
        }}
      >
        <Text
          style={{
            minWidth: 0,
            flexShrink: 1,
            fontSize: META,
            color: p().mutedInk,
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {slot().mainStatLabel ?? "主词条"}
        </Text>
        <Text
          style={{
            flexShrink: 0,
            fontSize: 16,
            fontWeight: "600",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {slot().mainStatValue || "—"}
        </Text>
      </View>
      <View
        testID={`${slot().testId}-substats`}
        style={{
          width: "100%",
          minWidth: 0,
          gap: SPACE_1,
          alignItems: "stretch",
        }}
      >
        <Each of={slot().substats ?? []} key={(stat) => stat.key}>
          {(stat) => (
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
              <View
                style={{
                  flex: 1,
                  minWidth: 0,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                }}
              >
                <Text
                  style={{
                    flexShrink: 1,
                    minWidth: 0,
                    fontSize: META,
                    color: p().bodyInk,
                    numberOfLines: 1,
                    textOverflow: "ellipsis",
                  }}
                >
                  {stat().label}
                </Text>
                <If when={(stat().rolls ?? 0) > 0}>
                  <View
                    testID={`${slot().testId}-substat-${stat().key}-rolls`}
                    style={{
                      height: 15,
                      paddingHorizontal: SPACE_1,
                      borderRadius: RADIUS_INNER,
                      borderWidth: 1,
                      borderColor: p().border,
                      backgroundColor: p().card,
                      alignItems: "center",
                      justifyContent: "center",
                      flexShrink: 0,
                    }}
                  >
                    <Text
                      style={{
                        fontSize: EYEBROW,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                      }}
                    >
                      {`×${stat().rolls}`}
                    </Text>
                  </View>
                </If>
              </View>
              <Text
                testID={`${slot().testId}-substat-${stat().key}-value`}
                style={{
                  flexShrink: 0,
                  fontSize: META,
                  fontWeight: "500",
                  color: p().ink,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {stat().value}
              </Text>
            </View>
          )}
        </Each>
        <If when={(slot().substats?.length ?? 0) === 0}>
          <Text
            testID={`${slot().testId}-substats-empty`}
            style={{ fontSize: META, color: p().mutedInk }}
          >
            —
          </Text>
        </If>
      </View>
    </View>
  );
}

export function PresetsSection(props: {
  presets: () => PresetsSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}) {
  const presets = () => props.presets();
  const confirm = () => presets().confirmDelete;
  return (
    <View
      testID="profile-character-detail-presets"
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
        <CardHeading>圣遗物预设</CardHeading>
        <If
          when={!presets().writable}
          else={
            <If when={!presets().editor}>
              <Button
                testID="profile-character-detail-preset-create"
                label={presets().createLabel}
                variant="secondary"
                onPress={() => props.run(presetCreate())}
              />
            </If>
          }
        >
          <View testID="profile-character-detail-preset-create-disabled">
            <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
              {presets().disabledLabel}
            </Text>
          </View>
          <View testID="profile-character-detail-preset-create-readonly">
            <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
              {presets().readonlyText ?? ""}
            </Text>
          </View>
        </If>
      </View>
      <NoticeBanner
        testID="profile-preset-warehouse-error"
        notice={presets().warehouseError}
      />
      <If when={presets().listError}>
        {(error) => <NoticeBanner testID="profile-preset-list-error" notice={{ tone: "danger", message: error() }} />}
      </If>
      <If when={presets().empty && !presets().editor}>
        <EmptyState
          testID="profile-character-detail-preset-empty"
          title={presets().emptyTitle}
          action={
            presets().writable ? (
              <Button
                testID="profile-preset-empty-create"
                label="新建圣遗物预设"
                variant="primary"
                onPress={() => props.run(presetCreate())}
              />
            ) : undefined
          }
        />
      </If>
      <Each of={presets().cards} key={(card) => String(card.id)}>
        {(card) => (
          <PresetCardView
            card={card}
            writable={() => presets().writable}
            run={props.run}
            onNavigate={props.onNavigate}
          />
        )}
      </Each>
      <If when={presets().editor}>
        {(editor) => (
          <PresetEditorView editor={editor} run={props.run} />
        )}
      </If>
      <NoticeBanner testID="profile-preset-error" notice={presets().error} />
      <NoticeBanner testID="profile-preset-notice" notice={presets().notice} />
      <ConfirmDialog
        testID={confirm()?.dialogTestId ?? "profile-preset-delete-dialog"}
        bodyTestID="profile-preset-delete-body"
        cancelTestID={confirm()?.cancelTestId ?? "profile-preset-delete-cancel"}
        confirmTestID={
          confirm()?.confirmTestId ?? "profile-preset-delete-confirm"
        }
        open={confirm() !== null}
        title={confirm()?.title ?? ""}
        description={confirm()?.description ?? ""}
        cancelLabel={confirm()?.cancelLabel ?? "取消"}
        confirmLabel={confirm()?.confirmLabel ?? "确认删除"}
        destructive
        onCancel={() => props.run(presetDeleteCancel())}
        onConfirm={() => props.run(presetDeleteConfirm())}
      />
    </View>
  );
}

function PresetCardView(props: {
  card: () => PresetCard;
  writable: () => boolean;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}) {
  const card = () => props.card();
  const automation = () => card().automation;
  const sceneInput = signal("");
  const wearPreview = signal<PresetWearPreview | null>(null);
  const wearError = signal<string | null>(null);
  const checkingWear = signal(false);
  const wearTrigger = signal<ViewRef | null>(null);
  const requestWear = () => {
    const picker = card().wearPicker;
    if (!picker) return;
    const target = picker.targets.find((item) => item.selected);
    if (!target) return;
    checkingWear.set(true);
    wearError.set(null);
    presetWearPreview(card().id, target.identity)
      .then((preview) => {
        checkingWear.set(false);
        if (preview.ok) {
          wearPreview.set(preview);
        } else {
          wearError.set(preview.error ?? "无法预检穿戴");
        }
      })
      .catch(() => {
        checkingWear.set(false);
        wearError.set("无法预检穿戴");
      });
  };
  const confirmWear = () => {
    const preview = wearPreview();
    if (!preview) return;
    wearPreview.set(null);
    presetWearConfirm()
      .then((next) => {
        props.run(Promise.resolve(next));
        const result = next.detail?.presets.cards.find(
          (item) => item.id === card().id,
        )?.result;
        pushNotification({
          tone: "accent",
          title: "预设穿戴完成",
          message: result?.line ?? "穿戴请求已提交",
          source: "profile",
          testID: "profile-preset-wear-notification",
        });
      })
      .catch(() => {});
  };
  const previewDetails = () => {
    const preview = wearPreview();
    if (!preview) return [];
    const lines = (preview.slots ?? []).map((slot) =>
      slot.binding
        ? `${slot.label}：${slot.binding} · ${slot.detail}`
        : `${slot.label}：${slot.detail}`,
    );
    if (preview.affectedLine) lines.push(preview.affectedLine);
    return lines;
  };
  return (
    <Card
      testID={card().testId}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        padding: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
        <View testID={card().nameTestId}>
          <Text
            style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
          >
            {card().name}
          </Text>
        </View>
        <If when={card().slotIcons.length > 0}>
          <View
            testID={`${card().testId}-slot-icons`}
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Each of={card().slotIcons} key={(item) => item.slotKey}>
              {(item) => (
                <ProfileIcon
                  icon={() => item().icon}
                  testId={`${card().testId}-slot-icon-${item().slotKey}`}
                  size={28}
                  artifact
                  accessibilityLabel={item().label}
                />
              )}
            </Each>
          </View>
        </If>
        <Labeled testID={card().slotsTestId}>{card().slots}</Labeled>
      </View>
      <Hairline />
      <DisclosureSection
        testID={`${card().testId}-auto-rule`}
        title="自动穿戴规则"
        summary={automation().statusText}
        summaryTestID={automation().statusTestId}
        open={automation().configOpen}
        toggleTestID={automation().configTestId}
        onToggle={() => {
          if (!props.writable()) return;
          const wasOpen = card().automation.configOpen;
          if (!wasOpen) sceneInput.set("");
          props.run(presetAutoConfig(card().id));
        }}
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
          <Text style={{ fontSize: BODY, color: p().bodyInk }}>
            自动穿戴
          </Text>
          <ToggleSwitch
            testID={automation().toggleTestId}
            label={`切换预设「${card().name}」自动穿戴`}
            compact
            checked={automation().enabled}
            disabled={automation().toggleDisabled}
            onChange={() => props.run(presetAutoToggle(card().id))}
          />
        </View>
        <Labeled testID={automation().scenesTestId}>
          {automation().scenesText}
        </Labeled>
        <Labeled testID={automation().teamTestId}>
          {automation().teamText}
        </Labeled>
        <If
          when={
            !automation().enabled ||
            automation().statusText.includes("等待全局")
          }
        >
          <QuietLink
            testID={`${card().testId}-auto-global-link`}
            label="前往首页开启自动穿戴"
            onPress={() => props.onNavigate?.("home")}
          />
        </If>
        <If when={automation().panel}>
          {(panel) => (
            <AutomationPanelView
              panel={panel}
              presetId={() => card().id}
              run={props.run}
              sceneInput={sceneInput}
            />
          )}
        </If>
      </DisclosureSection>
      <If when={card().result}>
        {(result) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Hairline />
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <Labeled testID={result().testId}>{result().line}</Labeled>
              <Each of={result().slots} key={(slot) => slot.slotKey}>
                {(slot) => (
                  <Labeled testID={slot().testId}>{slot().text}</Labeled>
                )}
              </Each>
              <If when={result().affected}>
                {(affected) => (
                  <Labeled testID={affected().testId}>
                    {affected().text}
                  </Labeled>
                )}
              </If>
              <If when={result().conflicts}>
                {(conflicts) => (
                  <Labeled testID={conflicts().testId}>
                    {conflicts().text}
                  </Labeled>
                )}
              </If>
            </View>
          </View>
        )}
      </If>
      <If when={card().gateEnabled || card().canEdit}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Hairline />
          <View
            testID={`${card().testId}-actions`}
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <If when={card().gateEnabled}>
              <Button
                testID={card().wearTestId}
                label={card().wearLabel}
                variant="primary"
                controlRef={(node) => wearTrigger.set(node)}
                onPress={() => props.run(presetWearOpen(card().id))}
              />
            </If>
            <If when={card().canEdit}>
              <Button
                testID={card().editTestId}
                label={card().editLabel}
                variant="secondary"
                onPress={() => props.run(presetEdit(card().id))}
              />
            </If>
            <If when={card().canEdit}>
              <Button
                testID={card().deleteTestId}
                label={card().deleteLabel}
                variant="dangerQuiet"
                onPress={() => props.run(presetDeleteRequest(card().id))}
              />
            </If>
          </View>
        </View>
      </If>
      <If when={card().wearPicker}>
        {(picker) => (
          <ProfileNestedCard testID={picker().testId}>
            <View testID={picker().titleTestId}>
              <Text
                style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}
              >
                {picker().title}
              </Text>
            </View>
            <Each of={picker().targets} key={(target) => target.identity}>
              {(target) => (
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
                    icon={() => target().icon ?? null}
                    size={32}
                    testID={`${target().testId}-avatar`}
                    accessibilityLabel={target().label}
                  />
                  <View style={{ flex: 1, minWidth: 0 }}>
                    <SelectableButton
                      testID={target().testId}
                      label={target().label}
                      selected={target().selected}
                      fullWidth
                      align="start"
                      onPress={() =>
                        props.run(presetWearTarget(card().id, target().identity))
                      }
                    />
                  </View>
                </View>
              )}
            </Each>
            <If when={!picker().valid}>
              <View testID={picker().invalidTestId}>
                <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
                  {picker().invalidText}
                </Text>
              </View>
            </If>
            <NoticeBanner
              testID="profile-preset-wear-error"
              notice={
                wearError()
                  ? { tone: "danger", message: wearError() ?? "" }
                  : null
              }
            />
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                gap: SPACE_2,
              }}
            >
              <If when={picker().valid}>
                <Button
                  testID={picker().confirmTestId}
                  label={picker().confirmLabel}
                  variant="secondary"
                  loading={checkingWear()}
                  onPress={requestWear}
                />
              </If>
              <Button
                testID={picker().cancelTestId}
                label={picker().cancelLabel}
                variant="secondary"
                onPress={() => props.run(presetWearCancel())}
              />
            </View>
          </ProfileNestedCard>
        )}
      </If>
      <If when={!card().gateEnabled}>
        <View testID={card().wearDisabledTestId}>
          <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
            {card().wearDisabledText}
          </Text>
        </View>
      </If>
      <ConfirmDialog
        testID="profile-preset-wear-dialog"
        bodyTestID="profile-preset-wear-dialog-body"
        cancelTestID="profile-preset-wear-dialog-cancel"
        confirmTestID="profile-preset-wear-dialog-confirm"
        open={wearPreview() !== null}
        title={`确认穿戴「${card().name}」？`}
        description={
          wearPreview()
            ? `目标角色：${wearPreview()?.targetName ?? ""}`
            : ""
        }
        details={previewDetails()}
        cancelLabel="取消"
        confirmLabel="确认穿戴"
        destructive={false}
        width={520}
        restoreFocus={() => wearTrigger()?.focus()}
        onCancel={() => wearPreview.set(null)}
        onConfirm={confirmWear}
      />
    </Card>
  );
}

function AutomationPanelView(props: {
  panel: () => AutomationPanel;
  presetId: () => number;
  run: (action: Promise<ProfileSnapshot>) => void;
  sceneInput: Signal<string>;
}) {
  const panel = () => props.panel();
  const scene = () => panel().scene;
  const team = () => panel().team;
  return (
    <ProfileNestedCard testID={panel().testId} gap={SPACE_3}>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {scene().title}
        </Text>
        <If
          when={scene().currentSceneId !== null}
          else={
            <View testID={scene().currentEmptyTestId}>
              <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
                {scene().currentEmptyText}
              </Text>
            </View>
          }
        >
          <View style={{ width: "100%", minWidth: 0, flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID={scene().addCurrentTestId}
              label={scene().addCurrentLabel}
              variant="secondary"
              onPress={() => props.run(presetSceneAddCurrent(props.presetId()))}
            />
          </View>
        </If>
        <FormRow
          label="场景编号"
          testID={`${scene().inputTestId}-field`}
          labelTestID={`${scene().inputTestId}-label`}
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
            <TextInput
              testID={scene().inputTestId}
              accessibilityLabel={scene().inputLabel}
              placeholder={scene().inputPlaceholder}
              value={props.sceneInput()}
              onChange={({ value }) => props.sceneInput.set(value)}
              style={{ width: 220, maxWidth: "100%" }}
            />
            <Button
              testID={scene().addTestId}
              label={scene().addLabel}
              variant="secondary"
              onPress={() => {
                presetSceneAdd(props.presetId(), props.sceneInput())
                  .then((next) => {
                    props.run(Promise.resolve(next));
                    if (!next.detail?.presets.error) {
                      props.sceneInput.set("");
                    }
                  })
                  .catch(() => {});
              }}
            />
          </View>
        </FormRow>
        <If when={scene().chips.length > 0}>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <Each of={scene().chips} key={(chip) => chip.sceneId}>
              {(chip) => (
                <Button
                  testID={chip().testId}
                  label={chip().label}
                  variant="secondary"
                  onPress={() =>
                    props.run(
                      presetSceneRemove(props.presetId(), chip().sceneId),
                    )
                  }
                />
              )}
            </Each>
          </View>
        </If>
      </View>
      <Hairline />
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {team().title}
        </Text>
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          {team().description}
        </Text>
        <If
          when={team().candidates.length > 0}
          else={
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              {team().emptyText}
            </Text>
          }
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
            <Each of={team().candidates} key={(candidate) => candidate.identity}>
              {(candidate) => (
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: SPACE_1,
                    minWidth: 0,
                  }}
                >
                  <ProfileAvatar
                    icon={() => candidate().icon ?? null}
                    size={28}
                    testID={`${candidate().testId}-avatar`}
                    accessibilityLabel={candidate().label}
                  />
                  <FilterChip
                    testID={candidate().testId}
                    label={candidate().label}
                    accessibilityLabel={candidate().label}
                    selected={candidate().selected}
                    onPress={() =>
                      props.run(
                        presetTeamToggle(props.presetId(), candidate().identity),
                      )
                    }
                  />
                </View>
              )}
            </Each>
          </View>
        </If>
        <If when={team().hasMembers}>
          <View style={{ width: "100%", minWidth: 0, flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID={team().clearTestId}
              label={team().clearLabel}
              variant="secondary"
              onPress={() => props.run(presetTeamClear(props.presetId()))}
            />
          </View>
        </If>
      </View>
    </ProfileNestedCard>
  );
}

function PresetEditorView(props: {
  editor: () => PresetEditor;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const editor = () => props.editor();
  const nameDraft = signal(editor().name);
  effect(() => {
    const nextName = editor().name;
    untracked(() => nameDraft.set(nextName));
  });
  return (
    <ProfileSectionCard
      testID="profile-preset-editor"
      title={editor().title}
      gap={SPACE_3}
    >
      <CompactField
        label={editor().nameLabel}
        testID={`${editor().nameTestId}-field`}
        labelTestID={`${editor().nameTestId}-label`}
      >
        <TextInput
          testID={editor().nameTestId}
          accessibilityLabel={editor().nameLabel}
          placeholder={editor().namePlaceholder}
          value={nameDraft()}
          onChange={({ value }) => {
            nameDraft.set(value);
            presetSetName(value);
          }}
          style={{ width: 360, maxWidth: "100%" }}
        />
      </CompactField>
      <Hairline />
      <View
        testID="profile-preset-editor-split"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: "minmax(220px, 0.9fr) minmax(0, 1.3fr)",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <ProfileNestedCard testID="profile-preset-editor-slots" gap={SPACE_2}>
          <Each of={editor().slots} key={(slot) => slot.slotKey}>
            {(slot, index) => {
              const slotIcon = (): IconRef =>
                slot().icon ?? {
                  kind: "artifact",
                  setKey: "",
                  slot: slot().slotKey,
                  rarity: 5,
                };
              return (
                <View
                  testID={slot().testId}
                  style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                >
                  <If when={index() > 0}>
                    <Hairline />
                  </If>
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
                      icon={slotIcon}
                      testId={`${slot().testId}-icon`}
                      size={36}
                      artifact
                      accessibilityLabel={iconLabel(slot().label, slot().icon)}
                    />
                    <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                      <Labeled testID={slot().summaryTestId}>
                        {slot().summary}
                      </Labeled>
                      <Labeled testID={slot().selectedTestId} muted>
                        {slot().selected}
                      </Labeled>
                    </View>
                  </View>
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
                      testID={slot().warehouseTestId}
                      label={slot().warehouseLabel}
                      variant="secondary"
                      onPress={() =>
                        props.run(presetSlotWarehouse(slot().slotKey))
                      }
                    />
                    <Button
                      testID={slot().currentTestId}
                      label={slot().currentLabel}
                      variant="secondary"
                      onPress={() => props.run(presetSlotCurrent(slot().slotKey))}
                    />
                    <Button
                      testID={slot().clearTestId}
                      label={slot().clearLabel}
                      variant="secondary"
                      onPress={() => props.run(presetSlotClear(slot().slotKey))}
                    />
                  </View>
                </View>
              );
            }}
          </Each>
        </ProfileNestedCard>
        <ProfileNestedCard
          testID="profile-preset-editor-candidates"
          gap={SPACE_2}
        >
          <If
            when={editor().picker}
            else={
              <Text
                testID="profile-preset-editor-candidates-empty"
                style={{ fontSize: BODY, color: p().mutedInk }}
              >
                选择左侧部位的圣遗物仓库候选
              </Text>
            }
          >
            {(picker) => <PickerView picker={picker} run={props.run} />}
          </If>
        </ProfileNestedCard>
      </View>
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
          testID={editor().saveTestId}
          label={editor().saveLabel}
          variant="primary"
          onPress={() => props.run(presetSave())}
        />
        <Button
          testID={editor().cancelTestId}
          label={editor().cancelLabel}
          variant="secondary"
          onPress={() => props.run(presetCloseEditor())}
        />
      </View>
    </ProfileSectionCard>
  );
}

function PickerView(props: {
  picker: () => PresetPicker;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const picker = () => props.picker();
  return (
    <ProfileNestedCard testID={picker().testId} gap={SPACE_2}>
      <View testID={picker().titleTestId}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {picker().title}
        </Text>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_2,
        }}
      >
        <Each of={picker().filters} key={(filter) => filter.testId}>
          {(filter) => (
            <SelectableButton
              testID={filter().testId}
              label={filter().label}
              selected={filter().active}
              onPress={() => props.run(presetPickerFilter(filter().setKey))}
            />
          )}
        </Each>
      </View>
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
          testID={picker().sortTestId}
          label={picker().sortLabel}
          variant="secondary"
          onPress={() => props.run(presetPickerSort())}
        />
        <Button
          testID={picker().closeTestId}
          label={picker().closeLabel}
          variant="secondary"
          onPress={() => props.run(presetPickerClose())}
        />
      </View>
      <Hairline />
      <View
        testID={picker().listTestId}
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          {picker().listText}
        </Text>
        <Each of={picker().artifacts} key={(artifact) => artifact.index}>
          {(artifact, index) => (
            <View
              testID={artifact().containerTestId}
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <If when={index() > 0}>
                <Hairline />
              </If>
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
                <ProfileIcon
                  icon={() => artifact().icon}
                  testId={`${artifact().containerTestId}-icon`}
                  size={48}
                  artifact
                  accessibilityLabel={iconLabel(
                    artifact().summary,
                    artifact().icon,
                  )}
                />
                <View style={{ flex: 1, minWidth: 0 }}>
                  <Labeled testID={artifact().summaryTestId}>
                    {artifact().summary}
                  </Labeled>
                </View>
                <Button
                  testID={artifact().selectTestId}
                  label={artifact().selectLabel}
                  variant="secondary"
                  onPress={() =>
                    props.run(presetPickerSelect(artifact().index))
                  }
                />
              </View>
            </View>
          )}
        </Each>
      </View>
    </ProfileNestedCard>
  );
}
